//! Export of the filtered, sorted rows as CSV or JSONL, plus a sidecar manifest (NEN-027 C1,
//! C2; ADR-018, ADR-027).
//!
//! Rows are streamed in display order, one at a time. The output and the manifest are written
//! to temporary files in the target folder and renamed into place at the end, so a cancelled
//! or failed export leaves nothing behind. Evidence files are never opened for writing; an
//! output path equal to an input path is refused.
//!
//! CSV cells that a spreadsheet would run as a formula get a leading `'` (ADR-018) and lose
//! their control characters; an embedded `\n` is kept inside the quoted cell. JSONL keeps the
//! raw values.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::VERSION;
use crate::filter::{Filter, FilterResult, SortDir};
use crate::hash::{Fingerprint, to_hex};
use crate::model::{PARSER_VERSION, SourceReport, SourceStatus};
use crate::store::{RowView, Store};
use crate::time::TsStatus;

/// Rows between two cancel checks and progress calls.
const BLOCK: u64 = 4096;

/// Column names, in output order.
pub const COLUMNS: [&str; 12] = [
    "timestamp_utc",
    "time_status",
    "raw_timestamp",
    "level",
    "event_id",
    "channel",
    "provider",
    "computer",
    "user",
    "message",
    "source_file",
    "record_id",
];

/// Output format of an export; the analyst picks it, the manifest records it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Csv,
    Jsonl,
}

/// One input file as recorded at load; the index is its `source_ix`.
#[derive(Debug, Clone, Copy)]
pub struct ExportSource<'a> {
    pub path: &'a Path,
    pub fingerprint: &'a Fingerprint,
    /// How the load of this source ended; the manifest records it so a partial source shows.
    pub report: &'a SourceReport,
}

/// What to export and where. `result` must come from `store.filter(filter)`.
pub struct ExportRequest<'a> {
    pub store: &'a Store,
    pub result: &'a FilterResult,
    pub filter: &'a Filter,
    pub dir: SortDir,
    /// Name of the display zone shown to the analyst, recorded in the manifest.
    pub zone: &'a str,
    pub sources: &'a [ExportSource<'a>],
    pub format: Format,
    pub output: &'a Path,
    /// Replace an existing output or manifest; without it an existing file is an error.
    pub overwrite: bool,
}

/// What was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportOutcome {
    pub rows: u64,
    pub sha256: [u8; 32],
    pub output: PathBuf,
    pub manifest: PathBuf,
}

/// Why an export did not finish; a failed or cancelled run leaves no new output or manifest.
#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("the output path is the evidence file {}", .0.display())]
    OutputIsInput(PathBuf),
    #[error("{} already exists", .0.display())]
    Exists(PathBuf),
    #[error("export cancelled")]
    Cancelled,
    #[error("cannot write {}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
}

/// Path of the manifest written beside `output`: the file name plus `.manifest.json`.
pub fn manifest_path(output: &Path) -> PathBuf {
    let mut name = output.file_name().unwrap_or_default().to_os_string();
    name.push(".manifest.json");
    output.with_file_name(name)
}

/// Writes the export. `progress` gets `(rows written, rows in total)` about every
/// [`BLOCK`] rows; `cancel` is read at the same points.
pub fn export(
    req: &ExportRequest<'_>,
    cancel: &AtomicBool,
    progress: &dyn Fn(u64, u64),
) -> Result<ExportOutcome, ExportError> {
    let manifest = manifest_path(req.output);
    refuse_evidence(req, &manifest)?;
    if !req.overwrite {
        for path in [req.output, manifest.as_path()] {
            if path.exists() {
                return Err(ExportError::Exists(path.to_path_buf()));
            }
        }
    }
    let data = TempFile::create(req.output)?;
    let (rows, sha256) = write_rows(req, &data, cancel, progress)?;
    let manifest_text = manifest_json(req, rows, &sha256);
    let manifest_tmp = TempFile::create(&manifest)?;
    manifest_tmp.write_all(manifest_text.as_bytes())?;
    place_pair(
        [(&data, req.output), (&manifest_tmp, &manifest)],
        req.overwrite,
    )?;
    Ok(ExportOutcome {
        rows,
        sha256,
        output: req.output.to_path_buf(),
        manifest,
    })
}

