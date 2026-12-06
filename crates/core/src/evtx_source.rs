//! EVTX source: chunks and records of a `.evtx` file to normalised [`Event`]s.
//!
//! # Locator (answer to the M0 open question)
//!
//! `evtx 0.15.1` does give a usable chunk index per record, but not through the record:
//! `EvtxRecord` has no chunk number. The index is `EvtxChunkData::number`, set by the parser
//! for every chunk that `EvtxParser::chunks()` yields (the chunk's position in the file, 0
//! based). A chunk that fails to load names its number in `EvtxError::FailedToParseChunk`.
//! `chunks()` walks in *record order*, starting at the chunk with the oldest records, so
//! the iteration count is not the chunk index; the locator is always taken from `number`.
//! The parser exposes no per-record byte offset (`binxml_offset` is relative to the chunk and
//! points into the BinXML body), so `(chunk_index, event_record_id)` is the locator (ADR-028).
//!
//! # Limits
//!
//! A record whose header timestamp is not a valid instant for `evtx` is reported by the
//! parser as a record error and becomes a counted `RecordInvalid` issue, not an event.
//! Parsing is single-threaded; chunk parallelism is a later round.

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::Arc;

use evtx::err::EvtxError;
use evtx::{EvtxChunkData, EvtxParser, EvtxRecord, HeaderFlags, ParserSettings};
use serde_json::Value;

use crate::hash::{EvidenceGuard, Fingerprint, GuardError, HashError};
use crate::model::{
    Event, EventFlags, IssueCode, IssueSeverity, Locator, PARSER_VERSION, Provenance, RecordIssue,
    Severity, SourceReport, SourceStatus,
};
use crate::time::{FILETIME_UNIX_EPOCH_TICKS, NS_PER_TICK, filetime_to_instant};

/// Issues kept in the report; `issue_counts` stays exact beyond this.
pub const MAX_STORED_ISSUES: usize = 1000;
/// Longest message built from event data, in characters.
pub const MAX_MESSAGE_CHARS: usize = 256;
/// Deepest `#text` / array nesting read from event data.
pub const MAX_TEXT_DEPTH: usize = 8;

/// A load-stopping error; format damage is reported in [`SourceReport`] instead.
#[derive(Debug, thiserror::Error)]
pub enum SourceError {
    #[error(transparent)]
    Hash(#[from] HashError),
    #[error(transparent)]
    Guard(#[from] GuardError),
    /// The caller's `tick` asked to stop; nothing is verified or reported.
    #[error("ingest cancelled")]
    Cancelled,
}

/// Progress of one ingest, handed to the `tick` of [`ingest_path_with`] before each chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IngestTick {
    /// Header plus the chunks fetched so far, capped at the file size. Chunks are walked in
    /// record order, so this is a count of bytes, not a file offset.
    pub bytes_done: u64,
    /// Issues raised so far, including those beyond [`MAX_STORED_ISSUES`].
    pub issues: u64,
}

/// Identity of one ingest, copied into every event's provenance.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IngestParams {
    pub source_ix: u16,
    pub ingest_run: u32,
}

/// Parses `path` read-only, sending each event to `sink`.
///
/// Format damage is reported in the returned [`SourceReport`]; `Err` is only for I/O failure
/// or evidence that changed while it was being parsed.
///
/// On `Err` the sink may already have received events from a file that changed under the
/// parser; the caller must discard everything it collected from this call.
pub fn ingest_path(
    path: &Path,
    params: IngestParams,
    sink: impl FnMut(Event),
) -> Result<SourceReport, SourceError> {
    ingest_path_with(path, params, sink, |_| true)
}

/// Like [`ingest_path`], and calls `tick` before each chunk (and once when the file opens).
/// `tick` returning `false` stops the ingest with [`SourceError::Cancelled`]; as with any
/// `Err`, the caller must discard what the sink received.
pub fn ingest_path_with(
    path: &Path,
    params: IngestParams,
    sink: impl FnMut(Event),
    tick: impl FnMut(IngestTick) -> bool,
) -> Result<SourceReport, SourceError> {
    ingest_path_fingerprinted(path, params, sink, tick).map(|(report, _)| report)
}

/// Like [`ingest_path_with`], and also returns the fingerprint (size, mtime, full SHA-256)
/// recorded before parsing and confirmed unchanged after it.
pub fn ingest_path_fingerprinted(
    path: &Path,
    params: IngestParams,
    sink: impl FnMut(Event),
    tick: impl FnMut(IngestTick) -> bool,
) -> Result<(SourceReport, Fingerprint), SourceError> {
    ingest_guarded(EvidenceGuard::begin(path)?, path, params, sink, tick)
}

