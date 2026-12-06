//! Framed binary IPC between the host (UI process) and the parser worker (ADR-009).
//!
//! One stream per direction (the worker's stdin and stdout). Each stream starts with an
//! 8-byte header (`NENR`, version `u16`, two reserved bytes), followed by frames:
//! `u32` little-endian length `N` (kind byte plus payload, `1..=MAX_FRAME`), then `N` bytes.
//! Integers are little-endian; strings and byte runs are a `u32` length and the bytes;
//! options are a `0`/`1` byte. Both ends use this module, and every read is bounds-checked:
//! a lying length, a short frame or an unknown tag is a typed [`IpcError`], never a panic
//! or an allocation sized by the peer beyond [`MAX_FRAME`].

use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::evtx_source::{IngestParams, IngestTick, SourceError};
use crate::hash::{Change, Fingerprint, GuardError, HashError};
use crate::model::{
    Event, EventFlags, IssueCode, IssueSeverity, Locator, Provenance, RecordIssue, Severity,
    SourceReport, SourceStatus,
};
use crate::raw_xml::RawXmlError;
use crate::time::{Instant, TsPrecision, TsStatus};

/// First four bytes of every stream.
pub const MAGIC: [u8; 4] = *b"NENR";
/// Framing and message version; both ends must agree.
pub const VERSION: u16 = 1;
/// Largest frame accepted, in bytes. A report with the maximum stored issues is well below it.
pub const MAX_FRAME: u32 = 16 << 20;

