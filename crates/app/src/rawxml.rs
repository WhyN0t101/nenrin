//! Raw XML on demand (UI plan 5.3, 5.4): reads one record's XML from the source file and maps
//! the core errors to the inspector's states. Blocking; callers run it off the UI thread.

use std::path::Path;

use nenrin_core::{
    hash::Fingerprint,
    model::Locator,
    raw_xml::{self, RawXmlError, VerifyError},
};

use crate::{
    data::Dataset,
    inspector::{MovedReason, RawXml, rendered_note},
};

/// XML of store row `id`, re-read from its source file, or from `chosen` when the user picked
/// another copy (checked by [`verify_chosen`] first).
pub fn load(data: &Dataset, id: u32, chosen: Option<&Path>) -> RawXml {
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
    let recorded = adopt_mtime(recorded, chosen);
    match raw_xml::raw_xml(path, &locator, &recorded) {
        Ok(xml) => RawXml::Ready {
            xml,
            note: rendered_note(locator.chunk_index, locator.event_record_id),
        },
        Err(error) => map_error(error, expected),
    }
}

/// A verified copy has its own mtime, so the recorded one is replaced by the copy's.
fn adopt_mtime(recorded: &Fingerprint, chosen: Option<&Path>) -> Fingerprint {
    let mut recorded = recorded.clone();
    if let Some(path) = chosen {
        recorded.mtime = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    }
    recorded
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
        other => RawXml::Failed(other.to_string()),
    }
}

/// Compares a chosen file with the recorded size, then SHA-256, before any XML is read.
/// `Ok` means the file may be used; `Err` is the sentence for the user.
pub fn verify_chosen(data: &Dataset, id: u32, path: &Path) -> Result<(), String> {
    let recorded = data
        .loaded
        .store
        .row(id)
        .and_then(|view| data.loaded.fingerprints.get(usize::from(view.source_ix())))
        .ok_or("no record of the source file for this row")?;
    raw_xml::verify_source_file(path, recorded).map_err(|error| match error {
        VerifyError::SizeDiffers { .. } => {
            "This file has a different size. Raw XML will not be shown from it.".to_string()
        }
        VerifyError::Sha256Differs => {
            "This file has a different SHA-256. Raw XML will not be shown from it.".to_string()
        }
        VerifyError::Hash(error) => format!("Cannot read this file: {error}"),
    })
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
                assert_eq!(note, rendered_note(chunk, record));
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
    fn a_different_file_is_refused_in_words_before_any_xml_is_read() {
        // Spec plan 5.4: the sentence names the SHA-256 difference. Another fixture has
        // another size, so the size check answers first.
        let data = load_fixture("new-user-security.evtx");
        let other = fixture("Application_no_crc32.evtx");
        let message = verify_chosen(&data, 0, &other).expect_err("different file");
        assert!(message.contains("different"), "{message}");
        assert!(verify_chosen(&data, 0, &fixture("new-user-security.evtx")).is_ok());
    }

    #[test]
    fn an_unknown_row_is_a_failure_not_a_panic() {
        let data = load_fixture("new-user-security.evtx");
        assert!(matches!(load(&data, u32::MAX, None), RawXml::Failed(_)));
    }
}
