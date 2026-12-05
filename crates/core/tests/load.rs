//! Loader behaviour on the committed fixtures, plus the thread-safety contract the app relies on.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use common::sample;
use nenrin_core::evtx_source::{IngestParams, SourceError, ingest_to_vec};
use nenrin_core::filter::{Filter, FilterResult};
use nenrin_core::hash::GuardError;
use nenrin_core::host::ParserMode;
use nenrin_core::load::{LoadError, Loaded, Progress, load_evtx as load_in_mode};
use nenrin_core::model::{IssueCode, RecordIssue, SourceReport, SourceStatus};
use nenrin_core::store::{RowView, Store};

const A: &str = "new-user-security.evtx";
const B: &str = "Application_no_crc32.evtx";

fn fixtures() -> (PathBuf, PathBuf) {
    (sample(A).expect("committed"), sample(B).expect("committed"))
}

/// These tests cover the loader itself, in this process; the worker is covered in `nenrin-parser`.
fn load_evtx<P: AsRef<Path>>(
    paths: &[P],
    cancel: &AtomicBool,
    progress: &(dyn Fn(Progress) + Sync),
) -> Result<Loaded, LoadError> {
    load_in_mode(paths, cancel, progress, ParserMode::InProcess)
}

fn assert_send_sync<T: Send + Sync>() {}

#[test]
fn shared_types_are_send_and_sync() {
    assert_send_sync::<Store>();
    assert_send_sync::<Filter>();
    assert_send_sync::<FilterResult>();
    assert_send_sync::<SourceReport>();
    assert_send_sync::<RecordIssue>();
    assert_send_sync::<Loaded>();
    assert_send_sync::<LoadError>();
    assert_send_sync::<Progress>();
    fn row_view_is_send_sync(_: RowView<'_>) {
        assert_send_sync::<RowView<'_>>();
    }
    let _ = row_view_is_send_sync;
}

#[test]
fn two_files_load_into_one_store_with_their_own_source_ix() {
    let (a, b) = fixtures();
    let seen = Mutex::new(Vec::new());
    let loaded = load_evtx(&[&a, &b], &AtomicBool::new(false), &|p| {
        seen.lock().expect("lock").push(p);
    })
    .expect("load");

    let (ev_a, rep_a) = ingest_to_vec(&a, IngestParams::default()).expect("a");
    let (ev_b, _) = ingest_to_vec(&b, IngestParams::default()).expect("b");
    assert!(!ev_a.is_empty() && !ev_b.is_empty());
    assert_eq!(loaded.store.len(), ev_a.len() + ev_b.len());
    assert_eq!(loaded.reports.len(), 2);
    assert_eq!(loaded.reports[0].source_id, rep_a.source_id);
    assert_eq!(loaded.reports[0].records_ok, ev_a.len() as u64);

    let ix_of = |range: std::ops::Range<usize>| -> Vec<u16> {
        range
            .map(|i| loaded.store.row(i as u32).expect("row").source_ix())
            .collect()
    };
    assert!(ix_of(0..ev_a.len()).iter().all(|&ix| ix == 0));
    assert!(
        ix_of(ev_a.len()..loaded.store.len())
            .iter()
            .all(|&ix| ix == 1)
    );

    let flat: usize = loaded.reports.iter().map(|r| r.issues.len()).sum();
    assert_eq!(loaded.issues.len(), flat);

    let seen = seen.into_inner().expect("lock");
    let last = seen.last().expect("progress");
    assert_eq!(last.bytes_total, last.bytes_read);
    assert_eq!(last.events, loaded.store.len() as u64);
    assert!(
        seen.windows(2)
            .all(|w| { w[0].bytes_read <= w[1].bytes_read && w[0].events <= w[1].events })
    );
    assert!(seen.len() >= 3, "progress per chunk and per file");
}

#[test]
fn cancel_before_the_first_chunk_returns_cancelled() {
    let (a, b) = fixtures();
    let result = load_evtx(&[&a, &b], &AtomicBool::new(true), &|_| {});
    assert!(matches!(result, Err(LoadError::Cancelled)), "{result:?}");
}