/// A name next to `target` for a file that is only kept until the swap is done.
fn side_name(target: &Path, tag: &str) -> PathBuf {
    let mut name = std::ffi::OsString::from(".");
    name.push(target.file_name().unwrap_or_default());
    name.push(format!(".{}.{tag}", std::process::id()));
    target.with_file_name(name)
}

fn io_at(path: &Path) -> impl FnOnce(io::Error) -> ExportError + '_ {
    move |source| ExportError::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// Moves each finished temporary file onto its target, as one step that either completes or
/// leaves the targets as they were.
///
/// Without `overwrite` the name is claimed with an exclusive create right before the rename, so
/// a file that appeared while the export ran (minutes at 1M rows) is never replaced. With
/// `overwrite` an old file is renamed aside first and only deleted once every new file is in
/// place; on a failure the old files come back and the new ones are removed.
fn place_pair(files: [(&TempFile, &Path); 2], overwrite: bool) -> Result<(), ExportError> {
    let mut claimed: Vec<&Path> = Vec::new();
    let mut aside: Vec<(PathBuf, &Path)> = Vec::new();
    let mut placed: Vec<&Path> = Vec::new();
    let result = (|| {
        for (_, target) in files {
            if overwrite {
                if target.exists() {
                    let backup = side_name(target, "old");
                    fs::rename(target, &backup).map_err(io_at(target))?;
                    aside.push((backup, target));
                }
            } else {
                match OpenOptions::new().write(true).create_new(true).open(target) {
                    Ok(_) => claimed.push(target),
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                        return Err(ExportError::Exists(target.to_path_buf()));
                    }
                    Err(e) => return Err(io_at(target)(e)),
                }
            }
        }
        for (temp, target) in files {
            fs::rename(&temp.path, target).map_err(io_at(target))?;
            placed.push(target);
        }
        Ok(())
    })();
    if result.is_err() {
        for target in placed.iter().chain(&claimed) {
            let _ = fs::remove_file(target);
        }
        for (backup, target) in &aside {
            let _ = fs::rename(backup, target);
        }
    } else {
        for (backup, _) in &aside {
            let _ = fs::remove_file(backup);
        }
    }
    result
}

/// Same file, as far as the operating system can tell; a path that does not exist yet is
/// compared as written.
fn same_file(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

fn refuse_evidence(req: &ExportRequest<'_>, manifest: &Path) -> Result<(), ExportError> {
    for source in req.sources {
        for target in [req.output, manifest] {
            if same_file(target, source.path) {
                return Err(ExportError::OutputIsInput(source.path.to_path_buf()));
            }
        }
    }
    Ok(())
}

/// A file being written next to its final name; removed on drop unless persisted.
struct TempFile {
    path: PathBuf,
    file: std::cell::RefCell<Option<File>>,
}

impl TempFile {
    fn create(target: &Path) -> Result<Self, ExportError> {
        let mut name = std::ffi::OsString::from(".");
        name.push(target.file_name().unwrap_or_default());
        name.push(format!(".{}.tmp", std::process::id()));
        let path = target.with_file_name(name);
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|source| ExportError::Io {
                path: path.clone(),
                source,
            })?;
        Ok(Self {
            path,
            file: std::cell::RefCell::new(Some(file)),
        })
    }

    fn io_error(&self, source: io::Error) -> ExportError {
        ExportError::Io {
            path: self.path.clone(),
            source,
        }
    }

    fn take_file(&self) -> Option<File> {
        self.file.borrow_mut().take()
    }

    fn write_all(&self, bytes: &[u8]) -> Result<(), ExportError> {
        let mut file = self
            .take_file()
            .ok_or_else(|| self.io_error(io::Error::other("closed")))?;
        file.write_all(bytes)
            .and_then(|()| file.sync_all())
            .map_err(|e| self.io_error(e))
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        // After a successful rename the temporary name is gone and this does nothing.
        let _ = fs::remove_file(&self.path);
    }
}

/// Hashes everything that passes through to the file.
struct HashingWriter<W> {
    inner: W,
    hasher: Sha256,
}

