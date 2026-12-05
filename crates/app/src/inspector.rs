//! Inspector content (UI plan section 5) as plain data: what the Fields and Provenance tabs
//! say about one row, and the states of the Raw XML tab. The view code lives in `shell.rs`.

use std::{
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use nenrin_core::{
    hash::Fingerprint,
    model::{EventFlags, Severity},
    store::RowView,
    time::{FILETIME_UNIX_EPOCH_TICKS, NS_PER_TICK, TsStatus},
};

use crate::{
    data::{Dataset, format_instant},
    severity,
    tz::{self, ZoneMode},
};

/// Everything the Fields tab shows for one row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fields {
    /// UTC with seven fraction digits, or `None` when the row has no usable instant.
    pub utc: Option<String>,
    /// The same instant in the local zone, only when the toggle is on and the row has one.
    pub local: Option<String>,
    /// The raw FILETIME as stored, always shown.
    pub raw_time: String,
    /// The time status in words; `None` for a clean instant.
    pub time_status: Option<String>,
    pub severity: Severity,
    pub level_word: &'static str,
    pub event_id: Option<u32>,
    pub provider: String,
    pub channel: String,
    pub computer: String,
    pub user: String,
    pub domain: String,
    pub message: String,
    /// Flags that are set, in words; none are shown for a clean row.
    pub flags: Vec<&'static str>,
}

/// Where a row came from (plan 5.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Provenance {
    pub source_ix: u16,
    pub path: Option<PathBuf>,
    pub chunk_index: u32,
    pub event_record_id: u64,
    pub row_id: u32,
    /// Size, modified time and SHA-256 recorded when the file was read (ADR-028).
    pub recorded: Option<Recorded>,
}

/// The fingerprint taken at ingest, as text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recorded {
    pub size: u64,
    /// UTC, seven fraction digits; `None` when the file system gave no mtime.
    pub mtime: Option<String>,
    pub sha256: String,
}

impl Recorded {
    fn of(fingerprint: &Fingerprint) -> Self {
        let mtime = fingerprint
            .mtime
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .and_then(|d| i64::try_from(d.as_nanos()).ok())
            .map(format_instant);
        Self {
            size: fingerprint.size,
            mtime,
            sha256: fingerprint.sha256_hex(),
        }
    }
}

/// The selected row's inspector content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detail {
    pub fields: Fields,
    pub provenance: Provenance,
}

/// The raw FILETIME in decimal and hex, as it sits in the record.
pub fn raw_time_text(ts_raw: u64) -> String {
    format!("FILETIME {ts_raw} (0x{ts_raw:016x})")
}

/// Why an instant is not shown as a date (plan 5.1: words and the raw value, never a clamp).
pub fn time_status_text(status: TsStatus, ts_raw: u64) -> Option<String> {
    match status {
        TsStatus::Ok => None,
        TsStatus::AssumedTz => Some("Time zone assumed (UTC)".into()),
        TsStatus::AmbiguousTz => Some("Time zone ambiguous".into()),
        TsStatus::Unknown => Some("Unknown time: the record holds no timestamp".into()),
        TsStatus::OutOfRange => Some(out_of_range_text(ts_raw)),
    }
}

/// The side of the `i64` nanosecond range a FILETIME falls on.
fn out_of_range_text(ts_raw: u64) -> String {
    let ns = (i128::from(ts_raw) - i128::from(FILETIME_UNIX_EPOCH_TICKS)) * i128::from(NS_PER_TICK);
    if ns < i128::from(i64::MIN) {
        "Out of range: before 1677-09-21".into()
    } else if ns > i128::from(i64::MAX) {
        "Out of range: after 2262-04-11".into()
    } else {
        "Out of range".into()
    }
}

/// Set flags in words.
pub fn flag_words(flags: EventFlags) -> Vec<&'static str> {
    [
        (EventFlags::RECOVERED, "Recovered"),
        (EventFlags::PARTIAL_PARSE, "Partial parse"),
    ]
    .into_iter()
    .filter(|(flag, _)| flags.contains(*flag))
    .map(|(_, word)| word)
    .collect()
}

fn fields(view: &RowView<'_>, zone: ZoneMode) -> Fields {
    let status = view.ts_status();
    let has_instant = status.has_instant();
    let utc = has_instant.then(|| format_instant(view.ts_utc_ns()));
    let local = (has_instant && zone == ZoneMode::Local).then(|| {
        let wall = tz::to_wall_ns(view.ts_utc_ns(), tz::provider(zone));
        let offset = tz::offset_label(view.ts_utc_ns(), tz::provider(zone));
        format!("{} ({offset})", format_instant(wall))
    });
    let log_always = view.level() == Some(0);
    let severity = if log_always {
        Severity::Info
    } else {
        view.severity()
    };
    Fields {
        utc,
        local,
        raw_time: raw_time_text(view.ts_raw()),
        time_status: time_status_text(status, view.ts_raw()),
        severity,
        level_word: if log_always {
            "Information (LogAlways)"
        } else {
            severity::label(severity)
        },
        event_id: view.event_code(),
        provider: view.provider().unwrap_or_default().into(),
        channel: view.channel().unwrap_or_default().into(),
        computer: view.host().unwrap_or_default().into(),
        user: view.user().unwrap_or_default().into(),
        domain: view.domain().unwrap_or_default().into(),
        message: view.message().into(),
        flags: flag_words(view.flags()),
    }
}

