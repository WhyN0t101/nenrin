//! Export of the visible rows (R1 item 3): runs `core::export` on a background thread for the
//! dataset as it is shown (its filter, order and zone) and turns the outcome into sentences.
//! The window code lives in `shell.rs`.

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    thread,
};

use nenrin_core::{
    export::{self, ExportError, ExportOutcome, ExportRequest, ExportSource, Format},
    hash::to_hex,
};

use crate::{
    data::Dataset,
    shell::{ExportNote, group_thousands},
};

/// How an export ended.
#[derive(Debug)]
pub enum Done {
    Written(ExportOutcome),
    Failed(ExportError),
    /// The export thread ended without a result, which means it panicked.
    Died,
}

/// A running export. Poll [`ExportHandle::try_finish`]; dropping the handle cancels the export,
/// which leaves no partial file.
pub struct ExportHandle {
    cancel: Arc<AtomicBool>,
    written: Arc<AtomicU64>,
    total: u64,
    result: mpsc::Receiver<Result<ExportOutcome, ExportError>>,
}

impl ExportHandle {
    /// Asks the export thread to stop; whatever it wrote so far is removed.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// Rows written so far and rows to write.
    pub fn progress(&self) -> (u64, u64) {
        (self.written.load(Ordering::Relaxed), self.total)
    }

    /// `Some` once the export thread answered, `None` while it still writes.
    pub fn try_finish(&self) -> Option<Done> {
        match self.result.try_recv() {
            Ok(Ok(outcome)) => Some(Done::Written(outcome)),
            Ok(Err(error)) => Some(Done::Failed(error)),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Done::Died),
        }
    }
}

impl Drop for ExportHandle {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// Starts writing `data` as `format` to `output` (and `<output>.manifest.json` beside it).
/// An existing file is never replaced: the user is told to pick another name.
pub fn spawn(data: Arc<Dataset>, format: Format, output: PathBuf) -> ExportHandle {
    let cancel = Arc::new(AtomicBool::new(false));
    let written = Arc::new(AtomicU64::new(0));
    let total = data.shown() as u64;
    let (tx, result) = mpsc::channel();
    let (thread_cancel, thread_written) = (cancel.clone(), written.clone());
    thread::spawn(move || {
        let outcome = write(&data, format, &output, &thread_cancel, &thread_written);
        // The receiver is gone when the window closed; nothing left to tell.
        let _ = tx.send(outcome);
    });
    ExportHandle {
        cancel,
        written,
        total,
        result,
    }
}

fn write(
    data: &Dataset,
    format: Format,
    output: &Path,
    cancel: &AtomicBool,
    written: &AtomicU64,
) -> Result<ExportOutcome, ExportError> {
    let sources: Vec<ExportSource<'_>> = data
        .paths
        .iter()
        .zip(&data.loaded.fingerprints)
        .zip(&data.loaded.reports)
        .map(|((path, fingerprint), report)| ExportSource {
            path,
            fingerprint,
            report,
        })
        .collect();
    let request = ExportRequest {
        store: &data.loaded.store,
        result: data.result(),
        filter: data.filter(),
        dir: data.sort(),
        zone: data.zone().label(),
        sources: &sources,
        format,
        output,
        overwrite: false,
    };
    export::export(&request, cancel, &|rows, _| {
        written.store(rows, Ordering::Relaxed);
    })
}

/// The name the save prompt starts with: the first source's name plus `-export` and the
/// format's extension.
pub fn suggested_name(data: &Dataset, format: Format) -> String {
    let stem = data
        .paths
        .first()
        .and_then(|path| path.file_stem())
        .map_or_else(
            || "nenrin".to_string(),
            |s| s.to_string_lossy().into_owned(),
        );
    format!("{stem}-export.{}", extension(format))
}

/// File extension of `format`, for the name the save prompt starts with.
pub fn extension(format: Format) -> &'static str {
    match format {
        Format::Csv => "csv",
        Format::Jsonl => "jsonl",
    }
}

/// The result line after a successful export: row count, output name and SHA-256, manifest.
pub fn outcome_text(outcome: &ExportOutcome) -> String {
    format!(
        "Exported {} rows to {} \u{b7} SHA-256 {} \u{b7} manifest {}",
        group_thousands(usize::try_from(outcome.rows).unwrap_or(usize::MAX)),
        file_name(&outcome.output),
        to_hex(&outcome.sha256),
        file_name(&outcome.manifest),
    )
}