#[test]
fn a_file_that_changes_during_the_load_fails_the_whole_load() {
    let (a, b) = fixtures();
    let dir = tempfile::tempdir().expect("tempdir");
    let copy = dir.path().join("evidence.evtx");
    std::fs::copy(&b, &copy).expect("copy");
    let a_len = std::fs::metadata(&a).expect("meta").len();
    let touched = AtomicBool::new(false);
    let result = load_evtx(
        &[a.as_path(), copy.as_path()],
        &AtomicBool::new(false),
        &|p| {
            // First progress inside the second file: it has started, so the guard has hashed it.
            if p.bytes_read > a_len && !touched.swap(true, Ordering::Relaxed) {
                append_zero(&copy);
            }
        },
    );
    match result {
        Err(LoadError::Source {
            source_ix: 1,
            source: SourceError::Guard(GuardError::Changed(_)),
            ..
        }) => {}
        other => panic!("expected a guard error on source 1, got {other:?}"),
    }
}

fn append_zero(path: &Path) {
    let mut bytes = std::fs::read(path).expect("read");
    bytes.push(0);
    std::fs::write(path, bytes).expect("modify");
}

#[test]
fn a_missing_file_is_an_io_error_before_anything_loads() {
    let result = load_evtx(
        &[Path::new("/no/such/file.evtx")],
        &AtomicBool::new(false),
        &|_| panic!("no progress expected"),
    );
    assert!(matches!(result, Err(LoadError::Io { .. })), "{result:?}");
}

#[test]
fn a_file_that_is_not_evtx_is_a_failed_report_not_a_load_error() {
    let dir = tempfile::tempdir().expect("tempdir");
    let junk = dir.path().join("junk.evtx");
    std::fs::write(&junk, b"not an evtx file").expect("write");
    let loaded = load_evtx(&[&junk], &AtomicBool::new(false), &|_| {}).expect("load");
    assert!(loaded.store.is_empty());
    assert_eq!(loaded.reports.len(), 1);
    assert_eq!(loaded.reports[0].status, SourceStatus::Failed);
    assert_eq!(
        loaded.reports[0].issue_counts.get(&IssueCode::FileInvalid),
        Some(&1)
    );
    assert!(!loaded.issues.is_empty());
}

#[test]
fn cancel_during_file_one_stops_before_file_two_is_opened() {
    let (a, _) = fixtures();
    let dir = tempfile::tempdir().expect("tempdir");
    // A directory passes the size lookup but cannot be ingested, so reaching it would give a
    // `Source` error instead of `Cancelled`.
    let cancel = AtomicBool::new(false);
    let result = load_evtx(&[a.as_path(), dir.path()], &cancel, &|_| {
        cancel.store(true, Ordering::Relaxed);
    });
    assert!(matches!(result, Err(LoadError::Cancelled)), "{result:?}");
}

#[test]
fn cancel_raised_by_the_last_progress_call_still_cancels() {
    let (a, _) = fixtures();
    let calls = std::sync::atomic::AtomicUsize::new(0);
    load_evtx(&[&a], &AtomicBool::new(false), &|_| {
        calls.fetch_add(1, Ordering::Relaxed);
    })
    .expect("dry run");
    let last = calls.load(Ordering::Relaxed);
    assert!(last >= 2);

    let (seen, cancel) = (
        std::sync::atomic::AtomicUsize::new(0),
        AtomicBool::new(false),
    );
    let result = load_evtx(&[&a], &cancel, &|_| {
        if seen.fetch_add(1, Ordering::Relaxed) + 1 == last {
            cancel.store(true, Ordering::Relaxed);
        }
    });
    assert!(matches!(result, Err(LoadError::Cancelled)), "{result:?}");
}

#[test]
fn progress_issue_count_matches_the_reports() {
    let Some(path) = sample("sample_with_a_bad_chunk_magic.evtx") else {
        return;
    };
    let seen = Mutex::new(Vec::new());
    let loaded = load_evtx(&[&path], &AtomicBool::new(false), &|p| {
        seen.lock().expect("lock").push(p.issues);
    })
    .expect("load");
    let in_reports: u64 = loaded
        .reports
        .iter()
        .flat_map(|r| r.issue_counts.values())
        .sum();
    assert!(in_reports > 0, "sample must raise issues");
    let seen = seen.into_inner().expect("lock");
    assert_eq!(seen.last().copied(), Some(in_reports));
    // The running count is also live during the file, not only added at its end.
    let during = &seen[..seen.len() - 1];
    assert!(during.iter().any(|&n| n > 0), "{seen:?}");
    assert!(seen.windows(2).all(|w| w[0] <= w[1]), "{seen:?}");
}