impl Detail {
    /// The inspector content for store row `id`, or `None` when the id is out of range.
    pub fn of(data: &Dataset, id: u32) -> Option<Self> {
        let view = data.loaded.store.row(id)?;
        let source_ix = view.source_ix();
        Some(Self {
            fields: fields(&view, data.zone()),
            provenance: Provenance {
                source_ix,
                path: data.paths.get(usize::from(source_ix)).cloned(),
                chunk_index: view.chunk_index(),
                event_record_id: view.event_record_id(),
                row_id: id,
                recorded: data
                    .loaded
                    .fingerprints
                    .get(usize::from(source_ix))
                    .map(Recorded::of),
            },
        })
    }
}

/// States of the Raw XML tab (plan 5.3, 5.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RawXml {
    /// The tab has not been opened for this row yet.
    Idle,
    Loading,
    /// The record XML and the "Rendered from chunk C, record R" line.
    Ready {
        xml: String,
        note: String,
    },
    /// The file is gone, unreadable, or differs from the recorded size or mtime.
    SourceMoved {
        reason: MovedReason,
        expected: PathBuf,
    },
    /// The chosen file's size or SHA-256 differs from the recorded values.
    WrongFile {
        message: String,
    },
    /// The chunk or record could not be re-read.
    Failed(String),
}

/// Why the source file cannot be used as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MovedReason {
    Missing,
    Changed,
}

impl MovedReason {
    /// The headline of the "source file moved" state.
    pub fn headline(self) -> &'static str {
        match self {
            Self::Missing => "Source file not found.",
            Self::Changed => "Source file changed since ingest.",
        }
    }
}

/// The lines that name the file Raw XML expects: its path, then size and SHA-256 recorded at
/// ingest. Shown by every Raw XML state that asks the user to pick or verify a file.
pub fn expected_lines(expected: &Path, recorded: Option<&Recorded>) -> Vec<String> {
    let mut lines = vec![format!("Expected: {}", expected.display())];
    if let Some(r) = recorded {
        lines.push(format!(
            "Size {} bytes \u{b7} SHA-256 {}",
            crate::shell::group_thousands(r.size as usize),
            r.sha256
        ));
    }
    lines
}

/// Whether choosing another row must start the Raw XML read: the tab is already showing and a
/// row is selected. Without it the tab keeps waiting for a load nobody started.
pub fn raw_load_on_select(raw_tab_open: bool, selected: Option<u32>) -> bool {
    raw_tab_open && selected.is_some()
}

/// `chunk 12, chunk record 48,217`. The number is the record's place in its chunk (the
/// locator), which the XML's own `<EventRecordID>` can differ from, so the word says which.
pub fn locator_text(chunk_index: u32, chunk_record: u64) -> String {
    format!(
        "chunk {chunk_index}, chunk record {}",
        crate::shell::group_thousands(chunk_record as usize)
    )
}

/// `Rendered from chunk 12, chunk record 48,217 \u{b7} EventRecordID 90,001`; the second part
/// only when the XML held one.
pub fn rendered_note(chunk_index: u32, chunk_record: u64, xml_record_id: Option<u64>) -> String {
    let mut note = format!("Rendered from {}", locator_text(chunk_index, chunk_record));
    if let Some(id) = xml_record_id {
        note.push_str(&format!(
            " \u{b7} EventRecordID {}",
            crate::shell::group_thousands(id as usize)
        ));
    }
    note
}

/// `69,632 bytes`, or `1,234,567 bytes (1 MB)` from a megabyte up: below that the rounded
/// figure would read `0 MB`.
pub fn size_text(size: u64) -> String {
    let exact = format!("{} bytes", crate::shell::group_thousands(size as usize));
    if size < 1_000_000 {
        return exact;
    }
    format!("{exact} ({})", crate::shell::format_bytes(size))
}

