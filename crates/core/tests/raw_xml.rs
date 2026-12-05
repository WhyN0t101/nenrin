//! Raw XML source: success on a real fixture, and one typed error per failure cause.

mod common;

use std::path::{Path, PathBuf};

use common::{ingest, sample};
use nenrin_core::hash::{Fingerprint, fingerprint_file};
use nenrin_core::model::Locator;
use nenrin_core::raw_xml::{RawXmlError, VerifyError, raw_xml, verify_source_file};

const FIXTURE: &str = "new-user-security.evtx";

fn fixture() -> Option<(PathBuf, Fingerprint)> {
    let path = sample(FIXTURE)?;
    let fp = fingerprint_file(&path).expect("fingerprint");
    Some((path, fp))
}

fn first_locator() -> Locator {
    let (events, _) = ingest(FIXTURE).expect("fixture");
    events.first().expect("event").provenance.locator
}

/// Copy of the fixture with `edit` applied to its bytes, and the copy's own fingerprint.
fn damaged(edit: impl FnOnce(&mut Vec<u8>)) -> (tempfile::TempDir, PathBuf, Fingerprint) {
    let (src, _) = fixture().expect("fixture");
    let mut bytes = std::fs::read(src).expect("read");
    edit(&mut bytes);
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("copy.evtx");
    std::fs::write(&path, bytes).expect("write");
    let fp = fingerprint_file(&path).expect("fingerprint");
    (dir, path, fp)
}

#[test]
fn every_record_of_the_fixture_renders_its_own_xml() {
    let Some((path, fp)) = fixture() else { return };
    let (events, _) = ingest(FIXTURE).expect("fixture");
    assert!(!events.is_empty());
    let mut seen = std::collections::HashSet::new();
    for e in &events {
        let l = e.provenance.locator;
        let xml = raw_xml(&path, &l, &fp).expect("xml");
        // The EVTX header id (the locator) differs from <EventRecordID>, so the record is
        // identified by its EventID and by being distinct from the others.
        let code = e.event_code.expect("code");
        assert!(xml.contains(&format!("<EventID>{code}</EventID>")), "{xml}");
        assert!(seen.insert(xml), "record {} repeated", l.event_record_id);
    }
}

#[test]
fn missing_file_is_file_missing() {
    let Some((_, fp)) = fixture() else { return };
    let err = raw_xml(Path::new("/nonexistent/nenrin.evtx"), &first_locator(), &fp)
        .expect_err("must fail");
    assert!(matches!(err, RawXmlError::FileMissing { .. }), "{err:?}");
}

#[test]
fn changed_size_is_size_changed() {
    let Some((path, mut fp)) = fixture() else {
        return;
    };
    fp.size += 1;
    let err = raw_xml(&path, &first_locator(), &fp).expect_err("must fail");
    assert!(matches!(err, RawXmlError::SizeChanged { .. }), "{err:?}");
}

#[test]
fn changed_mtime_is_mtime_changed() {
    let Some((path, mut fp)) = fixture() else {
        return;
    };
    fp.mtime = fp.mtime.map(|t| t + std::time::Duration::from_secs(1));
    let err = raw_xml(&path, &first_locator(), &fp).expect_err("must fail");
    assert!(matches!(err, RawXmlError::MtimeChanged { .. }), "{err:?}");
}

#[test]
fn chunk_beyond_the_file_is_out_of_range() {
    let Some((path, fp)) = fixture() else { return };
    for chunk_index in [999, u32::MAX] {
        let l = Locator {
            chunk_index,
            ..first_locator()
        };
        let err = raw_xml(&path, &l, &fp).expect_err("must fail");
        assert!(
            matches!(err, RawXmlError::ChunkOutOfRange { chunk_index: c } if c == chunk_index),
            "{err:?}"
        );
    }
}

#[test]
fn unknown_record_id_is_record_not_found() {
    let Some((path, fp)) = fixture() else { return };
    let l = Locator {
        event_record_id: u64::MAX,
        ..first_locator()
    };
    let err = raw_xml(&path, &l, &fp).expect_err("must fail");
    assert!(matches!(err, RawXmlError::RecordNotFound { .. }), "{err:?}");
}

#[test]
fn bad_chunk_magic_is_bad_chunk() {
    let l = first_locator();
    let at = 4096 + l.chunk_index as usize * 65_536;
    let (_dir, path, fp) = damaged(|b| b[at..at + 8].fill(0));
    let err = raw_xml(&path, &l, &fp).expect_err("must fail");
    assert!(matches!(err, RawXmlError::BadChunk { .. }), "{err:?}");
}

#[test]
fn chunk_with_valid_magic_and_garbage_body_never_panics() {
    let l = first_locator();
    let at = 4096 + l.chunk_index as usize * 65_536;
    let (_dir, path, fp) = damaged(|b| {
        for (i, byte) in b[at + 8..at + 65_536].iter_mut().enumerate() {
            *byte = (i.wrapping_mul(131) % 251) as u8;
        }
    });
    assert!(raw_xml(&path, &l, &fp).is_err());
}

#[test]
fn verify_accepts_the_recorded_file_and_a_byte_identical_copy() {
    let Some((path, fp)) = fixture() else { return };
    verify_source_file(&path, &fp).expect("same file");
    let (_dir, copy, _) = damaged(|_| {});
    verify_source_file(&copy, &fp).expect("copy");
}

#[test]
fn verify_names_the_difference() {
    let Some((path, fp)) = fixture() else { return };
    let (_d1, same_size, _) = damaged(|b| b[100] ^= 1);
    assert!(matches!(
        verify_source_file(&same_size, &fp),
        Err(VerifyError::Sha256Differs)
    ));
    let (_d2, longer, _) = damaged(|b| b.push(0));
    assert!(matches!(
        verify_source_file(&longer, &fp),
        Err(VerifyError::SizeDiffers { .. })
    ));
    assert!(matches!(
        verify_source_file(Path::new("/nonexistent/nenrin.evtx"), &fp),
        Err(VerifyError::Hash(_))
    ));
    verify_source_file(&path, &fp).expect("unchanged");
}

#[test]
fn record_with_damaged_body_is_unreadable_not_missing() {
    let l = Locator {
        chunk_index: 0,
        event_record_id: 2,
    };
    let (_dir, path, fp) = damaged(|b| {
        let chunk = 4096;
        let size1 = u32::from_le_bytes(b[chunk + 516..chunk + 520].try_into().unwrap()) as usize;
        let body = chunk + 512 + size1 + 24;
        b[body..body + 64].fill(0xFF);
    });
    let err = raw_xml(&path, &l, &fp).expect_err("must fail");
    assert!(
        matches!(
            err,
            RawXmlError::RecordUnreadable {
                event_record_id: 2,
                ..
            }
        ),
        "{err:?}"
    );
}

/// A file cut one byte short leaves its last chunk partly present; that chunk is not read.
#[test]
fn chunk_cut_by_one_byte_is_out_of_range() {
    let l = first_locator();
    let (_dir, path, fp) = damaged(|b| {
        b.pop();
    });
    assert_eq!(
        fp.size, 69_631,
        "fixture is 69,632 bytes; copy is one byte shorter"
    );
    let err = raw_xml(&path, &l, &fp).expect_err("must fail");
    assert!(
        matches!(err, RawXmlError::ChunkOutOfRange { chunk_index: 0 }),
        "{err:?}"
    );
}