#[test]
fn empty_path_list_gives_an_empty_store_and_no_progress() {
    let called = AtomicBool::new(false);
    let paths: [&Path; 0] = [];
    let loaded = load_evtx(&paths, &AtomicBool::new(false), &|_| {
        called.store(true, Ordering::Relaxed);
    })
    .expect("load");
    assert!(loaded.store.is_empty() && loaded.reports.is_empty() && loaded.issues.is_empty());
    assert!(!called.load(Ordering::Relaxed));
}

#[test]
fn source_ix_is_u16_so_65536_sources_fail_before_any_io() {
    // Missing paths: any I/O would give `Io`, not `TooManySources`.
    let paths = vec![Path::new("/no/such/file.evtx"); 65_536];
    let result = load_evtx(&paths, &AtomicBool::new(false), &|_| {});
    assert!(
        matches!(result, Err(LoadError::TooManySources)),
        "{result:?}"
    );
    // 65_535 sources (ix 0..=65_534) are allowed, so the limit passes and I/O fails.
    let result = load_evtx(&paths[..65_535], &AtomicBool::new(false), &|_| {});
    assert!(matches!(result, Err(LoadError::Io { .. })), "{result:?}");
}

#[test]
fn the_same_path_twice_loads_twice_with_two_source_ix() {
    // Decision: no deduplication; the caller owns the path list. Each load has its own guard
    // and report, so the events are doubled and tell the two copies apart by `source_ix`.
    let (a, _) = fixtures();
    let (events, _) = ingest_to_vec(&a, IngestParams::default()).expect("ingest");
    let loaded = load_evtx(&[&a, &a], &AtomicBool::new(false), &|_| {}).expect("load");
    assert_eq!(loaded.store.len(), 2 * events.len());
    assert_eq!(loaded.reports.len(), 2);
    assert_eq!(loaded.reports[0].source_id, loaded.reports[1].source_id);
    let ix = |row: usize| loaded.store.row(row as u32).expect("row").source_ix();
    assert_eq!((ix(0), ix(events.len())), (0, 1));
}

/// Size and SHA-256 are from `sha256sum` and `stat` on the committed fixtures, not from the code.
#[test]
fn loaded_keeps_each_sources_recorded_fingerprint_in_input_order() {
    let (a, b) = fixtures();
    let loaded = load_evtx(&[&a, &b], &AtomicBool::new(false), &|_| {}).expect("load");
    let got: Vec<(u64, String)> = loaded
        .fingerprints
        .iter()
        .map(|f| (f.size, f.sha256_hex()))
        .collect();
    assert_eq!(
        got,
        vec![
            (
                69_632,
                "6f9fe51d0a5dec63dc68f819e23bc14da5db0b75db4a68dfdf6b39f02868a379".to_string()
            ),
            (
                69_632,
                "2b128dc61812123a34ab2808502c6d48a0db6018e6b21bfb4f0be12d6dad2596".to_string()
            ),
        ]
    );
    let mtime = std::fs::metadata(&a)
        .expect("meta")
        .modified()
        .expect("mtime");
    assert_eq!(loaded.fingerprints[0].mtime, Some(mtime));
    assert_eq!(loaded.fingerprints.len(), loaded.reports.len());
}

/// Source indexes are `u16` (audit 5 item 11a): 65,535 sources load, one more is refused
/// before any file is touched. Empty files are cheap and load as failed sources with an issue.
#[test]
fn sixty_five_thousand_five_hundred_thirty_five_sources_load_and_one_more_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let paths: Vec<PathBuf> = (0..u32::from(u16::MAX))
        .map(|i| {
            let p = dir.path().join(format!("{i}.evtx"));
            std::fs::File::create(&p).expect("create");
            p
        })
        .collect();
    assert_eq!(paths.len(), 65_535);
    let loaded = load_evtx(&paths, &AtomicBool::new(false), &|_| {}).expect("65,535 sources");
    assert_eq!(loaded.reports.len(), 65_535);
    assert_eq!(loaded.fingerprints.len(), 65_535);
    assert_eq!(
        loaded.issues.last().map(|i| i.source_ix),
        Some(65_534),
        "the last source keeps the highest index"
    );

    // The count is checked first, so these paths are never opened.
    let too_many = vec![PathBuf::from("/nonexistent/nenrin.evtx"); 65_536];
    let err = load_evtx(&too_many, &AtomicBool::new(false), &|_| {}).expect_err("must fail");
    assert!(matches!(err, LoadError::TooManySources), "{err:?}");
}