/// Like [`ingest_path_fingerprinted`] for a guard begun by the caller, so the caller can use
/// the fingerprint (the worker sends it to the host) before the first chunk is parsed.
pub fn ingest_guarded(
    guard: EvidenceGuard,
    path: &Path,
    params: IngestParams,
    mut sink: impl FnMut(Event),
    mut tick: impl FnMut(IngestTick) -> bool,
) -> Result<(SourceReport, Fingerprint), SourceError> {
    let mut run = Run::new(guard.source_id(), guard.before().size, params);
    match EvtxParser::from_path(path).map(|p| p.with_configuration(parser_settings())) {
        Ok(parser) => run.walk_chunks(parser, &mut sink, &mut tick),
        Err(err) => run.issue(
            IssueSeverity::Fatal,
            IssueCode::FileInvalid,
            None,
            None,
            format!("cannot open as EVTX: {err}"),
        ),
    }
    if run.cancelled {
        return Err(SourceError::Cancelled);
    }
    let fingerprint = guard.verify()?;
    Ok((run.finish(), fingerprint))
}

/// Convenience wrapper that collects every event.
pub fn ingest_to_vec(
    path: &Path,
    params: IngestParams,
) -> Result<(Vec<Event>, SourceReport), SourceError> {
    let mut events = Vec::new();
    let report = ingest_path(path, params, |e| events.push(e))?;
    Ok((events, report))
}

/// Checksums are not enforced by the parser: a bad one would drop the whole chunk when
/// loading it. `parse_chunk` checks them itself and warns instead. This must reach the parser
/// through `with_configuration`; `chunk.parse` ignores the setting.
pub(crate) fn parser_settings() -> ParserSettings {
    ParserSettings::new().validate_checksums(false)
}

pub(crate) const FILE_HEADER_BYTES: u64 = 4096;
pub(crate) const CHUNK_BYTES: u64 = 65_536;

/// Mutable state of one ingest: counters, issues, and the guards that stop the walk.
struct Run {
    source_id: crate::hash::SourceId,
    params: IngestParams,
    settings: Arc<ParserSettings>,
    source_bytes: u64,
    records_ok: u64,
    records_skipped: u64,
    chunks_ok: u64,
    chunks_skipped: u64,
    issues: Vec<RecordIssue>,
    issue_counts: BTreeMap<IssueCode, u64>,
    fatal: bool,
    /// The header was accepted, so the slot arithmetic below means something.
    opened: bool,
    truncated: bool,
    partial_tail: bool,
    cancelled: bool,
}

impl Run {
    /// Starts a run with zeroed counters and the parser settings shared by every chunk.
    fn new(source_id: crate::hash::SourceId, source_bytes: u64, params: IngestParams) -> Self {
        Self {
            source_id,
            params,
            settings: Arc::new(parser_settings()),
            source_bytes,
            records_ok: 0,
            records_skipped: 0,
            chunks_ok: 0,
            chunks_skipped: 0,
            issues: Vec::new(),
            issue_counts: BTreeMap::new(),
            fatal: false,
            opened: false,
            truncated: false,
            partial_tail: false,
            cancelled: false,
        }
    }

    /// Records an issue: exact counts always, the message only up to the stored cap.
    fn issue(
        &mut self,
        severity: IssueSeverity,
        code: IssueCode,
        chunk_index: Option<u32>,
        event_record_id: Option<u64>,
        message: String,
    ) {
        self.fatal |= severity == IssueSeverity::Fatal;
        *self.issue_counts.entry(code).or_insert(0) += 1;
        if self.issues.len() < MAX_STORED_ISSUES {
            self.issues.push(RecordIssue {
                severity,
                code,
                chunk_index,
                event_record_id,
                message,
            });
        }
    }

    /// Progress snapshot taken before each chunk.
    fn tick(&self) -> IngestTick {
        let chunks = self.chunks_ok + self.chunks_skipped;
        let done = FILE_HEADER_BYTES.saturating_add(chunks.saturating_mul(CHUNK_BYTES));
        IngestTick {
            bytes_done: done.min(self.source_bytes),
            issues: self.issue_counts.values().sum(),
        }
    }

    /// Walks the parser's chunks, guarding each fetch and parse against panics.
    fn walk_chunks(
        &mut self,
        mut parser: EvtxParser<std::fs::File>,
        sink: &mut impl FnMut(Event),
        tick: &mut impl FnMut(IngestTick) -> bool,
    ) {
        self.opened = true;
        self.check_file_header(&parser);
        self.check_truncation(&parser);
        let mut chunks = parser.chunks();
        loop {
            if !tick(self.tick()) {
                self.cancelled = true;
                return;
            }
            // Fetching a chunk reads and validates it, so it is inside the panic guard too.
            let next = catch_unwind(AssertUnwindSafe(|| chunks.next()));
            let item = match next {
                Ok(Some(item)) => item,
                Ok(None) => return,
                Err(payload) => {
                    // The cursor may not have advanced; stop rather than loop forever.
                    self.issue(
                        IssueSeverity::Fatal,
                        IssueCode::ChunkPanic,
                        None,
                        None,
                        format!(
                            "parser panicked while reading a chunk ({}); remaining chunks not read",
                            panic_text(payload.as_ref())
                        ),
                    );
                    return;
                }
            };
            match item {
                Ok(chunk) => self.process_chunk(chunk, sink),
                Err(err) => self.chunk_load_failed(&err),
            }
        }
    }