/// The sentence for a failed export; `None` for the user's own cancel.
pub fn error_text(error: &ExportError) -> Option<String> {
    match error {
        ExportError::Cancelled => None,
        ExportError::Exists(path) => Some(format!(
            "{} already exists; choose another name. Nothing was written.",
            file_name(path)
        )),
        ExportError::OutputIsInput(path) => Some(format!(
            "{} is an evidence file; choose another name. Nothing was written.",
            file_name(path)
        )),
        ExportError::Io { .. } => Some(format!("{error}. Nothing was written.")),
    }
}

fn file_name(path: &Path) -> String {
    crate::inspector::file_name(path)
}

/// The status-bar note for a finished export; `None` after the user's own cancel.
pub fn note_for(done: &Done) -> Option<ExportNote> {
    match done {
        Done::Written(outcome) => Some(ExportNote::Done(outcome_text(outcome))),
        Done::Failed(error) => error_text(error).map(ExportNote::Failed),
        Done::Died => Some(ExportNote::Failed(
            "the export stopped unexpectedly. Nothing was written.".into(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use nenrin_core::{filter::Filter, filter::SortDir, hash::fingerprint_file};

    use super::*;
    use crate::{loader, tz::ZoneMode};

    fn fixture() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/evtx/new-user-security.evtx")
    }

    fn dataset() -> Arc<Dataset> {
        let handle = loader::spawn(vec![fixture()]);
        for _ in 0..600 {
            if let Some(loader::Finished::Loaded(data)) = handle.try_finish() {
                return data;
            }
            thread::sleep(Duration::from_millis(50));
        }
        panic!("fixture did not load");
    }

    fn scratch(test: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nenrin-r1-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch dir");
        dir
    }

    fn finish(handle: &ExportHandle) -> Done {
        for _ in 0..600 {
            if let Some(done) = handle.try_finish() {
                return done;
            }
            thread::sleep(Duration::from_millis(50));
        }
        panic!("export did not finish in 30 s");
    }

    /// `data` restricted to the event code of its first row.
    fn one_event_code(data: &Arc<Dataset>) -> Arc<Dataset> {
        let code = data
            .loaded
            .store
            .row(0)
            .and_then(|row| row.event_code())
            .expect("an event code");
        let filter = Filter {
            event_codes: vec![code],
            ..Filter::default()
        };
        let result = data.loaded.store.filter(&filter);
        Arc::new(data.with_result(filter, result))
    }

    #[test]
    fn the_export_holds_exactly_the_rows_of_the_filtered_view_and_a_matching_manifest() {
        let all = dataset();
        let data = one_event_code(&all);
        assert!(
            data.shown() > 0 && data.shown() < all.total(),
            "the fixture must have more than one event code"
        );
        let dir = scratch("view");
        let out = dir.join("view.jsonl");
        let done = finish(&spawn(data.clone(), Format::Jsonl, out.clone()));
        let Done::Written(outcome) = done else {
            panic!("expected a written export, got {done:?}");
        };
        let lines = std::fs::read_to_string(&out)
            .expect("output")
            .lines()
            .count();
        let manifest = std::fs::read_to_string(&outcome.manifest).expect("manifest");
        let hash = fingerprint_file(&out).expect("hash").sha256_hex();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(outcome.rows as usize, data.shown());
        assert_eq!(lines, data.shown(), "one JSONL line per visible row");
        assert!(
            manifest.contains(&format!("\"row_count\": {}", data.shown())),
            "{manifest}"
        );
        assert_eq!(
            to_hex(&outcome.sha256),
            hash,
            "the reported hash is the file's"
        );
        assert!(manifest.contains(&hash), "{manifest}");
        assert!(
            manifest.contains("\"field\": \"event_id\""),
            "the manifest names the filter that made the rows: {manifest}"
        );
    }

    #[test]
    fn the_manifest_names_the_zone_and_the_order_that_are_shown() {
        let data = dataset().with_zone(ZoneMode::Local);
        data.set_sort(SortDir::Desc);
        let dir = scratch("zone");
        let out = dir.join("zone.csv");
        let done = finish(&spawn(Arc::new(data), Format::Csv, out.clone()));
        let manifest = std::fs::read_to_string(nenrin_core::export::manifest_path(&out));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(matches!(done, Done::Written(_)), "{done:?}");
        let manifest = manifest.expect("manifest");
        assert!(
            manifest.contains("\"display_zone\": \"Local\""),
            "{manifest}"
        );
        assert!(manifest.contains("\"sort\": \"descending\""), "{manifest}");
    }

    #[test]
    fn descending_order_puts_the_newest_row_first() {
        let first_time = |sort| {
            let data = dataset();
            data.set_sort(sort);
            let dir = scratch(&format!("order-{sort:?}"));
            let out = dir.join("o.jsonl");
            let done = finish(&spawn(data, Format::Jsonl, out.clone()));
            let text = std::fs::read_to_string(&out).unwrap_or_default();
            let _ = std::fs::remove_dir_all(&dir);
            assert!(matches!(done, Done::Written(_)), "{done:?}");
            let line = text.lines().next().expect("a row").to_string();
            let key = "\"timestamp_utc\":\"";
            let at = line.find(key).expect("timestamp key") + key.len();
            line[at..at + 30].to_string()
        };
        assert!(first_time(SortDir::Asc) < first_time(SortDir::Desc));
    }

    #[test]
    fn a_cancelled_export_leaves_no_file() {
        let data = dataset();
        let dir = scratch("cancel");
        let out = dir.join("c.csv");
        let cancel = AtomicBool::new(true);
        let result = write(&data, Format::Csv, &out, &cancel, &AtomicU64::new(0));
        let left = std::fs::read_dir(&dir).expect("dir").count();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(matches!(result, Err(ExportError::Cancelled)), "{result:?}");
        assert_eq!(left, 0, "no output, manifest or temporary file");
        assert_eq!(note_for(&Done::Failed(ExportError::Cancelled)), None);
    }

    #[test]
    fn an_output_path_equal_to_the_evidence_is_refused_and_the_evidence_is_untouched() {
        let data = dataset();
        let before = fingerprint_file(&fixture()).expect("hash");
        let result = write(
            &data,
            Format::Csv,
            &fixture(),
            &AtomicBool::new(false),
            &AtomicU64::new(0),
        );
        let after = fingerprint_file(&fixture()).expect("hash");
        let Err(error) = result else {
            panic!("the evidence path must be refused");
        };
        assert_eq!(before.sha256, after.sha256);
        assert_eq!(
            error_text(&error).as_deref(),
            Some(
                "new-user-security.evtx is an evidence file; choose another name. Nothing was written."
            )
        );
    }

    #[test]
    fn an_existing_output_is_not_replaced() {
        let data = dataset();
        let dir = scratch("exists");
        let out = dir.join("x.csv");
        std::fs::write(&out, b"mine").expect("existing file");
        let done = finish(&spawn(data, Format::Csv, out.clone()));
        let kept = std::fs::read(&out).expect("file");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(kept, b"mine");
        let Done::Failed(error) = done else {
            panic!("expected a refusal, got {done:?}");
        };
        assert_eq!(
            error_text(&error).as_deref(),
            Some("x.csv already exists; choose another name. Nothing was written.")
        );
    }

    #[test]
    fn dropping_the_handle_cancels_the_export() {
        let data = dataset();
        let dir = scratch("drop");
        let out = dir.join("d.csv");
        let handle = spawn(data, Format::Csv, out.clone());
        let flag = handle.cancel.clone();
        drop(handle);
        assert!(flag.load(Ordering::Relaxed));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_result_line_names_rows_file_hash_and_manifest() {
        let outcome = ExportOutcome {
            rows: 1_054_527,
            sha256: [0xab; 32],
            output: PathBuf::from("/home/a/out.csv"),
            manifest: PathBuf::from("/home/a/out.csv.manifest.json"),
        };
        assert_eq!(
            outcome_text(&outcome),
            format!(
                "Exported 1,054,527 rows to out.csv \u{b7} SHA-256 {} \u{b7} manifest out.csv.manifest.json",
                "ab".repeat(32)
            )
        );
    }

    #[test]
    fn the_save_prompt_suggests_the_source_name_with_the_format_extension() {
        let data = dataset();
        assert_eq!(
            suggested_name(&data, Format::Csv),
            "new-user-security-export.csv"
        );
        assert_eq!(
            suggested_name(&data, Format::Jsonl),
            "new-user-security-export.jsonl"
        );
    }
}
