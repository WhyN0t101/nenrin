//! Raw XML on demand (UI plan 5.3, 5.4): reads one record's XML from the source file and maps
//! the core errors to the inspector's states. Blocking; callers run it off the UI thread.

use std::path::Path;

use nenrin_core::{
    host::{HostConfig, ParserMode},
    ipc::SourceCheck,
    model::Locator,
    raw_xml::{self, RawXmlError},
};

use crate::{
    data::Dataset,
    inspector::{MovedReason, RawXml, rendered_note},
    loader,
};

/// XML of store row `id`, re-read by the worker from its source file, or from `chosen` when the
/// user picked another copy. The original is checked by size and mtime; a chosen file by size
/// and SHA-256 on the handle that is read, so it cannot change between check and read (F6).
pub fn load(data: &Dataset, id: u32, chosen: Option<&Path>) -> RawXml {
    load_with(&loader::host_config(), data, id, chosen)
}

/// [`load`] with an explicit worker setup, so a test can point it at a worker that is not there.
fn load_with(config: &HostConfig, data: &Dataset, id: u32, chosen: Option<&Path>) -> RawXml {
    let Some(view) = data.loaded.store.row(id) else {
        return RawXml::Failed("this row is not in the store".into());
    };
    let ix = usize::from(view.source_ix());
    let (Some(expected), Some(recorded)) = (data.paths.get(ix), data.loaded.fingerprints.get(ix))
    else {
        return RawXml::Failed("no record of the source file for this row".into());
    };
    let locator = Locator {
        chunk_index: view.chunk_index(),
        event_record_id: view.event_record_id(),
    };
    let path = chosen.unwrap_or(expected);
    let check = if chosen.is_some() {
        SourceCheck::Sha256
    } else {
        SourceCheck::SizeAndMtime
    };
    let result = raw_xml::raw_xml_with(ParserMode::Worker, config, path, &locator, recorded, check);
    match result {
        Ok(xml) => {
            let event_record_id = xml_event_record_id(&xml);
            RawXml::Ready {
                note: rendered_note(
                    locator.chunk_index,
                    locator.event_record_id,
                    event_record_id,
                ),
                xml,
            }
        }
        Err(error) => map_error(error, expected),
    }
}

/// The `<EventRecordID>` of the record's own XML, which can differ from the record number in
/// the chunk that the locator holds.
pub fn xml_event_record_id(xml: &str) -> Option<u64> {
    const OPEN: &str = "<EventRecordID>";
    let rest = &xml[xml.find(OPEN)? + OPEN.len()..];
    rest[..rest.find('<')?].trim().parse().ok()
}

