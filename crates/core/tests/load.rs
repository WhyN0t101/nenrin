//! Loader behaviour on the committed fixtures, plus the thread-safety contract the app relies on.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use common::sample;
use nenrin_core::evtx_source::{IngestParams, SourceError, ingest_to_vec};
use nenrin_core::filter::{Filter, FilterResult};
use nenrin_core::hash::GuardError;
use nenrin_core::load::{LoadError, Loaded, Progress, load_evtx};
use nenrin_core::model::{RecordIssue, SourceReport};
use nenrin_core::store::{RowView, Store};

const A: &str = "new-user-security.evtx";
const B: &str = "Application_no_crc32.evtx";

fn fixtures() -> (PathBuf, PathBuf) {
    (sample(A).expect("committed"), sample(B).expect("committed"))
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
fn cancel_during_the_second_file_returns_cancelled_not_a_partial_store() {
    let (a, b) = fixtures();
    let total = std::fs::metadata(&a).expect("meta").len();
    let cancel = AtomicBool::new(false);
    let result = load_evtx(&[&a, &b], &cancel, &|p| {
        if p.bytes_read >= total {
            cancel.store(true, Ordering::Relaxed);
        }
    });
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
    assert!(!loaded.issues.is_empty());
}
