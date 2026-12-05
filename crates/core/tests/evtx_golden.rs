//! Golden NDJSON and read-only checks on the small samples.

mod common;

use common::{ingest, ndjson, sample};
use nenrin_core::evtx_source::{IngestParams, ingest_to_vec};
use nenrin_core::model::SourceStatus;

// PROVISIONAL: the `user` and `domain` of events 4728 and 4732 are the group (`None`, `Users`,
// `Administrators`), because `user_fields` prefers `TargetUserName`. For group-membership
// events that field names the group; the account is `MemberSid` and the actor is the
// `Subject*` fields. Audit 1 finding, tracked in `docs/findings.md`. Everything else in the
// snapshot was checked against the file (see `docs/reports/m2b-core.md`).
#[test]
fn golden_new_user_security() {
    let Some((events, report)) = ingest("new-user-security.evtx") else {
        return;
    };
    assert_eq!(report.status, SourceStatus::Complete);
    assert_eq!(report.records_skipped, 0);
    insta::assert_snapshot!("new_user_security_ndjson", ndjson(&events));
}

#[test]
fn golden_application_no_crc32() {
    let Some((events, report)) = ingest("Application_no_crc32.evtx") else {
        return;
    };
    assert_eq!(report.records_ok as usize, events.len());
    insta::assert_snapshot!("application_no_crc32_ndjson", ndjson(&events));
}

#[test]
fn locator_chunk_index_is_the_file_chunk_number() {
    let Some((events, report)) = ingest("security.evtx") else {
        return;
    };
    assert!(report.chunks_ok > 1);
    let max_chunk = events
        .iter()
        .map(|e| e.provenance.locator.chunk_index)
        .max()
        .expect("events");
    assert_eq!(u64::from(max_chunk) + 1, report.chunks_ok);
    // Record ids rise with chunk index in an unwrapped log, so the pair is a stable anchor.
    let mut last = (0, 0);
    for e in &events {
        let key = (
            e.provenance.locator.chunk_index,
            e.provenance.locator.event_record_id,
        );
        assert!(key > last, "{key:?} after {last:?}");
        last = key;
    }
}

#[test]
fn ingest_leaves_a_read_only_file_unchanged() {
    let Some(src) = sample("new-user-security.evtx") else {
        return;
    };
    let dir = tempfile::tempdir().expect("tempdir");
    let copy = dir.path().join("evidence.evtx");
    std::fs::copy(&src, &copy).expect("copy");
    let mut perms = std::fs::metadata(&copy).expect("meta").permissions();
    perms.set_readonly(true);
    std::fs::set_permissions(&copy, perms).expect("chmod");
    let before_bytes = std::fs::read(&copy).expect("read");
    let before_mtime = std::fs::metadata(&copy)
        .expect("meta")
        .modified()
        .expect("mtime");

    let (events, report) = ingest_to_vec(&copy, IngestParams::default()).expect("ingest");

    assert!(!events.is_empty());
    assert_eq!(std::fs::read(&copy).expect("read"), before_bytes);
    assert_eq!(
        std::fs::metadata(&copy)
            .expect("meta")
            .modified()
            .expect("mtime"),
        before_mtime
    );
    assert_eq!(report.source_bytes, before_bytes.len() as u64);
}

/// Fixtures are committed with a hash; a silent edit must fail loudly.
#[test]
fn committed_fixtures_match_the_manifest() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/evtx");
    let manifest = std::fs::read_to_string(dir.join("MANIFEST.toml")).expect("manifest");
    let mut checked = 0;
    let mut file = None;
    for line in manifest.lines() {
        let value = |key: &str| {
            line.strip_prefix(key)
                .and_then(|r| r.trim_start().strip_prefix('='))
                .map(|r| r.trim().trim_matches('"').to_owned())
        };
        if let Some(f) = value("file") {
            file = Some(f);
        } else if let (Some(expected), Some(f)) = (value("sha256"), file.as_ref()) {
            let fp = nenrin_core::hash::fingerprint_file(&dir.join(f)).expect("fingerprint");
            assert_eq!(fp.sha256_hex(), expected, "{f}");
            assert!(fp.size < 100_000, "{f} is too large to commit");
            checked += 1;
        }
    }
    assert_eq!(checked, 3);
}

/// `chunks()` walks in record order, so for this wrapped log file chunks 0..=7 come after 8
/// and 9. The locator must be the file chunk number, not the iteration count.
#[test]
fn locator_is_file_chunk_number_when_iteration_order_differs() {
    let Some((events, _)) = ingest("sample_with_a_bad_chunk_magic.evtx") else {
        return;
    };
    let chunks: std::collections::BTreeSet<u32> = events
        .iter()
        .map(|e| e.provenance.locator.chunk_index)
        .collect();
    assert_eq!(chunks, [0, 7, 8, 9].into_iter().collect());
    let first = events.first().expect("events");
    assert_eq!(
        first.provenance.locator.chunk_index, 8,
        "oldest chunk first"
    );
    let last = events.last().expect("events");
    assert_eq!(last.provenance.locator.chunk_index, 7);
}