/// Why a stream could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum IpcError {
    #[error("pipe error: {0}")]
    Io(#[from] io::Error),
    /// The peer closed the stream between two frames.
    #[error("stream ended")]
    Eof,
    #[error("stream ended inside a frame")]
    Truncated,
    #[error("not a Nenrin stream")]
    BadMagic,
    #[error("protocol version {found}, expected {VERSION}")]
    Version { found: u16 },
    #[error("frame of {len} bytes exceeds the limit of {MAX_FRAME}")]
    FrameTooLarge { len: u32 },
    #[error("empty frame")]
    EmptyFrame,
    #[error("unknown message kind {0}")]
    UnknownKind(u8),
    #[error("malformed message: {0}")]
    Malformed(&'static str),
}

// ---------------------------------------------------------------------------------------------
// Stream header and frames

/// Writes the stream header.
pub fn write_header(w: &mut impl Write) -> Result<(), IpcError> {
    let [v0, v1] = VERSION.to_le_bytes();
    let [m0, m1, m2, m3] = MAGIC;
    w.write_all(&[m0, m1, m2, m3, v0, v1, 0, 0])?;
    Ok(())
}

/// Reads and checks the stream header.
pub fn read_header(r: &mut impl Read) -> Result<(), IpcError> {
    let mut header = [0_u8; 8];
    match read_full(r, &mut header)? {
        0 => return Err(IpcError::Eof),
        8 => {}
        _ => return Err(IpcError::Truncated),
    }
    let [m0, m1, m2, m3, v0, v1, _, _] = header;
    if [m0, m1, m2, m3] != MAGIC {
        return Err(IpcError::BadMagic);
    }
    let found = u16::from_le_bytes([v0, v1]);
    if found != VERSION {
        return Err(IpcError::Version { found });
    }
    Ok(())
}

/// Reads into `buf` until full or end of stream; returns the bytes read.
fn read_full(r: &mut impl Read, buf: &mut [u8]) -> io::Result<usize> {
    let mut done = 0;
    while let Some(rest) = buf.get_mut(done..).filter(|rest| !rest.is_empty()) {
        match r.read(rest) {
            Ok(0) => break,
            Ok(n) => done += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(done)
}

/// Reads one frame (kind byte and payload).
fn read_frame(r: &mut impl Read) -> Result<Vec<u8>, IpcError> {
    let mut len = [0_u8; 4];
    match read_full(r, &mut len)? {
        0 => return Err(IpcError::Eof),
        4 => {}
        _ => return Err(IpcError::Truncated),
    }
    let len = u32::from_le_bytes(len);
    if len == 0 {
        return Err(IpcError::EmptyFrame);
    }
    if len > MAX_FRAME {
        return Err(IpcError::FrameTooLarge { len });
    }
    // `take` grows the buffer as bytes arrive, so a lying length costs nothing up front.
    let mut body = Vec::new();
    r.take(u64::from(len)).read_to_end(&mut body)?;
    if body.len() != len as usize {
        return Err(IpcError::Truncated);
    }
    Ok(body)
}

fn write_frame(w: &mut impl Write, body: &[u8]) -> Result<(), IpcError> {
    let len = u32::try_from(body.len())
        .ok()
        .filter(|&len| len <= MAX_FRAME)
        .ok_or(IpcError::FrameTooLarge { len: u32::MAX })?;
    w.write_all(&len.to_le_bytes())?;
    w.write_all(body)?;
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Encoding helpers

#[derive(Default)]
struct Enc(Vec<u8>);

impl Enc {
    fn kind(kind: u8) -> Self {
        Self(vec![kind])
    }
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u64(&mut self, v: u64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn i64(&mut self, v: i64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn bytes(&mut self, v: &[u8]) {
        // A run longer than u32 cannot fit a frame anyway; `write_frame` rejects the frame.
        self.u32(u32::try_from(v.len()).unwrap_or(u32::MAX));
        self.0.extend_from_slice(v);
    }
    fn str(&mut self, v: &str) {
        self.bytes(v.as_bytes());
    }
    fn opt<T>(&mut self, v: Option<T>, put: impl FnOnce(&mut Self, T)) {
        match v {
            Some(v) => {
                self.u8(1);
                put(self, v);
            }
            None => self.u8(0),
        }
    }
    fn path(&mut self, p: &Path) {
        self.bytes(&path_to_bytes(p));
    }
    fn time(&mut self, t: SystemTime) {
        match t.duration_since(UNIX_EPOCH) {
            Ok(d) => {
                self.u8(1);
                self.u64(d.as_secs());
                self.u32(d.subsec_nanos());
            }
            Err(e) => {
                self.u8(2);
                self.u64(e.duration().as_secs());
                self.u32(e.duration().subsec_nanos());
            }
        }
    }
    fn fingerprint(&mut self, f: &Fingerprint) {
        self.u64(f.size);
        self.opt(f.mtime, Self::time);
        self.0.extend_from_slice(&f.sha256);
    }
}

#[cfg(unix)]
fn path_to_bytes(p: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    p.as_os_str().as_bytes().to_vec()
}

#[cfg(unix)]
fn path_from_bytes(b: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStrExt;
    PathBuf::from(std::ffi::OsStr::from_bytes(b))
}

#[cfg(windows)]
fn path_to_bytes(p: &Path) -> Vec<u8> {
    use std::os::windows::ffi::OsStrExt;
    p.as_os_str()
        .encode_wide()
        .flat_map(u16::to_le_bytes)
        .collect()
}

#[cfg(windows)]
fn path_from_bytes(b: &[u8]) -> PathBuf {
    use std::os::windows::ffi::OsStringExt;
    let wide: Vec<u16> = b
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    PathBuf::from(std::ffi::OsString::from_wide(&wide))
}

/// Cursor over one frame body; every read is checked.
struct Dec<'a>(&'a [u8]);

impl<'a> Dec<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], IpcError> {
        let (head, tail) = self
            .0
            .split_at_checked(n)
            .ok_or(IpcError::Malformed("message is shorter than its fields"))?;
        self.0 = tail;
        Ok(head)
    }
    fn array<const N: usize>(&mut self) -> Result<[u8; N], IpcError> {
        self.take(N)?
            .try_into()
            .map_err(|_| IpcError::Malformed("short field"))
    }
    fn u8(&mut self) -> Result<u8, IpcError> {
        Ok(u8::from_le_bytes(self.array()?))
    }
    fn u16(&mut self) -> Result<u16, IpcError> {
        Ok(u16::from_le_bytes(self.array()?))
    }
    fn u32(&mut self) -> Result<u32, IpcError> {
        Ok(u32::from_le_bytes(self.array()?))
    }
    fn u64(&mut self) -> Result<u64, IpcError> {
        Ok(u64::from_le_bytes(self.array()?))
    }
    fn i64(&mut self) -> Result<i64, IpcError> {
        Ok(i64::from_le_bytes(self.array()?))
    }
    fn bytes(&mut self) -> Result<&'a [u8], IpcError> {
        let len = self.u32()? as usize;
        self.take(len)
    }
    fn str(&mut self) -> Result<String, IpcError> {
        String::from_utf8(self.bytes()?.to_vec())
            .map_err(|_| IpcError::Malformed("text is not UTF-8"))
    }
    fn path(&mut self) -> Result<PathBuf, IpcError> {
        Ok(path_from_bytes(self.bytes()?))
    }
    fn flag(&mut self) -> Result<bool, IpcError> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(IpcError::Malformed("flag is not 0 or 1")),
        }
    }
    fn opt<T>(
        &mut self,
        get: impl FnOnce(&mut Self) -> Result<T, IpcError>,
    ) -> Result<Option<T>, IpcError> {
        if self.flag()? {
            get(self).map(Some)
        } else {
            Ok(None)
        }
    }
    /// A count of items that each take at least `min_item` bytes: it cannot exceed the bytes
    /// left divided by that, so a lying count cannot ask for more memory than the frame holds.
    fn count(&mut self, min_item: usize) -> Result<usize, IpcError> {
        let n = self.u32()? as usize;
        if n.saturating_mul(min_item) > self.0.len() {
            return Err(IpcError::Malformed("count is larger than the message"));
        }
        Ok(n)
    }
    fn time(&mut self) -> Result<SystemTime, IpcError> {
        let side = self.u8()?;
        let d = Duration::new(self.u64()?, self.u32()?.min(999_999_999));
        let t = match side {
            1 => UNIX_EPOCH.checked_add(d),
            2 => UNIX_EPOCH.checked_sub(d),
            _ => None,
        };
        t.ok_or(IpcError::Malformed("time is out of range"))
    }
    fn fingerprint(&mut self) -> Result<Fingerprint, IpcError> {
        Ok(Fingerprint {
            size: self.u64()?,
            mtime: self.opt(Self::time)?,
            sha256: self.array()?,
        })
    }
    fn finish(self) -> Result<(), IpcError> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(IpcError::Malformed("bytes left after the message"))
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Tags of the enums that cross the pipe

fn severity_from(v: u8) -> Result<Severity, IpcError> {
    Ok(match v {
        0 => Severity::Unknown,
        1 => Severity::Info,
        2 => Severity::Low,
        3 => Severity::Medium,
        4 => Severity::High,
        5 => Severity::Critical,
        _ => return Err(IpcError::Malformed("unknown severity")),
    })
}

fn precision_from(v: u8) -> Result<TsPrecision, IpcError> {
    Ok(match v {
        0 => TsPrecision::Ns100,
        1 => TsPrecision::Micros,
        2 => TsPrecision::Millis,
        3 => TsPrecision::Seconds,
        4 => TsPrecision::Minutes,
        5 => TsPrecision::Hours,
        6 => TsPrecision::Days,
        7 => TsPrecision::Unknown,
        _ => return Err(IpcError::Malformed("unknown time precision")),
    })
}

fn status_from(v: u8) -> Result<TsStatus, IpcError> {
    Ok(match v {
        0 => TsStatus::Ok,
        1 => TsStatus::OutOfRange,
        2 => TsStatus::AssumedTz,
        3 => TsStatus::AmbiguousTz,
        4 => TsStatus::Unknown,
        _ => return Err(IpcError::Malformed("unknown time status")),
    })
}

fn issue_severity_tag(s: IssueSeverity) -> u8 {
    match s {
        IssueSeverity::Warn => 0,
        IssueSeverity::SkipRecord => 1,
        IssueSeverity::SkipChunk => 2,
        IssueSeverity::Fatal => 3,
    }
}

fn issue_severity_from(v: u8) -> Result<IssueSeverity, IpcError> {
    Ok(match v {
        0 => IssueSeverity::Warn,
        1 => IssueSeverity::SkipRecord,
        2 => IssueSeverity::SkipChunk,
        3 => IssueSeverity::Fatal,
        _ => return Err(IpcError::Malformed("unknown issue severity")),
    })
}

const ISSUE_CODES: [IssueCode; 15] = [
    IssueCode::ChunkInvalid,
    IssueCode::ChunkPanic,
    IssueCode::ChunkChecksum,
    IssueCode::RecordInvalid,
    IssueCode::RecordUnexpectedShape,
    IssueCode::TruncatedChunk,
    IssueCode::TruncatedFile,
    IssueCode::FileInvalid,
    IssueCode::FileDirty,
    IssueCode::FileHeaderChecksum,
    IssueCode::WorkerCrashed,
    IssueCode::WorkerMemoryLimit,
    IssueCode::WorkerProtocol,
    IssueCode::WorkerNotFound,
    IssueCode::WorkerTimedOut,
];

fn issue_code_tag(c: IssueCode) -> u8 {
    ISSUE_CODES
        .iter()
        .position(|&x| x == c)
        .and_then(|p| u8::try_from(p).ok())
        .unwrap_or(u8::MAX)
}

fn issue_code_from(v: u8) -> Result<IssueCode, IpcError> {
    ISSUE_CODES
        .get(usize::from(v))
        .copied()
        .ok_or(IpcError::Malformed("unknown issue code"))
}

fn source_status_from(v: u8) -> Result<SourceStatus, IpcError> {
    Ok(match v {
        0 => SourceStatus::Complete,
        1 => SourceStatus::Partial,
        2 => SourceStatus::Failed,
        3 => SourceStatus::Cancelled,
        _ => return Err(IpcError::Malformed("unknown source status")),
    })
}

fn source_status_tag(s: SourceStatus) -> u8 {
    match s {
        SourceStatus::Complete => 0,
        SourceStatus::Partial => 1,
        SourceStatus::Failed => 2,
        SourceStatus::Cancelled => 3,
    }
}

// ---------------------------------------------------------------------------------------------
// Messages

/// How the worker checks a file before reading XML from it (F6, audit 7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceCheck {
    /// The recorded file: size and mtime must still match the fingerprint.
    SizeAndMtime,
    /// A file the user chose: size and SHA-256 must match, checked on the handle that is read.
    Sha256,
}