impl<W: Write> Write for HashingWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.hasher.update(buf.get(..n).unwrap_or_default());
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

fn write_rows(
    req: &ExportRequest<'_>,
    data: &TempFile,
    cancel: &AtomicBool,
    progress: &dyn Fn(u64, u64),
) -> Result<(u64, [u8; 32]), ExportError> {
    let file = data
        .take_file()
        .ok_or_else(|| data.io_error(io::Error::other("closed")))?;
    let mut out = BufWriter::with_capacity(
        1 << 16,
        HashingWriter {
            inner: file,
            hasher: Sha256::new(),
        },
    );
    let total = req.result.count() as u64;
    let fail = |e: io::Error| data.io_error(e);
    if req.format == Format::Csv {
        write_csv_line(&mut out, COLUMNS.iter().map(|c| (*c).to_owned())).map_err(fail)?;
    }
    let mut rows = 0_u64;
    for pos in 0..req.result.count() {
        if rows.is_multiple_of(BLOCK) {
            if cancel.load(Ordering::Relaxed) {
                return Err(ExportError::Cancelled);
            }
            progress(rows, total);
        }
        let Some(row) = req
            .result
            .get(req.dir, pos)
            .and_then(|id| req.store.row(id))
        else {
            continue;
        };
        let cells = Cells::of(&row, req.sources);
        match req.format {
            Format::Csv => write_csv_line(&mut out, cells.csv()).map_err(fail)?,
            Format::Jsonl => {
                serde_json::to_writer(&mut out, &cells.json())
                    .map_err(io::Error::from)
                    .and_then(|()| out.write_all(b"\n"))
                    .map_err(fail)?;
            }
        }
        rows += 1;
    }
    progress(rows, total);
    out.flush().map_err(fail)?;
    let hashing = out.into_inner().map_err(|e| fail(e.into_error()))?;
    hashing.inner.sync_all().map_err(fail)?;
    Ok((rows, hashing.hasher.finalize().into()))
}

/// The values of one row before they are written in either format.
struct Cells {
    timestamp: Option<String>,
    status: &'static str,
    raw_timestamp: Option<String>,
    level: Option<String>,
    event_id: Option<u32>,
    channel: Option<String>,
    provider: Option<String>,
    computer: Option<String>,
    user: Option<String>,
    message: String,
    source_file: String,
    record_id: u64,
}

impl Cells {
    fn of(row: &RowView<'_>, sources: &[ExportSource<'_>]) -> Self {
        let status = row.ts_status();
        let own = |s: Option<&str>| s.map(str::to_owned);
        Self {
            timestamp: status
                .has_instant()
                .then(|| format_rfc3339_ns(row.ts_utc_ns())),
            status: status_name(status),
            // The FILETIME as the file holds it; only given where the instant is not trusted.
            raw_timestamp: (status != TsStatus::Ok).then(|| row.ts_raw().to_string()),
            level: row.level().map(level_name),
            event_id: row.event_code(),
            channel: own(row.channel()),
            provider: own(row.provider()),
            computer: own(row.host()),
            user: own(row.user()),
            message: row.message().to_owned(),
            source_file: sources
                .get(usize::from(row.source_ix()))
                .map(|s| s.path.display().to_string())
                .unwrap_or_default(),
            record_id: row.event_record_id(),
        }
    }

    fn csv(&self) -> impl Iterator<Item = String> {
        let text = |s: &Option<String>| s.clone().unwrap_or_default();
        [
            text(&self.timestamp),
            self.status.to_owned(),
            text(&self.raw_timestamp),
            text(&self.level),
            self.event_id.map(|c| c.to_string()).unwrap_or_default(),
            text(&self.channel),
            text(&self.provider),
            text(&self.computer),
            text(&self.user),
            self.message.clone(),
            self.source_file.clone(),
            self.record_id.to_string(),
        ]
        .into_iter()
    }

    fn json(&self) -> Value {
        json!({
            "timestamp_utc": self.timestamp,
            "time_status": self.status,
            "raw_timestamp": self.raw_timestamp,
            "level": self.level,
            "event_id": self.event_id,
            "channel": self.channel,
            "provider": self.provider,
            "computer": self.computer,
            "user": self.user,
            "message": self.message,
            "source_file": self.source_file,
            "record_id": self.record_id,
        })
    }
}