fn map_error(error: RawXmlError, expected: &Path) -> RawXml {
    let moved = |reason| RawXml::SourceMoved {
        reason,
        expected: expected.to_path_buf(),
    };
    match error {
        RawXmlError::FileMissing { .. } => moved(MovedReason::Missing),
        RawXmlError::SizeChanged { .. } | RawXmlError::MtimeChanged { .. } => {
            moved(MovedReason::Changed)
        }
        RawXmlError::SizeDiffers { .. } => RawXml::WrongFile {
            message: "This file has a different size. Raw XML will not be shown from it.".into(),
        },
        RawXmlError::Sha256Differs => RawXml::WrongFile {
            message: "This file has a different SHA-256. Raw XML will not be shown from it.".into(),
        },
        RawXmlError::ChangedWhileReading => RawXml::WrongFile {
            message:
                "This file changed while it was being read. Raw XML will not be shown from it."
                    .into(),
        },
        other => RawXml::Failed(other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use std::{path::PathBuf, time::Duration};

    use super::*;
    use crate::loader;

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/evtx")
            .join(name)
    }

    fn load_fixture(name: &str) -> std::sync::Arc<Dataset> {
        let handle = loader::spawn(vec![fixture(name)]);
        for _ in 0..600 {
            if let Some(loader::Finished::Loaded(data)) = handle.try_finish() {
                return data;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("fixture did not load");
    }

    #[test]
    fn raw_xml_goes_through_the_worker_never_the_ui_process() {
        // ADR-009, audit 8b W3: with no worker to start, the answer is the worker-not-found
        // sentence; an in-process read would return the XML.
        let data = load_fixture("new-user-security.evtx");
        let id = data
            .id_at(0, nenrin_core::filter::SortDir::Asc)
            .expect("a row");
        let config = HostConfig {
            worker_path: Some(PathBuf::from("/nonexistent/nenrin-parser")),
            ..HostConfig::default()
        };
        match load_with(&config, &data, id, None) {
            RawXml::Failed(message) => assert!(
                message.starts_with(
                    "the parser program was not found or could not be started; the source was not read"
                ),
                "{message}"
            ),
            other => panic!("expected the worker-not-found failure, got {other:?}"),
        }
    }

    #[test]
    fn a_loaded_row_renders_its_record_xml_and_names_chunk_and_record() {
        let data = load_fixture("new-user-security.evtx");
        let id = data
            .id_at(0, nenrin_core::filter::SortDir::Asc)
            .expect("a row");
        let view = data.loaded.store.row(id).expect("row");
        let (chunk, record) = (view.chunk_index(), view.event_record_id());
        match load(&data, id, None) {
            RawXml::Ready { xml, note } => {
                assert!(xml.contains("<Event"), "{xml}");
                // Window run: the fixture's first record is chunk record 1, EventRecordID 111.
                assert!(xml.contains("<EventRecordID>111</EventRecordID>"), "{xml}");
                assert_eq!(note, rendered_note(chunk, record, Some(111)));
                assert_eq!(
                    note,
                    "Rendered from chunk 0, chunk record 1 \u{b7} EventRecordID 111"
                );
            }
            other => panic!("expected XML, got {other:?}"),
        }
    }

    #[test]
    fn a_missing_source_file_is_the_moved_state_with_the_expected_path() {
        let mut data = load_fixture("new-user-security.evtx");
        let gone = std::env::temp_dir().join("nenrin-gone-source.evtx");
        std::sync::Arc::get_mut(&mut data).expect("unshared").paths = vec![gone.clone()];
        match load(&data, 0, None) {
            RawXml::SourceMoved { reason, expected } => {
                assert_eq!(reason, MovedReason::Missing);
                assert_eq!(expected, gone);
            }
            other => panic!("expected the moved state, got {other:?}"),
        }
    }

    #[test]
    fn an_unreadable_file_is_not_reported_as_missing() {
        // Audit 7 F5: permission denied means the file exists; say what the OS said.
        let path = PathBuf::from("/evidence/security.evtx");
        let error = RawXmlError::Io {
            path: path.clone(),
            source: std::io::Error::from(std::io::ErrorKind::PermissionDenied),
        };
        match map_error(error, &path) {
            RawXml::Failed(message) => assert!(message.contains("permission denied"), "{message}"),
            other => panic!("expected a failure with the OS text, got {other:?}"),
        }
    }

    #[test]
    fn a_different_file_is_refused_in_words_before_any_xml_is_shown() {
        // Spec plan 5.4: the sentence names the difference. Another fixture has another size.
        let data = load_fixture("new-user-security.evtx");
        let other = fixture("Application_no_crc32.evtx");
        match load(&data, 0, Some(&other)) {
            RawXml::WrongFile { message } => {
                assert!(message.contains("different"), "{message}");
                assert!(message.contains("Raw XML will not be shown"), "{message}")
            }
            other => panic!("expected the wrong-file state, got {other:?}"),
        }
        assert!(matches!(
            load(&data, 0, Some(&fixture("new-user-security.evtx"))),
            RawXml::Ready { .. }
        ));
    }

    #[test]
    fn a_copy_of_the_same_size_with_another_byte_is_refused_by_sha256() {
        let data = load_fixture("new-user-security.evtx");
        let mut bytes = std::fs::read(fixture("new-user-security.evtx")).expect("fixture");
        let last = bytes.len() - 1;
        bytes[last] ^= 0xff;
        let copy = std::env::temp_dir().join(format!("nenrin-r1-flip-{}.evtx", std::process::id()));
        std::fs::write(&copy, bytes).expect("copy");
        let outcome = load(&data, 0, Some(&copy));
        let _ = std::fs::remove_file(&copy);
        match outcome {
            RawXml::WrongFile { message } => assert!(message.contains("SHA-256"), "{message}"),
            other => panic!("expected the wrong-file state, got {other:?}"),
        }
    }

    #[test]
    fn verifying_a_missing_original_stays_in_the_moved_state_with_the_expected_path() {
        // Window run: "Verify hash" on a missing file dropped path, size and SHA-256.
        let mut data = load_fixture("new-user-security.evtx");
        let gone = std::env::temp_dir().join("nenrin-gone-verify.evtx");
        std::sync::Arc::get_mut(&mut data).expect("unshared").paths = vec![gone.clone()];
        match load(&data, 0, Some(&gone)) {
            RawXml::SourceMoved { reason, expected } => {
                assert_eq!(reason, MovedReason::Missing);
                assert_eq!(expected, gone);
            }
            other => panic!("expected the moved state, got {other:?}"),
        }
    }

    #[test]
    fn the_xml_event_record_id_is_read_from_the_record_not_the_locator() {
        let xml = "<Event><System><EventRecordID>111</EventRecordID></System></Event>";
        assert_eq!(xml_event_record_id(xml), Some(111));
        assert_eq!(xml_event_record_id("<Event/>"), None);
        assert_eq!(xml_event_record_id("<EventRecordID>12"), None);
        assert_eq!(
            xml_event_record_id("<EventRecordID>x</EventRecordID>"),
            None
        );
    }

    #[test]
    fn an_unknown_row_is_a_failure_not_a_panic() {
        let data = load_fixture("new-user-security.evtx");
        assert!(matches!(load(&data, u32::MAX, None), RawXml::Failed(_)));
    }
}