/// Host to worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    ParseSource {
        path: PathBuf,
        params: IngestParams,
    },
    RawXml {
        path: PathBuf,
        locator: Locator,
        recorded: Fingerprint,
        check: SourceCheck,
    },
    /// Stop the running parse; the worker answers with `SourceFailed(Cancelled)`.
    Cancel,
}

const REQ_PARSE: u8 = 1;
const REQ_RAW_XML: u8 = 2;
const REQ_CANCEL: u8 = 3;

impl Request {
    fn encode(&self) -> Vec<u8> {
        match self {
            Self::ParseSource { path, params } => {
                let mut e = Enc::kind(REQ_PARSE);
                e.path(path);
                e.u16(params.source_ix);
                e.u32(params.ingest_run);
                e.0
            }
            Self::RawXml {
                path,
                locator,
                recorded,
                check,
            } => {
                let mut e = Enc::kind(REQ_RAW_XML);
                e.path(path);
                e.u32(locator.chunk_index);
                e.u64(locator.event_record_id);
                e.fingerprint(recorded);
                e.u8(match check {
                    SourceCheck::SizeAndMtime => 0,
                    SourceCheck::Sha256 => 1,
                });
                e.0
            }
            Self::Cancel => vec![REQ_CANCEL],
        }
    }