    /// Flags a partial last chunk and a header that promises more chunks than the file holds.
    /// The parser stops silently at a partial last chunk and at a file shorter than its
    /// header declares; both are data loss and must show.
    fn check_truncation(&mut self, parser: &EvtxParser<std::fs::File>) {
        let body = self.source_bytes.saturating_sub(FILE_HEADER_BYTES);
        let whole = body / CHUNK_BYTES;
        if !body.is_multiple_of(CHUNK_BYTES) {
            self.truncated = true;
            self.partial_tail = true;
            self.chunks_skipped += 1;
            self.issue(
                IssueSeverity::SkipChunk,
                IssueCode::TruncatedChunk,
                u32::try_from(whole).ok(),
                None,
                format!(
                    "file ends inside chunk {whole}: {} bytes present",
                    body % CHUNK_BYTES
                ),
            );
        }
        let declared = u64::from(parser.header().chunk_count);
        if declared > whole + u64::from(!body.is_multiple_of(CHUNK_BYTES)) {
            self.truncated = true;
            self.issue(
                IssueSeverity::Warn,
                IssueCode::TruncatedFile,
                None,
                None,
                format!("header declares {declared} chunks, file holds {whole} whole ones"),
            );
        }
    }

    /// Reports the dirty bit and a bad file-header checksum; parsing continues.
    fn check_file_header(&mut self, parser: &EvtxParser<std::fs::File>) {
        let header = parser.header();
        if header.flags.contains(HeaderFlags::DIRTY) {
            self.issue(
                IssueSeverity::Warn,
                IssueCode::FileDirty,
                None,
                None,
                "file header is flagged dirty: the log was not closed cleanly".into(),
            );
        }
        if !header.validate_checksum() {
            self.issue(
                IssueSeverity::Warn,
                IssueCode::FileHeaderChecksum,
                None,
                None,
                "file header checksum mismatch; parsed anyway".into(),
            );
        }
    }

    /// Turns a chunk load error into a counted skip.
    fn chunk_load_failed(&mut self, err: &EvtxError) {
        let index = match err {
            EvtxError::FailedToParseChunk { chunk_id, .. } => u32::try_from(*chunk_id).ok(),
            _ => None,
        };
        self.chunks_skipped += 1;
        self.issue(
            IssueSeverity::SkipChunk,
            IssueCode::ChunkInvalid,
            index,
            None,
            format!("chunk skipped: {err}; {}", error_chain(err)),
        );
    }