fn status_name(status: TsStatus) -> &'static str {
    match status {
        TsStatus::Ok => "ok",
        TsStatus::Unknown => "unknown",
        TsStatus::OutOfRange => "out_of_range",
        TsStatus::AssumedTz => "assumed_tz",
        TsStatus::AmbiguousTz => "ambiguous_tz",
    }
}

/// EVTX `Level` by its Windows name; an unlisted value is written as its number.
fn level_name(level: u8) -> String {
    match level {
        0 => "log_always".into(),
        1 => "critical".into(),
        2 => "error".into(),
        3 => "warning".into(),
        4 => "information".into(),
        5 => "verbose".into(),
        n => n.to_string(),
    }
}

// ---------------------------------------------------------------------------------------------
// CSV

fn is_formula_start(c: char) -> bool {
    matches!(c, '=' | '+' | '-' | '@' | '\t' | '\r')
}

/// Bidirectional controls (not `Cc`): they reorder how a cell reads in a spreadsheet, so a
/// file name or a command can look like something else. CSV only; JSONL keeps them.
fn is_bidi_control(c: char) -> bool {
    matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// One CSV cell: formula guard (ADR-018), control and bidirectional control characters
/// stripped except `\n`, RFC 4180 quoting.
pub fn csv_cell(raw: &str) -> String {
    let stripped: String = raw
        .chars()
        .filter(|&c| c == '\n' || !(c.is_control() || is_bidi_control(c)))
        .collect();
    // Both the raw and the stripped start count: "\u{1}=1+1" is a formula once the control
    // character is gone.
    let guard = raw.chars().next().is_some_and(is_formula_start)
        || stripped.chars().next().is_some_and(is_formula_start);
    let text = if guard {
        format!("'{stripped}")
    } else {
        stripped
    };
    if text.contains([',', '"', '\n']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text
    }
}

fn write_csv_line(out: &mut impl Write, cells: impl Iterator<Item = String>) -> io::Result<()> {
    for (i, cell) in cells.enumerate() {
        if i > 0 {
            out.write_all(b",")?;
        }
        out.write_all(csv_cell(&cell).as_bytes())?;
    }
    out.write_all(b"\n")
}

// ---------------------------------------------------------------------------------------------
// Time

/// `YYYY-MM-DDTHH:MM:SS.nnnnnnnnnZ` for `ts_ns` nanoseconds since the Unix epoch.
pub fn format_rfc3339_ns(ts_ns: i64) -> String {
    let secs = ts_ns.div_euclid(1_000_000_000);
    let nanos = ts_ns.rem_euclid(1_000_000_000);
    format!("{}.{nanos:09}Z", format_secs(secs))
}

/// `YYYY-MM-DDTHH:MM:SS` of `secs` since the Unix epoch (proleptic Gregorian, UTC).
fn format_secs(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Civil date from days since 1970-01-01 (H. Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}",
        rem / 3_600,
        rem % 3_600 / 60,
        rem % 60
    )
}

fn format_system_time(t: SystemTime) -> String {
    let secs = match t.duration_since(UNIX_EPOCH) {
        Ok(d) => i64::try_from(d.as_secs()).unwrap_or(i64::MAX),
        Err(e) => i64::try_from(e.duration().as_secs()).map_or(i64::MIN, |s| -s),
    };
    format!("{}Z", format_secs(secs))
}

// ---------------------------------------------------------------------------------------------
// Manifest

fn filter_fields(filter: &Filter) -> Vec<Value> {
    let mut fields = Vec::new();
    let mut add = |field: &str, values: Vec<Value>| {
        if !values.is_empty() {
            fields.push(json!({ "field": field, "values": values }));
        }
    };
    if let Some((from, to)) = filter.time_range {
        add(
            "time_range",
            vec![json!(format_rfc3339_ns(from)), json!(format_rfc3339_ns(to))],
        );
    }
    add(
        "event_id",
        filter.event_codes.iter().map(|v| json!(v)).collect(),
    );
    add(
        "channel",
        filter.channels.iter().map(|v| json!(v)).collect(),
    );
    add(
        "provider",
        filter.providers.iter().map(|v| json!(v)).collect(),
    );
    add("computer", filter.hosts.iter().map(|v| json!(v)).collect());
    add("user", filter.users.iter().map(|v| json!(v)).collect());
    add("level", filter.levels.iter().map(|v| json!(v)).collect());
    if let Some(text) = filter.text.as_deref().filter(|t| !t.is_empty()) {
        add("message_contains", vec![json!(text)]);
    }
    fields
}