    fn decode(frame: &[u8]) -> Result<Self, IpcError> {
        let (&kind, rest) = frame.split_first().ok_or(IpcError::EmptyFrame)?;
        let mut d = Dec(rest);
        let req = match kind {
            REQ_PARSE => Self::ParseSource {
                path: d.path()?,
                params: IngestParams {
                    source_ix: d.u16()?,
                    ingest_run: d.u32()?,
                },
            },
            REQ_RAW_XML => Self::RawXml {
                path: d.path()?,
                locator: Locator {
                    chunk_index: d.u32()?,
                    event_record_id: d.u64()?,
                },
                recorded: d.fingerprint()?,
                check: match d.u8()? {
                    0 => SourceCheck::SizeAndMtime,
                    1 => SourceCheck::Sha256,
                    _ => return Err(IpcError::Malformed("unknown source check")),
                },
            },
            REQ_CANCEL => Self::Cancel,
            other => return Err(IpcError::UnknownKind(other)),
        };
        d.finish()?;
        Ok(req)
    }
}

/// Worker to host.
#[derive(Debug)]
pub enum Response {
    /// First message: who is on the other end.
    Hello {
        parser_version: u32,
        worker_version: String,
    },
    /// The file was hashed; sent before the first chunk is parsed.
    Started(Fingerprint),
    Event(Box<Event>),
    Progress(IngestTick),
    Done {
        report: Box<SourceReport>,
        fingerprint: Fingerprint,
    },
    SourceFailed(SourceError),
    RawXmlOk(String),
    RawXmlFailed(RawXmlError),
}

const RES_HELLO: u8 = 1;
const RES_STARTED: u8 = 2;
const RES_EVENT: u8 = 3;
const RES_PROGRESS: u8 = 4;
const RES_DONE: u8 = 5;
const RES_SOURCE_FAILED: u8 = 6;
const RES_XML_OK: u8 = 7;
const RES_XML_FAILED: u8 = 8;

fn encode_event(e: &mut Enc, ev: &Event) {
    e.i64(ev.ts.ts_utc_ns);
    e.u8(ev.ts.precision as u8);
    e.u8(ev.ts.status as u8);
    e.u64(ev.ts_raw);
    e.opt(ev.tz_offset_min, |e, v| e.u16(v as u16));
    e.opt(ev.event_code, Enc::u32);
    for field in [&ev.provider, &ev.channel, &ev.host, &ev.user, &ev.domain] {
        e.opt(field.as_deref(), Enc::str);
    }
    e.opt(ev.level, Enc::u8);
    e.u8(ev.severity as u8);
    e.str(&ev.message);
    let p = &ev.provenance;
    e.0.extend_from_slice(&p.source_id);
    e.u16(p.source_ix);
    e.u32(p.locator.chunk_index);
    e.u64(p.locator.event_record_id);
    e.u32(p.ingest_run);
    e.u32(p.parser_version);
    e.u16(p.flags.0);
}

fn decode_event(d: &mut Dec<'_>) -> Result<Event, IpcError> {
    let ts = Instant {
        ts_utc_ns: d.i64()?,
        precision: precision_from(d.u8()?)?,
        status: status_from(d.u8()?)?,
    };
    let ts_raw = d.u64()?;
    let tz_offset_min = d.opt(|d| Ok(d.u16()? as i16))?;
    let event_code = d.opt(Dec::u32)?;
    let mut text = || d.opt(Dec::str);
    let (provider, channel, host, user, domain) = (text()?, text()?, text()?, text()?, text()?);
    let level = d.opt(Dec::u8)?;
    let severity = severity_from(d.u8()?)?;
    let message = d.str()?;
    let provenance = Provenance {
        source_id: d.array()?,
        source_ix: d.u16()?,
        locator: Locator {
            chunk_index: d.u32()?,
            event_record_id: d.u64()?,
        },
        ingest_run: d.u32()?,
        parser_version: d.u32()?,
        flags: EventFlags(d.u16()?),
    };
    Ok(Event {
        ts,
        ts_raw,
        tz_offset_min,
        event_code,
        provider,
        channel,
        host,
        user,
        domain,
        level,
        severity,
        message,
        provenance,
    })
}