    /// Validates the chunk number and runs `parse_chunk` inside a panic guard.
    fn process_chunk(&mut self, mut chunk: EvtxChunkData, sink: &mut impl FnMut(Event)) {
        let Some(index) = chunk.number.and_then(|n| u32::try_from(n).ok()) else {
            self.chunks_skipped += 1;
            self.issue(
                IssueSeverity::SkipChunk,
                IssueCode::ChunkInvalid,
                None,
                None,
                "chunk has no usable number".into(),
            );
            return;
        };
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            self.parse_chunk(index, &mut chunk, sink)
        }));
        match outcome {
            Ok(()) => {}
            Err(payload) => {
                self.chunks_skipped += 1;
                self.issue(
                    IssueSeverity::SkipChunk,
                    IssueCode::ChunkPanic,
                    Some(index),
                    None,
                    format!(
                        "parser panicked ({}); rest of the chunk skipped",
                        panic_text(payload.as_ref())
                    ),
                );
            }
        }
    }

    /// Checks the chunk checksum, parses it, and feeds each record to `process_record`.
    fn parse_chunk(&mut self, index: u32, chunk: &mut EvtxChunkData, sink: &mut impl FnMut(Event)) {
        if !chunk.validate_checksum() {
            self.issue(
                IssueSeverity::Warn,
                IssueCode::ChunkChecksum,
                Some(index),
                None,
                "chunk checksum mismatch; parsed anyway".into(),
            );
        }
        let mut parsed = match chunk.parse(self.settings.clone()) {
            Ok(parsed) => parsed,
            Err(err) => {
                self.chunks_skipped += 1;
                self.issue(
                    IssueSeverity::SkipChunk,
                    IssueCode::ChunkInvalid,
                    Some(index),
                    None,
                    format!("chunk skipped: {err}"),
                );
                return;
            }
        };
        self.chunks_ok += 1;
        for record in parsed.iter() {
            match record {
                Ok(record) => self.process_record(index, record, sink),
                Err(err) => {
                    self.records_skipped += 1;
                    self.issue(
                        IssueSeverity::SkipRecord,
                        IssueCode::RecordInvalid,
                        Some(index),
                        record_id_of(&err),
                        format!("record skipped: {err}; {}", error_chain(&err)),
                    );
                }
            }
        }
    }

    /// Renders one record to JSON, attaches provenance, and normalises it to an [`Event`].
    fn process_record(
        &mut self,
        chunk_index: u32,
        record: EvtxRecord<'_>,
        sink: &mut impl FnMut(Event),
    ) {
        let event_record_id = record.event_record_id;
        #[cfg(test)]
        if PANIC_ON_RECORD.with(|p| p.get()) == Some(event_record_id) {
            panic!("injected panic at record {event_record_id}");
        }
        let recovered = record.recovered;
        let ns = record.timestamp.as_nanosecond();
        let json = match record.into_json_value() {
            Ok(rendered) => rendered.data,
            Err(err) => {
                self.records_skipped += 1;
                self.issue(
                    IssueSeverity::SkipRecord,
                    IssueCode::RecordInvalid,
                    Some(chunk_index),
                    Some(event_record_id),
                    format!("record skipped: {err}; {}", error_chain(&err)),
                );
                return;
            }
        };
        let mut flags = EventFlags::default();
        if recovered {
            flags.insert(EventFlags::RECOVERED);
        }
        let provenance = Provenance {
            source_id: self.source_id,
            source_ix: self.params.source_ix,
            locator: Locator {
                chunk_index,
                event_record_id,
            },
            ingest_run: self.params.ingest_run,
            parser_version: PARSER_VERSION,
            flags,
        };
        match normalise(&json, ns, provenance) {
            Some(event) => {
                self.records_ok += 1;
                sink(event);
            }
            None => {
                self.records_skipped += 1;
                self.issue(
                    IssueSeverity::SkipRecord,
                    IssueCode::RecordUnexpectedShape,
                    Some(chunk_index),
                    Some(event_record_id),
                    "record has no Event.System object".into(),
                );
            }
        }
    }

    /// Computes empty-slot accounting and the overall source status.
    fn finish(self) -> SourceReport {
        let slots = self.source_bytes.saturating_sub(FILE_HEADER_BYTES) / CHUNK_BYTES;
        // A partial last chunk is counted as skipped but is not one of the whole slots.
        let seen = self.chunks_ok + self.chunks_skipped;
        let seen = seen.saturating_sub(u64::from(self.partial_tail));
        let chunks_empty = if self.opened {
            slots.saturating_sub(seen)
        } else {
            0
        };
        let damaged = self.chunks_skipped > 0 || self.records_skipped > 0 || self.truncated;
        let status = if self.fatal && self.records_ok == 0 {
            SourceStatus::Failed
        } else if damaged || self.fatal {
            SourceStatus::Partial
        } else {
            SourceStatus::Complete
        };
        SourceReport {
            source_id: self.source_id,
            source_bytes: self.source_bytes,
            records_ok: self.records_ok,
            records_skipped: self.records_skipped,
            chunks_ok: self.chunks_ok,
            chunks_skipped: self.chunks_skipped,
            chunks_empty,
            issues: self.issues,
            issue_counts: self.issue_counts,
            status,
        }
    }
}

/// Text of a caught panic: the payload of `panic!` is a `&str` or a `String`.
fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "non-text panic payload".into())
}

