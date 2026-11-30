//! Hostile and damaged inputs: no panic, partial success, counted issues.

mod common;

use std::path::Path;

use common::{ingest, sample};
use nenrin_core::evtx_source::{IngestParams, ingest_to_vec};
use nenrin_core::model::{IssueCode, IssueSeverity, SourceReport, SourceStatus};

fn count(report: &SourceReport, code: IssueCode) -> u64 {
    report.issue_counts.get(&code).copied().unwrap_or(0)
}

fn assert_consistent(events: usize, report: &SourceReport) {
    assert_eq!(report.records_ok as usize, events);
    let total: u64 = report.issue_counts.values().sum();
    assert!(report.issues.len() as u64 <= total);
}

#[test]
fn bad_chunk_magic_is_partial_success() {
    let Some((events, report)) = ingest("sample_with_a_bad_chunk_magic.evtx") else {
        return;
    };
    assert_consistent(events.len(), &report);
    assert_eq!(report.status, SourceStatus::Partial);
    assert_eq!(report.records_ok, 301);
    assert_eq!(report.chunks_skipped, 2);
    // 16 chunk slots: 4 parsed, 2 bad magic, 10 all-zero.
    assert_eq!(report.chunks_empty, 10);
    assert_eq!(count(&report, IssueCode::ChunkInvalid), 2);
    assert_eq!(report.records_skipped, 1);
    assert_eq!(count(&report, IssueCode::RecordInvalid), 1);
    assert!(
        report
            .issues
            .iter()
            .any(|i| i.severity == IssueSeverity::SkipChunk && i.chunk_index == Some(10))
    );
}

#[test]
fn dirty_log_is_flagged_and_fully_parsed() {
    let Some((events, report)) = ingest("2-system-Security-dirty.evtx") else {
        return;
    };
    assert_consistent(events.len(), &report);
    assert_eq!(report.records_ok, 14621);
    assert_eq!(report.chunks_ok, 183);
    assert_eq!(report.chunks_empty, 10);
    assert_eq!(count(&report, IssueCode::FileDirty), 1);
}

#[test]
fn missing_crc32_still_parses() {
    let Some((events, report)) = ingest("Application_no_crc32.evtx") else {
        return;
    };
    assert_consistent(events.len(), &report);
    assert_eq!(report.status, SourceStatus::Complete);
    assert_eq!(report.records_ok, 17);
}

#[test]
fn bad_string_cache_warns_but_keeps_every_record() {
    let Some((events, report)) = ingest("security_bad_string_cache.evtx") else {
        return;
    };
    assert_consistent(events.len(), &report);
    assert_eq!(report.records_ok, 2261);
    assert_eq!(report.records_skipped, 0);
    assert_eq!(count(&report, IssueCode::ChunkChecksum), 1);
}

#[test]
fn zero_data_size_record_is_one_counted_skip() {
    let Some((events, report)) = ingest("sample-with-zero-data-size-event.evtx") else {
        return;
    };
    assert_consistent(events.len(), &report);
    assert_eq!(report.status, SourceStatus::Partial);
    assert_eq!(report.records_ok, 449);
    assert_eq!(report.records_skipped, 1);
    assert_eq!(count(&report, IssueCode::RecordInvalid), 1);
}

fn ingest_bytes(bytes: &[u8]) -> (usize, SourceReport) {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("hostile.evtx");
    std::fs::write(&path, bytes).expect("write");
    let (events, report) = ingest_to_vec(&path, IngestParams::default()).expect("ingest");
    assert_consistent(events.len(), &report);
    (events.len(), report)
}

#[test]
fn empty_and_garbage_files_fail_with_a_report_not_a_panic() {
    let (n, report) = ingest_bytes(&[]);
    assert_eq!((n, report.status), (0, SourceStatus::Failed));
    assert_eq!(count(&report, IssueCode::FileInvalid), 1);

    let mut state = 0x9e37_79b9_u32;
    let garbage: Vec<u8> = (0..100_000)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as u8
        })
        .collect();
    let (n, report) = ingest_bytes(&garbage);
    assert_eq!((n, report.status), (0, SourceStatus::Failed));
}

#[test]
fn truncations_and_byte_flips_never_panic() {
    let Some(path) = sample("new-user-security.evtx") else {
        return;
    };
    let original = std::fs::read(Path::new(&path)).expect("read");
    for cut in [100, 4096, 4096 + 100, 4096 + 65_536, original.len() - 1] {
        ingest_bytes(&original[..cut]);
    }
    // Deterministic xorshift: flip bytes at pseudo-random places, many rounds.
    let mut state = 0x2545_f491_u32;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state
    };
    for _ in 0..40 {
        let mut bytes = original.clone();
        for _ in 0..64 {
            let at = next() as usize % bytes.len();
            if let Some(b) = bytes.get_mut(at) {
                *b ^= (next() & 0xff) as u8 | 1;
            }
        }
        ingest_bytes(&bytes);
    }
}

#[test]
fn guard_error_surfaces_from_ingest_when_evidence_changes_midway() {
    use nenrin_core::evtx_source::{IngestParams, SourceError, ingest_path};
    use nenrin_core::hash::{Change, GuardError};
    let Some(src) = sample("new-user-security.evtx") else {
        return;
    };
    let dir = tempfile::tempdir().expect("tempdir");
    let copy = dir.path().join("evidence.evtx");
    std::fs::copy(&src, &copy).expect("copy");
    let mut touched = false;
    let result = ingest_path(&copy, IngestParams::default(), |_| {
        if !touched {
            touched = true;
            let mut bytes = std::fs::read(&copy).expect("read");
            bytes.push(0);
            std::fs::write(&copy, bytes).expect("modify");
        }
    });
    assert!(touched, "sink must have run");
    match result {
        Err(SourceError::Guard(GuardError::Changed(c))) => {
            assert!(c.contains(&Change::Size) && c.contains(&Change::Sha256));
        }
        other => panic!("expected guard error, got {other:?}"),
    }
}