fn manifest_json(req: &ExportRequest<'_>, rows: u64, sha256: &[u8; 32]) -> String {
    let sources: Vec<Value> = req
        .sources
        .iter()
        .enumerate()
        .map(|(index, s)| {
            json!({
                "index": index,
                "path": s.path.display().to_string(),
                "size": s.fingerprint.size,
                "mtime_utc": s.fingerprint.mtime.map(format_system_time),
                "sha256": s.fingerprint.sha256_hex(),
                "status": match s.report.status {
                    SourceStatus::Complete => "complete",
                    SourceStatus::Partial => "partial",
                    SourceStatus::Failed => "failed",
                    SourceStatus::Cancelled => "cancelled",
                },
                "records_ok": s.report.records_ok,
                "records_skipped": s.report.records_skipped,
                "issue_counts": s.report.issue_counts.iter()
                    .map(|(code, n)| (format!("{code:?}"), json!(n)))
                    .collect::<serde_json::Map<String, Value>>(),
            })
        })
        .collect();
    let manifest = json!({
        "tool": { "name": "nenrin", "version": VERSION },
        "parser": { "worker_version": VERSION, "parser_version": PARSER_VERSION },
        "sources": sources,
        "filter": filter_fields(req.filter),
        "sort": match req.dir {
            SortDir::Asc => "ascending",
            SortDir::Desc => "descending",
        },
        "display_zone": req.zone,
        "format": match req.format {
            Format::Csv => "csv",
            Format::Jsonl => "jsonl",
        },
        "row_count": rows,
        "output": {
            "file": req.output.file_name().map(|n| n.to_string_lossy().into_owned()),
            "sha256": to_hex(sha256),
        },
        "exported_at_utc": format_system_time(SystemTime::now()),
    });
    // Serialising a `Value` cannot fail.
    serde_json::to_string_pretty(&manifest).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pair_that_cannot_be_completed_leaves_the_old_files_in_place() {
        let tmp = std::env::temp_dir().join(format!("nenrin-pair-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).expect("dir");
        let (out, man) = (tmp.join("e.csv"), tmp.join("e.csv.manifest.json"));
        fs::write(&out, b"old output").expect("write");
        fs::write(&man, b"old manifest").expect("write");
        let data = TempFile::create(&out).expect("temp");
        data.write_all(b"new output").expect("write");
        let manifest = TempFile::create(&man).expect("temp");
        manifest.write_all(b"new manifest").expect("write");
        // The second rename fails because its source is gone.
        fs::remove_file(&manifest.path).expect("remove");
        let result = place_pair([(&data, &out), (&manifest, &man)], true);
        assert!(matches!(result, Err(ExportError::Io { .. })));
        assert_eq!(fs::read(&out).expect("read"), b"old output");
        assert_eq!(fs::read(&man).expect("read"), b"old manifest");
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_completed_pair_replaces_both_and_keeps_no_backup() {
        let tmp = std::env::temp_dir().join(format!("nenrin-pair-ok-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).expect("dir");
        let (out, man) = (tmp.join("e.csv"), tmp.join("e.csv.manifest.json"));
        fs::write(&out, b"old output").expect("write");
        let data = TempFile::create(&out).expect("temp");
        data.write_all(b"new output").expect("write");
        let manifest = TempFile::create(&man).expect("temp");
        manifest.write_all(b"new manifest").expect("write");
        place_pair([(&data, &out), (&manifest, &man)], true).expect("place");
        assert_eq!(fs::read(&out).expect("read"), b"new output");
        assert_eq!(fs::read(&man).expect("read"), b"new manifest");
        assert_eq!(fs::read_dir(&tmp).expect("dir").count(), 2);
        let _ = fs::remove_dir_all(&tmp);
    }
}