#[cfg(test)]
thread_local! {
    /// Test hook: a record with this id panics when processed.
    static PANIC_ON_RECORD: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

/// Record id named by a parser error, when it has one.
fn record_id_of(err: &EvtxError) -> Option<u64> {
    match err {
        EvtxError::FailedToParseRecord { record_id, .. } => Some(*record_id),
        _ => None,
    }
}

/// Joins the error source chain for the issue message.
fn error_chain(err: &dyn std::error::Error) -> String {
    let mut parts = Vec::new();
    let mut cur = err.source();
    while let Some(e) = cur {
        parts.push(e.to_string());
        cur = e.source();
    }
    parts.join(": ")
}

/// Builds an [`Event`] from a record's JSON rendering. `None` when `Event.System` is missing.
fn normalise(json: &Value, timestamp_ns: i128, provenance: Provenance) -> Option<Event> {
    let event = json.get("Event")?;
    let system = event.get("System")?.as_object()?;
    let level = system
        .get("Level")
        .and_then(scalar_u64)
        .and_then(|l| u8::try_from(l).ok());
    let data = event.get("EventData").or_else(|| user_data(event));
    let event_code = system
        .get("EventID")
        .and_then(scalar_u64)
        .and_then(|c| u32::try_from(c).ok());
    let (user, domain) = data.map(|d| user_fields(event_code, d)).unwrap_or_default();
    let ts_raw = timestamp_to_filetime(timestamp_ns);
    Some(Event {
        ts: filetime_to_instant(ts_raw),
        ts_raw,
        tz_offset_min: Some(0),
        event_code,
        provider: system
            .get("Provider")
            .and_then(|p| p.get("#attributes"))
            .and_then(|a| a.get("Name"))
            .and_then(scalar_text),
        channel: system.get("Channel").and_then(scalar_text),
        host: system.get("Computer").and_then(scalar_text),
        user,
        domain,
        level,
        severity: Severity::from_evtx_level(level),
        message: data.map(build_message).unwrap_or_default(),
        provenance,
    })
}

/// FILETIME ticks of an instant; 0 (the "no time" sentinel) if it does not fit a `u64`.
fn timestamp_to_filetime(ns: i128) -> u64 {
    let ticks = ns.div_euclid(i128::from(NS_PER_TICK)) + i128::from(FILETIME_UNIX_EPOCH_TICKS);
    u64::try_from(ticks).unwrap_or(0)
}

/// `UserData` holds one wrapper element whose children are the data fields.
fn user_data(event: &Value) -> Option<&Value> {
    event.get("UserData")?.as_object()?.values().next()
}

/// Reads an integer from a JSON number, a numeric string, or a `#text` object.
fn scalar_u64(v: &Value) -> Option<u64> {
    match v {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s.trim().parse().ok(),
        // `<EventID Qualifiers="..">7036</EventID>` renders as an object.
        Value::Object(o) => o.get("#text").and_then(scalar_u64),
        _ => None,
    }
}

/// Reads display text from a scalar or nested `#text`, collapsing whitespace.
fn scalar_text(v: &Value) -> Option<String> {
    scalar_text_at(v, 0)
}

/// Deeper nesting than any real event is hostile; it yields no text instead of recursing.
fn scalar_text_at(v: &Value, depth: usize) -> Option<String> {
    if depth > MAX_TEXT_DEPTH {
        return None;
    }
    let text = match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Object(o) => return o.get("#text").and_then(|t| scalar_text_at(t, depth + 1)),
        Value::Array(items) => {
            let parts: Vec<String> = items
                .iter()
                .filter_map(|i| scalar_text_at(i, depth + 1))
                .collect();
            parts.join(",")
        }
        Value::Null => return None,
    };
    // Event data may hold newlines and tabs; the message is one line.
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!text.is_empty()).then_some(text)
}

/// A value that carries information: not empty and not the Windows "-" placeholder.
fn informative(v: &Value) -> Option<String> {
    scalar_text(v).filter(|t| t != "-")
}

/// Which account of an event is `user` (ADR-032).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Actor {
    /// The account that performed the action (`Subject*` fields).
    Subject,
    /// The account that logs on or off (`Target*` fields).
    Target,
}

/// Per-event-id choice of account. Ids in the first group name the Target in the Windows
/// definition as the account that logs on; the second group names the Subject as the actor,
/// including group changes whose `TargetUserName` is the group. Written as literals so a
/// reviewer can check each id against the Windows security event definitions.
const ACTOR_BY_EVENT_ID: &[(u32, Actor)] = &[
    (4624, Actor::Target),
    (4625, Actor::Target),
    (4634, Actor::Target),
    (4647, Actor::Target),
    (4648, Actor::Target),
    (1102, Actor::Subject),
    (4656, Actor::Subject),
    (4657, Actor::Subject),
    (4663, Actor::Subject),
    (4672, Actor::Subject),
    (4688, Actor::Subject),
    (4689, Actor::Subject),
    (4697, Actor::Subject),
    (4698, Actor::Subject),
    (4699, Actor::Subject),
    (4702, Actor::Subject),
    (4719, Actor::Subject),
    (4720, Actor::Subject),
    (4722, Actor::Subject),
    (4723, Actor::Subject),
    (4724, Actor::Subject),
    (4725, Actor::Subject),
    (4726, Actor::Subject),
    (4728, Actor::Subject),
    (4729, Actor::Subject),
    (4732, Actor::Subject),
    (4733, Actor::Subject),
    (4738, Actor::Subject),
    (4740, Actor::Subject),
    (4727, Actor::Subject),
    (4730, Actor::Subject),
    (4731, Actor::Subject),
    (4734, Actor::Subject),
    (4735, Actor::Subject),
    (4737, Actor::Subject),
    (4741, Actor::Subject),
    (4742, Actor::Subject),
    (4743, Actor::Subject),
    (4754, Actor::Subject),
    (4755, Actor::Subject),
    (4756, Actor::Subject),
    (4757, Actor::Subject),
    (4758, Actor::Subject),
    (4759, Actor::Subject),
    (4767, Actor::Subject),
    // Distribution (security-disabled) group events; `Subject*` is the requester, `Target*`
    // the group: Microsoft Learn, "Audit Distribution Group Management" (4744 to 4753,
    // 4759 to 4763) and event 4764 under "Audit Security Group Management".
    (4744, Actor::Subject),
    (4745, Actor::Subject),
    (4746, Actor::Subject),
    (4747, Actor::Subject),
    (4748, Actor::Subject),
    (4749, Actor::Subject),
    (4750, Actor::Subject),
    (4751, Actor::Subject),
    (4752, Actor::Subject),
    (4753, Actor::Subject),
    (4760, Actor::Subject),
    (4761, Actor::Subject),
    (4762, Actor::Subject),
    (4763, Actor::Subject),
    (4764, Actor::Subject),
];