fn encode_report(e: &mut Enc, r: &SourceReport) {
    e.0.extend_from_slice(&r.source_id);
    for n in [
        r.source_bytes,
        r.records_ok,
        r.records_skipped,
        r.chunks_ok,
        r.chunks_skipped,
        r.chunks_empty,
    ] {
        e.u64(n);
    }
    e.u8(source_status_tag(r.status));
    e.u32(u32::try_from(r.issues.len()).unwrap_or(u32::MAX));
    for i in &r.issues {
        e.u8(issue_severity_tag(i.severity));
        e.u8(issue_code_tag(i.code));
        e.opt(i.chunk_index, Enc::u32);
        e.opt(i.event_record_id, Enc::u64);
        e.str(&i.message);
    }
    e.u32(u32::try_from(r.issue_counts.len()).unwrap_or(u32::MAX));
    for (code, n) in &r.issue_counts {
        e.u8(issue_code_tag(*code));
        e.u64(*n);
    }
}

fn decode_report(d: &mut Dec<'_>) -> Result<SourceReport, IpcError> {
    let source_id = d.array()?;
    let source_bytes = d.u64()?;
    let records_ok = d.u64()?;
    let records_skipped = d.u64()?;
    let chunks_ok = d.u64()?;
    let chunks_skipped = d.u64()?;
    let chunks_empty = d.u64()?;
    let status = source_status_from(d.u8()?)?;
    // severity, code, two option flags and the message length.
    let n = d.count(1 + 1 + 1 + 1 + 4)?;
    let mut issues = Vec::new();
    for _ in 0..n {
        issues.push(RecordIssue {
            severity: issue_severity_from(d.u8()?)?,
            code: issue_code_from(d.u8()?)?,
            chunk_index: d.opt(Dec::u32)?,
            event_record_id: d.opt(Dec::u64)?,
            message: d.str()?,
        });
    }
    // code and u64.
    let n = d.count(1 + 8)?;
    let mut issue_counts = BTreeMap::new();
    for _ in 0..n {
        issue_counts.insert(issue_code_from(d.u8()?)?, d.u64()?);
    }
    Ok(SourceReport {
        source_id,
        source_bytes,
        records_ok,
        records_skipped,
        chunks_ok,
        chunks_skipped,
        chunks_empty,
        issues,
        issue_counts,
        status,
    })
}

const SRC_CANCELLED: u8 = 0;
const SRC_IO: u8 = 1;
const SRC_CHANGED: u8 = 2;

fn encode_source_error(e: &mut Enc, err: &SourceError) {
    let io = |e: &mut Enc, h: &HashError| {
        let HashError::Io { path, source } = h;
        e.u8(SRC_IO);
        e.path(path);
        e.str(&source.to_string());
    };
    match err {
        SourceError::Cancelled => e.u8(SRC_CANCELLED),
        SourceError::Hash(h) | SourceError::Guard(GuardError::Hash(h)) => io(e, h),
        SourceError::Guard(GuardError::Changed(changes)) => {
            e.u8(SRC_CHANGED);
            e.u8(u8::try_from(changes.len()).unwrap_or(u8::MAX));
            for c in changes {
                e.u8(match c {
                    Change::Size => 0,
                    Change::Mtime => 1,
                    Change::Sha256 => 2,
                });
            }
        }
    }
}

fn decode_source_error(d: &mut Dec<'_>) -> Result<SourceError, IpcError> {
    Ok(match d.u8()? {
        SRC_CANCELLED => SourceError::Cancelled,
        SRC_IO => SourceError::Hash(HashError::Io {
            path: d.path()?,
            source: io::Error::other(d.str()?),
        }),
        SRC_CHANGED => {
            let n = d.count(1)?;
            let mut changes = Vec::new();
            for _ in 0..n {
                changes.push(match d.u8()? {
                    0 => Change::Size,
                    1 => Change::Mtime,
                    2 => Change::Sha256,
                    _ => return Err(IpcError::Malformed("unknown change")),
                });
            }
            SourceError::Guard(GuardError::Changed(changes))
        }
        _ => return Err(IpcError::Malformed("unknown source error")),
    })
}

fn encode_raw_xml_error(e: &mut Enc, err: &RawXmlError) {
    match err {
        RawXmlError::FileMissing { path } => {
            e.u8(0);
            e.path(path);
        }
        RawXmlError::Io { path, source } => {
            e.u8(1);
            e.path(path);
            e.str(&source.to_string());
        }
        RawXmlError::SizeChanged { recorded, found } => {
            e.u8(2);
            e.u64(*recorded);
            e.u64(*found);
        }
        RawXmlError::MtimeChanged { recorded, found } => {
            e.u8(3);
            e.opt(*recorded, Enc::time);
            e.opt(*found, Enc::time);
        }
        RawXmlError::ChunkOutOfRange { chunk_index } => {
            e.u8(4);
            e.u32(*chunk_index);
        }
        RawXmlError::BadChunk {
            chunk_index,
            message,
        } => {
            e.u8(5);
            e.u32(*chunk_index);
            e.str(message);
        }
        RawXmlError::RecordNotFound {
            chunk_index,
            event_record_id,
        } => {
            e.u8(6);
            e.u32(*chunk_index);
            e.u64(*event_record_id);
        }
        RawXmlError::RecordUnreadable {
            chunk_index,
            event_record_id,
            message,
        } => {
            e.u8(7);
            e.u32(*chunk_index);
            e.u64(*event_record_id);
            e.str(message);
        }
        RawXmlError::SizeDiffers { recorded, found } => {
            e.u8(8);
            e.u64(*recorded);
            e.u64(*found);
        }
        RawXmlError::Sha256Differs => e.u8(9),
        RawXmlError::ChangedWhileReading => e.u8(10),
        RawXmlError::Worker { code, detail } => {
            e.u8(11);
            e.u8(issue_code_tag(*code));
            e.str(detail);
        }
    }
}