/// The directory-free name of a path, for short labels.
pub fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{test_dataset, test_dataset_at_level};

    #[test]
    fn out_of_range_names_the_side_and_keeps_the_raw_value() {
        // Spec: plan 5.1 ("Out of range: before 1677-09-21"), ADR-027 (flagged, never clamped).
        // FILETIME 1 is year 1601, far below the i64 ns floor (1677-09-21); u64::MAX is far above 2262.
        assert_eq!(
            time_status_text(TsStatus::OutOfRange, 1).as_deref(),
            Some("Out of range: before 1677-09-21")
        );
        assert_eq!(
            time_status_text(TsStatus::OutOfRange, u64::MAX).as_deref(),
            Some("Out of range: after 2262-04-11")
        );
        assert_eq!(raw_time_text(1), "FILETIME 1 (0x0000000000000001)");
    }

    #[test]
    fn other_statuses_are_worded_and_a_clean_instant_has_none() {
        assert_eq!(time_status_text(TsStatus::Ok, 5), None);
        assert!(
            time_status_text(TsStatus::Unknown, 0)
                .expect("unknown")
                .contains("Unknown time")
        );
        assert!(
            time_status_text(TsStatus::AssumedTz, 5)
                .expect("assumed")
                .contains("assumed")
        );
    }

    #[test]
    fn an_unusable_instant_has_no_date_even_in_local_mode() {
        let data = test_dataset(&[(0, TsStatus::OutOfRange)]).with_zone(ZoneMode::Local);
        let detail = Detail::of(&data, 0).expect("row 0");
        assert_eq!(detail.fields.utc, None);
        assert_eq!(detail.fields.local, None);
        assert!(detail.fields.time_status.is_some());
    }

    #[test]
    fn utc_shows_seven_digits_and_local_appears_only_with_the_toggle() {
        let rows = [(1_704_067_200_123_456_700, TsStatus::Ok)];
        let utc = Detail::of(&test_dataset(&rows), 0).expect("row 0").fields;
        assert_eq!(utc.utc.as_deref(), Some("2024-01-01 00:00:00.1234567"));
        assert_eq!(utc.local, None);
        let local = Detail::of(&test_dataset(&rows).with_zone(ZoneMode::Local), 0)
            .expect("row 0")
            .fields;
        // Local text ends with the offset in force; its date part depends on the host zone.
        assert!(local.local.expect("local line").ends_with(')'));
    }

    #[test]
    fn level_zero_reads_information_with_log_always() {
        let data = test_dataset_at_level(&[(100, TsStatus::Ok)], 0);
        let fields = Detail::of(&data, 0).expect("row 0").fields;
        assert_eq!(fields.level_word, "Information (LogAlways)");
        assert_eq!(fields.severity, Severity::Info);
    }

    #[test]
    fn provenance_names_the_chunk_the_record_and_the_row() {
        let data = test_dataset(&[(1, TsStatus::Ok), (2, TsStatus::Ok)]);
        let p = Detail::of(&data, 1).expect("row 1").provenance;
        // The test rows use record id = row id in chunk 0 of source 0.
        assert_eq!(
            (p.source_ix, p.chunk_index, p.event_record_id, p.row_id),
            (0, 0, 1, 1)
        );
    }

    #[test]
    fn an_unknown_row_id_has_no_detail() {
        assert_eq!(Detail::of(&test_dataset(&[(1, TsStatus::Ok)]), 5), None);
    }

    #[test]
    fn flags_are_listed_only_when_set() {
        assert!(flag_words(EventFlags::default()).is_empty());
        let mut flags = EventFlags::default();
        flags.insert(EventFlags::PARTIAL_PARSE);
        assert_eq!(flag_words(flags), ["Partial parse"]);
        flags.insert(EventFlags::RECOVERED);
        assert_eq!(flag_words(flags), ["Recovered", "Partial parse"]);
    }

    #[test]
    fn selecting_another_row_with_the_raw_tab_open_starts_a_load() {
        // Window run: row A, Raw XML open, row B left the pane on "Reading..." forever.
        assert!(raw_load_on_select(true, Some(7)));
        assert!(!raw_load_on_select(true, None), "no row, nothing to read");
        assert!(
            !raw_load_on_select(false, Some(7)),
            "loads when the tab is opened instead"
        );
    }

    #[test]
    fn the_rendered_note_names_the_chunk_record_and_the_xml_event_record_id() {
        assert_eq!(
            rendered_note(12, 48_217, None),
            "Rendered from chunk 12, chunk record 48,217"
        );
        // Fixture new-user-security.evtx: chunk record 1 holds EventRecordID 111 (window run).
        assert_eq!(
            rendered_note(0, 1, Some(111)),
            "Rendered from chunk 0, chunk record 1 \u{b7} EventRecordID 111"
        );
    }

    #[test]
    fn small_files_show_exact_bytes_without_a_zero_mb_suffix() {
        assert_eq!(size_text(69_632), "69,632 bytes");
        assert_eq!(size_text(999_999), "999,999 bytes");
        assert_eq!(size_text(1_234_567), "1,234,567 bytes (1 MB)");
    }

    #[test]
    fn the_source_lines_keep_the_expected_path_size_and_hash() {
        // Window run: after "Verify hash" on a missing file the pane lost all three.
        let recorded = Recorded {
            size: 69_632,
            mtime: None,
            sha256: "ab".repeat(32),
        };
        let lines = expected_lines(Path::new("/evidence/a.evtx"), Some(&recorded));
        assert_eq!(lines[0], "Expected: /evidence/a.evtx");
        assert_eq!(
            lines[1],
            format!("Size 69,632 bytes \u{b7} SHA-256 {}", "ab".repeat(32))
        );
        assert_eq!(expected_lines(Path::new("/x"), None).len(), 1);
    }
}