/// Account of the event as `(user, domain)`. Ids in [`ACTOR_BY_EVENT_ID`] use their listed
/// account; other ids use the older heuristic (Target before Subject, then Sysmon's
/// `DOMAIN\user`).
fn user_fields(code: Option<u32>, data: &Value) -> (Option<String>, Option<String>) {
    let field = |key: &str| data.get(key).and_then(informative);
    let pair = |user_key: &str, domain_key: &str| {
        field(user_key).map(|user| (Some(user), field(domain_key)))
    };
    let subject = || pair("SubjectUserName", "SubjectDomainName");
    let target = || pair("TargetUserName", "TargetDomainName");
    let actor = code.and_then(|c| {
        ACTOR_BY_EVENT_ID
            .iter()
            .find_map(|&(id, actor)| (id == c).then_some(actor))
    });
    match actor {
        // The target is the group for group changes, so a Subject id never falls back to it.
        Some(Actor::Subject) => return subject().unwrap_or_default(),
        // 4647 has no Target fields; the Subject is then the account that logged off.
        Some(Actor::Target) => return target().or_else(subject).unwrap_or_default(),
        None => {}
    }
    if let Some(found) = target().or_else(subject) {
        return found;
    }
    match field("User") {
        Some(full) => match full.split_once('\\') {
            Some((domain, user)) => (Some(user.to_owned()), Some(domain.to_owned())),
            None => (Some(full), None),
        },
        None => (None, None),
    }
}

/// Appends a space-separated `key=value` pair, or just the value when `key` is `None`.
fn push_pair(out: &mut String, key: Option<&str>, value: &str) {
    if !out.is_empty() {
        out.push(' ');
    }
    if let Some(key) = key {
        out.push_str(key);
        out.push('=');
    }
    out.push_str(value);
}

/// `key=value` pairs of the event data, informative values only, cut at
/// [`MAX_MESSAGE_CHARS`]; stops reading once the limit is passed.
fn build_message(data: &Value) -> String {
    let mut out = String::new();
    match data {
        Value::Object(map) => {
            for (key, value) in map.iter().filter(|(k, _)| !k.starts_with('#')) {
                if out.chars().count() > MAX_MESSAGE_CHARS {
                    break;
                }
                if let Some(text) = informative(value) {
                    push_pair(&mut out, Some(key), &text);
                }
            }
        }
        other => {
            if let Some(text) = informative(other) {
                push_pair(&mut out, None, &text);
            }
        }
    }
    truncate_chars(out, MAX_MESSAGE_CHARS)
}