fn decode_raw_xml_error(d: &mut Dec<'_>) -> Result<RawXmlError, IpcError> {
    Ok(match d.u8()? {
        0 => RawXmlError::FileMissing { path: d.path()? },
        1 => RawXmlError::Io {
            path: d.path()?,
            source: io::Error::other(d.str()?),
        },
        2 => RawXmlError::SizeChanged {
            recorded: d.u64()?,
            found: d.u64()?,
        },
        3 => RawXmlError::MtimeChanged {
            recorded: d.opt(Dec::time)?,
            found: d.opt(Dec::time)?,
        },
        4 => RawXmlError::ChunkOutOfRange {
            chunk_index: d.u32()?,
        },
        5 => RawXmlError::BadChunk {
            chunk_index: d.u32()?,
            message: d.str()?,
        },
        6 => RawXmlError::RecordNotFound {
            chunk_index: d.u32()?,
            event_record_id: d.u64()?,
        },
        7 => RawXmlError::RecordUnreadable {
            chunk_index: d.u32()?,
            event_record_id: d.u64()?,
            message: d.str()?,
        },
        8 => RawXmlError::SizeDiffers {
            recorded: d.u64()?,
            found: d.u64()?,
        },
        9 => RawXmlError::Sha256Differs,
        10 => RawXmlError::ChangedWhileReading,
        11 => RawXmlError::Worker {
            code: issue_code_from(d.u8()?)?,
            detail: d.str()?,
        },
        _ => return Err(IpcError::Malformed("unknown raw XML error")),
    })
}

/// Encodes one event frame body without first building a [`Response`] (the per-record path).
fn event_body(ev: &Event) -> Vec<u8> {
    let mut e = Enc::kind(RES_EVENT);
    encode_event(&mut e, ev);
    e.0
}

impl Response {
    fn encode(&self) -> Vec<u8> {
        match self {
            Self::Hello {
                parser_version,
                worker_version,
            } => {
                let mut e = Enc::kind(RES_HELLO);
                e.u32(*parser_version);
                e.str(worker_version);
                e.0
            }
            Self::Started(f) => {
                let mut e = Enc::kind(RES_STARTED);
                e.fingerprint(f);
                e.0
            }
            Self::Event(ev) => event_body(ev),
            Self::Progress(t) => {
                let mut e = Enc::kind(RES_PROGRESS);
                e.u64(t.bytes_done);
                e.u64(t.issues);
                e.0
            }
            Self::Done {
                report,
                fingerprint,
            } => {
                let mut e = Enc::kind(RES_DONE);
                encode_report(&mut e, report);
                e.fingerprint(fingerprint);
                e.0
            }
            Self::SourceFailed(err) => {
                let mut e = Enc::kind(RES_SOURCE_FAILED);
                encode_source_error(&mut e, err);
                e.0
            }
            Self::RawXmlOk(xml) => {
                let mut e = Enc::kind(RES_XML_OK);
                e.str(xml);
                e.0
            }
            Self::RawXmlFailed(err) => {
                let mut e = Enc::kind(RES_XML_FAILED);
                encode_raw_xml_error(&mut e, err);
                e.0
            }
        }
    }

    fn decode(frame: &[u8]) -> Result<Self, IpcError> {
        let (&kind, rest) = frame.split_first().ok_or(IpcError::EmptyFrame)?;
        let mut d = Dec(rest);
        let res = match kind {
            RES_HELLO => Self::Hello {
                parser_version: d.u32()?,
                worker_version: d.str()?,
            },
            RES_STARTED => Self::Started(d.fingerprint()?),
            RES_EVENT => Self::Event(Box::new(decode_event(&mut d)?)),
            RES_PROGRESS => Self::Progress(IngestTick {
                bytes_done: d.u64()?,
                issues: d.u64()?,
            }),
            RES_DONE => Self::Done {
                report: Box::new(decode_report(&mut d)?),
                fingerprint: d.fingerprint()?,
            },
            RES_SOURCE_FAILED => Self::SourceFailed(decode_source_error(&mut d)?),
            RES_XML_OK => Self::RawXmlOk(d.str()?),
            RES_XML_FAILED => Self::RawXmlFailed(decode_raw_xml_error(&mut d)?),
            other => return Err(IpcError::UnknownKind(other)),
        };
        d.finish()?;
        Ok(res)
    }
}

/// Writes one request as a length-prefixed frame.
pub fn write_request(w: &mut impl Write, req: &Request) -> Result<(), IpcError> {
    write_frame(w, &req.encode())
}

/// Reads and decodes one request frame; `Eof` when the peer closed the stream between frames.
pub fn read_request(r: &mut impl Read) -> Result<Request, IpcError> {
    Request::decode(&read_frame(r)?)
}