/// Cuts at a char boundary and appends an ellipsis when `max` is exceeded.
fn truncate_chars(s: String, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((cut, _)) => format!("{}…", s.get(..cut).unwrap_or_default()),
        None => s,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn prov() -> Provenance {
        Provenance {
            source_id: [0; 16],
            source_ix: 0,
            locator: Locator {
                chunk_index: 0,
                event_record_id: 1,
            },
            ingest_run: 0,
            parser_version: PARSER_VERSION,
            flags: EventFlags::default(),
        }
    }

    fn unix_epoch_ns() -> i128 {
        0
    }

    #[test]
    fn normalises_a_logon_event() {
        let j = json!({"Event": {
            "System": {
                "Provider": {"#attributes": {"Name": "Microsoft-Windows-Security-Auditing"}},
                "EventID": 4624, "Level": 0, "Channel": "Security", "Computer": "HOST1"},
            "EventData": {
                "SubjectUserName": "HOST1$", "TargetUserName": "alice",
                "TargetDomainName": "CORP", "LogonType": 3, "IpAddress": "-"}}});
        let e = normalise(&j, unix_epoch_ns(), prov()).expect("event");
        assert_eq!(e.event_code, Some(4624));
        assert_eq!(
            e.provider.as_deref(),
            Some("Microsoft-Windows-Security-Auditing")
        );
        assert_eq!(e.channel.as_deref(), Some("Security"));
        assert_eq!(e.host.as_deref(), Some("HOST1"));
        assert_eq!(e.user.as_deref(), Some("alice"));
        assert_eq!(e.domain.as_deref(), Some("CORP"));
        assert_eq!(e.ts.ts_utc_ns, 0);
        assert_eq!(e.ts_raw, FILETIME_UNIX_EPOCH_TICKS);
        assert_eq!(e.tz_offset_min, Some(0));
        assert_eq!(
            e.message,
            "SubjectUserName=HOST1$ TargetUserName=alice TargetDomainName=CORP LogonType=3"
        );
    }

    #[test]
    fn event_id_with_qualifiers_and_sysmon_user() {
        let j = json!({"Event": {
            "System": {"EventID": {"#attributes": {"Qualifiers": 16384}, "#text": 7036},
                       "Level": 4},
            "EventData": {"User": "NT AUTHORITY\\SYSTEM"}}});
        let e = normalise(&j, unix_epoch_ns(), prov()).expect("event");
        assert_eq!(e.event_code, Some(7036));
        assert_eq!(e.user.as_deref(), Some("SYSTEM"));
        assert_eq!(e.domain.as_deref(), Some("NT AUTHORITY"));
        assert_eq!(e.severity, Severity::Info);
    }

    #[test]
    fn unnamed_data_and_user_data_become_message() {
        let a = json!({"Event": {"System": {"EventID": 1},
            "EventData": {"Data": ["one", "two"]}}});
        assert_eq!(
            normalise(&a, 0, prov()).expect("event").message,
            "Data=one,two"
        );
        let b = json!({"Event": {"System": {"EventID": 1},
            "UserData": {"Wrapper": {"A": "x", "B": null}}}});
        assert_eq!(normalise(&b, 0, prov()).expect("event").message, "A=x");
    }

    #[test]
    fn long_message_is_truncated_on_a_char_boundary() {
        let long = "é".repeat(MAX_MESSAGE_CHARS * 2);
        let j = json!({"Event": {"System": {"EventID": 1}, "EventData": {"K": long}}});
        let m = normalise(&j, 0, prov()).expect("event").message;
        assert_eq!(m.chars().count(), MAX_MESSAGE_CHARS + 1);
        assert!(m.ends_with('…'));
    }

    #[test]
    fn nesting_beyond_the_depth_cap_yields_no_text() {
        let nest = |depth: usize| {
            let mut v = json!("deep");
            for _ in 0..depth {
                v = json!({ "#text": v });
            }
            v
        };
        assert_eq!(scalar_text(&nest(MAX_TEXT_DEPTH)).as_deref(), Some("deep"));
        assert_eq!(scalar_text(&nest(MAX_TEXT_DEPTH + 1)), None);
    }

    #[test]
    fn missing_system_is_none() {
        assert!(normalise(&json!({"Event": {}}), 0, prov()).is_none());
        assert!(normalise(&json!([]), 0, prov()).is_none());
    }

    #[test]
    fn timestamp_round_trips_through_ticks() {
        let ns = 1_467_998_000_000_000_600_i128;
        let ticks = timestamp_to_filetime(ns);
        assert_eq!(
            filetime_to_instant(ticks).ts_utc_ns,
            i64::try_from(ns).expect("fits")
        );
        assert_eq!(timestamp_to_filetime(i128::MIN), 0);
    }

    /// An event of `code` whose data names both a Subject (actor) and a Target.
    fn account_event(code: u32) -> Event {
        let j = json!({"Event": {
            "System": {"EventID": code},
            "EventData": {
                "SubjectUserName": "actor", "SubjectDomainName": "ACTORDOM",
                "TargetUserName": "target", "TargetDomainName": "TARGETDOM",
                "MemberName": "member"}}});
        normalise(&j, 0, prov()).expect("event")
    }

    macro_rules! actor_tests {
        ($who:literal, $dom:literal; $($name:ident: $code:literal),+) => {$(
            #[test]
            fn $name() {
                let e = account_event($code);
                assert_eq!(e.user.as_deref(), Some($who), "user of {}", $code);
                assert_eq!(e.domain.as_deref(), Some($dom), "domain of {}", $code);
            }
        )+};
    }

    // Windows event definitions: 4624/4625/4634/4648 name the logging-on account in
    // `Target*`; every id below names who acted in `Subject*`.
    actor_tests!("target", "TARGETDOM"; target_4624: 4624, target_4625: 4625,
        target_4634: 4634, target_4647: 4647, target_4648: 4648);
    actor_tests!("actor", "ACTORDOM"; subject_1102: 1102, subject_4656: 4656,
        subject_4657: 4657, subject_4663: 4663, subject_4672: 4672, subject_4688: 4688,
        subject_4689: 4689, subject_4697: 4697, subject_4698: 4698, subject_4699: 4699,
        subject_4702: 4702, subject_4719: 4719, subject_4720: 4720, subject_4722: 4722,
        subject_4723: 4723, subject_4724: 4724, subject_4725: 4725, subject_4726: 4726,
        subject_4728: 4728, subject_4729: 4729, subject_4732: 4732, subject_4733: 4733,
        subject_4738: 4738, subject_4740: 4740, subject_4756: 4756, subject_4757: 4757,
        subject_4767: 4767, subject_4727: 4727, subject_4730: 4730, subject_4731: 4731,
        subject_4734: 4734, subject_4735: 4735, subject_4737: 4737, subject_4741: 4741,
        subject_4742: 4742, subject_4743: 4743, subject_4754: 4754, subject_4755: 4755,
        subject_4758: 4758, subject_4759: 4759);
    actor_tests!("actor", "ACTORDOM"; subject_4744: 4744, subject_4745: 4745, subject_4746: 4746, subject_4747: 4747, subject_4748: 4748, subject_4749: 4749, subject_4750: 4750, subject_4751: 4751, subject_4752: 4752, subject_4753: 4753, subject_4760: 4760, subject_4761: 4761, subject_4762: 4762, subject_4763: 4763, subject_4764: 4764);

    #[test]
    fn logoff_4647_has_only_subject_fields_and_uses_them() {
        let j = json!({"Event": {"System": {"EventID": 4647},
            "EventData": {"SubjectUserName": "alice", "SubjectDomainName": "CORP"}}});
        let e = normalise(&j, 0, prov()).expect("event");
        assert_eq!(e.user.as_deref(), Some("alice"));
        assert_eq!(e.domain.as_deref(), Some("CORP"));
    }

    #[test]
    fn group_change_puts_the_actor_in_user_and_the_member_in_the_message() {
        let j = json!({"Event": {"System": {"EventID": 4732},
            "EventData": {"MemberSid": "S-1-5-21-1", "TargetUserName": "Administrators",
                "SubjectUserName": "admin", "SubjectDomainName": "CORP"}}});
        let e = normalise(&j, 0, prov()).expect("event");
        assert_eq!(e.user.as_deref(), Some("admin"));
        assert!(e.message.contains("MemberSid=S-1-5-21-1"), "{}", e.message);
    }

    #[test]
    fn subject_id_without_subject_fields_never_takes_the_group_as_user() {
        let j = json!({"Event": {"System": {"EventID": 4728},
            "EventData": {"TargetUserName": "Administrators"}}});
        assert_eq!(normalise(&j, 0, prov()).expect("event").user, None);
    }

    #[test]
    fn id_outside_the_table_keeps_the_target_then_subject_heuristic() {
        let e = account_event(4768);
        assert_eq!(e.user.as_deref(), Some("target"));
        let j = json!({"Event": {"System": {"EventID": 4768},
            "EventData": {"SubjectUserName": "actor"}}});
        assert_eq!(
            normalise(&j, 0, prov()).expect("event").user.as_deref(),
            Some("actor")
        );
    }

    fn fixture(name: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/evtx")
            .join(name)
    }

    #[test]
    fn panic_in_a_record_is_a_counted_chunk_issue_that_names_the_payload() {
        PANIC_ON_RECORD.with(|p| p.set(Some(3)));
        let (events, report) =
            ingest_to_vec(&fixture("new-user-security.evtx"), IngestParams::default())
                .expect("ingest");
        PANIC_ON_RECORD.with(|p| p.set(None));
        // The fixture holds records 1..=4 in chunk 0: 1 and 2 are read before the panic.
        let ids: Vec<u64> = events
            .iter()
            .map(|e| e.provenance.locator.event_record_id)
            .collect();
        assert_eq!(ids, vec![1, 2]);
        assert_eq!(report.issue_counts.get(&IssueCode::ChunkPanic), Some(&1));
        let issue = report
            .issues
            .iter()
            .find(|i| i.code == IssueCode::ChunkPanic)
            .expect("issue");
        assert_eq!(issue.chunk_index, Some(0));
        assert!(
            issue.message.contains("injected panic at record 3"),
            "{}",
            issue.message
        );
        assert_eq!(report.status, SourceStatus::Partial);
    }

    #[test]
    fn panic_text_reads_str_string_and_other_payloads() {
        let text = |p: Box<dyn std::any::Any + Send>| panic_text(p.as_ref());
        assert_eq!(text(Box::new("static text")), "static text");
        assert_eq!(text(Box::new(String::from("owned text"))), "owned text");
        assert_eq!(text(Box::new(7_u32)), "non-text panic payload");
    }
}