/// Writes one response as a length-prefixed frame.
pub fn write_response(w: &mut impl Write, res: &Response) -> Result<(), IpcError> {
    write_frame(w, &res.encode())
}

/// Writes an event frame; the worker's hot path.
pub fn write_event(w: &mut impl Write, ev: &Event) -> Result<(), IpcError> {
    write_frame(w, &event_body(ev))
}

/// Reads and decodes one response frame; `Eof` when the peer closed the stream between frames.
pub fn read_response(r: &mut impl Read) -> Result<Response, IpcError> {
    Response::decode(&read_frame(r)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(body: &[u8]) -> Vec<u8> {
        let mut v = (body.len() as u32).to_le_bytes().to_vec();
        v.extend_from_slice(body);
        v
    }

    fn sample_event() -> Event {
        Event {
            ts: Instant {
                ts_utc_ns: -5,
                precision: TsPrecision::Micros,
                status: TsStatus::AssumedTz,
            },
            ts_raw: 99,
            tz_offset_min: Some(-90),
            event_code: Some(4624),
            provider: Some("Prov é".into()),
            channel: None,
            host: Some("H".into()),
            user: None,
            domain: Some("D".into()),
            level: Some(4),
            severity: Severity::Medium,
            message: "line1\nline2 \u{1F600}".into(),
            provenance: Provenance {
                source_id: [7; 16],
                source_ix: 3,
                locator: Locator {
                    chunk_index: 2,
                    event_record_id: 11,
                },
                ingest_run: 1,
                parser_version: 1,
                flags: EventFlags::RECOVERED,
            },
        }
    }

    #[test]
    fn header_and_cancel_have_the_documented_bytes() {
        let mut out = Vec::new();
        write_header(&mut out).expect("write");
        assert_eq!(out, [0x4e, 0x45, 0x4e, 0x52, 1, 0, 0, 0]);
        let mut out = Vec::new();
        write_request(&mut out, &Request::Cancel).expect("write");
        assert_eq!(out, [1, 0, 0, 0, 3]);
    }

    #[test]
    fn an_event_survives_the_wire() {
        let mut wire = Vec::new();
        write_event(&mut wire, &sample_event()).expect("write");
        match read_response(&mut wire.as_slice()).expect("read") {
            Response::Event(e) => assert_eq!(*e, sample_event()),
            other => panic!("not an event: {other:?}"),
        }
    }

    #[test]
    fn requests_survive_the_wire() {
        let recorded = Fingerprint {
            size: 5,
            mtime: Some(UNIX_EPOCH + Duration::new(1_000, 7)),
            sha256: [9; 32],
        };
        for req in [
            Request::ParseSource {
                path: PathBuf::from("/tmp/x.evtx"),
                params: IngestParams {
                    source_ix: 4,
                    ingest_run: 2,
                },
            },
            Request::RawXml {
                path: PathBuf::from("a b.evtx"),
                locator: Locator {
                    chunk_index: 1,
                    event_record_id: 2,
                },
                recorded,
                check: SourceCheck::Sha256,
            },
            Request::Cancel,
        ] {
            let mut wire = Vec::new();
            write_request(&mut wire, &req).expect("write");
            assert_eq!(read_request(&mut wire.as_slice()).expect("read"), req);
        }
    }

    #[test]
    fn a_report_with_issues_survives_the_wire() {
        let mut issue_counts = BTreeMap::new();
        issue_counts.insert(IssueCode::WorkerCrashed, 2);
        let report = SourceReport {
            source_id: [1; 16],
            source_bytes: 10,
            records_ok: 3,
            records_skipped: 1,
            chunks_ok: 2,
            chunks_skipped: 1,
            chunks_empty: 4,
            issues: vec![RecordIssue {
                severity: IssueSeverity::SkipChunk,
                code: IssueCode::ChunkInvalid,
                chunk_index: Some(9),
                event_record_id: None,
                message: "bad".into(),
            }],
            issue_counts,
            status: SourceStatus::Partial,
        };
        let mut wire = Vec::new();
        let done = Response::Done {
            report: Box::new(report.clone()),
            fingerprint: Fingerprint {
                size: 10,
                mtime: None,
                sha256: [2; 32],
            },
        };
        write_response(&mut wire, &done).expect("write");
        match read_response(&mut wire.as_slice()).expect("read") {
            Response::Done { report: got, .. } => assert_eq!(*got, report),
            other => panic!("not done: {other:?}"),
        }
    }

    #[test]
    fn a_clean_end_between_frames_is_eof() {
        assert!(matches!(
            read_response(&mut [].as_slice()),
            Err(IpcError::Eof)
        ));
        assert!(matches!(
            read_header(&mut [].as_slice()),
            Err(IpcError::Eof)
        ));
    }

    #[test]
    fn a_truncated_frame_is_truncated() {
        let mut wire = frame(&[RES_PROGRESS, 1, 2, 3]);
        wire.truncate(wire.len() - 1);
        assert!(matches!(
            read_response(&mut wire.as_slice()),
            Err(IpcError::Truncated)
        ));
        // Not even the whole length field.
        assert!(matches!(
            read_response(&mut [5, 0].as_slice()),
            Err(IpcError::Truncated)
        ));
        // A header cut short.
        assert!(matches!(
            read_header(&mut b"NENR\x01".as_slice()),
            Err(IpcError::Truncated)
        ));
    }

    #[test]
    fn a_lying_length_is_refused_before_anything_is_read() {
        let wire = (MAX_FRAME + 1).to_le_bytes();
        assert!(matches!(
            read_response(&mut wire.as_slice()),
            Err(IpcError::FrameTooLarge { len }) if len == MAX_FRAME + 1
        ));
        // Within the limit but longer than the data that follows.
        let mut wire = 1_000_000_u32.to_le_bytes().to_vec();
        wire.extend_from_slice(&[RES_XML_OK, 0]);
        assert!(matches!(
            read_response(&mut wire.as_slice()),
            Err(IpcError::Truncated)
        ));
    }

    #[test]
    fn an_empty_frame_is_refused() {
        assert!(matches!(
            read_request(&mut 0_u32.to_le_bytes().as_slice()),
            Err(IpcError::EmptyFrame)
        ));
    }

    #[test]
    fn an_unknown_kind_is_refused() {
        assert!(matches!(
            read_request(&mut frame(&[200]).as_slice()),
            Err(IpcError::UnknownKind(200))
        ));
        assert!(matches!(
            read_response(&mut frame(&[200]).as_slice()),
            Err(IpcError::UnknownKind(200))
        ));
    }

    #[test]
    fn another_version_or_magic_is_refused() {
        assert!(matches!(
            read_header(&mut b"NENR\x02\x00\x00\x00".as_slice()),
            Err(IpcError::Version { found: 2 })
        ));
        assert!(matches!(
            read_header(&mut b"GET / HT".as_slice()),
            Err(IpcError::BadMagic)
        ));
    }

    #[test]
    fn malformed_bodies_are_typed_errors() {
        // A string longer than the frame.
        let mut body = vec![RES_XML_OK];
        body.extend_from_slice(&50_u32.to_le_bytes());
        body.extend_from_slice(b"abc");
        assert!(matches!(
            read_response(&mut frame(&body).as_slice()),
            Err(IpcError::Malformed(_))
        ));
        // A string that is not UTF-8.
        let mut body = vec![RES_XML_OK];
        body.extend_from_slice(&2_u32.to_le_bytes());
        body.extend_from_slice(&[0xff, 0xfe]);
        assert!(matches!(
            read_response(&mut frame(&body).as_slice()),
            Err(IpcError::Malformed(_))
        ));
        // Bytes after a complete message.
        assert!(matches!(
            read_request(&mut frame(&[REQ_CANCEL, 0]).as_slice()),
            Err(IpcError::Malformed(_))
        ));
        // A flag that is neither 0 nor 1, and an enum tag out of range.
        let mut ev = Vec::new();
        write_event(&mut ev, &sample_event()).expect("write");
        let mut bad_flag = ev.clone();
        // len(4) + kind(1) + ts(8+1+1) + ts_raw(8) = 23: the tz option flag.
        bad_flag[23] = 7;
        assert!(matches!(
            read_response(&mut bad_flag.as_slice()),
            Err(IpcError::Malformed(_))
        ));
        let mut bad_status = ev;
        bad_status[14] = 99;
        assert!(matches!(
            read_response(&mut bad_status.as_slice()),
            Err(IpcError::Malformed(_))
        ));
        // A count that promises more issues than the message can hold.
        let mut body = vec![RES_DONE];
        body.extend_from_slice(&[0; 16 + 48 + 1]);
        body.extend_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(
            read_response(&mut frame(&body).as_slice()),
            Err(IpcError::Malformed(_))
        ));
    }

    /// A frame of 16 MiB that claims 8 M issues: each issue takes at least 8 bytes, so the
    /// frame can hold 2 M at most. Bounding the count by the bytes left alone would let it
    /// pass and reserve gigabytes; run under `ulimit -v` to see that nothing large is asked.
    #[test]
    fn a_count_larger_than_the_frame_can_hold_is_refused_without_a_large_allocation() {
        let mut body = vec![RES_DONE];
        body.extend_from_slice(&[0; 16 + 48 + 1]);
        body.extend_from_slice(&8_000_000_u32.to_le_bytes());
        body.resize(MAX_FRAME as usize, 0);
        assert!(matches!(
            read_response(&mut frame(&body).as_slice()),
            Err(IpcError::Malformed("count is larger than the message"))
        ));
        // The same count with room for every item passes the bound (and then fails on the
        // fields, which are zeros here, with another error).
        let mut roomy = vec![RES_DONE];
        roomy.extend_from_slice(&[0; 16 + 48 + 1]);
        roomy.extend_from_slice(&2_u32.to_le_bytes());
        roomy.resize(roomy.len() + 16, 0);
        assert!(!matches!(
            read_response(&mut frame(&roomy).as_slice()),
            Err(IpcError::Malformed("count is larger than the message"))
        ));
    }
}
