//! EVTX subset of the canonical event model (`02-architecture.md` §3.1, §3.4, §3.5).
//!
//! Plain structs for now; the struct-of-arrays store comes later.

use serde::{Serialize, Serializer};

use crate::hash::{SourceId, to_hex};
use crate::time::Instant;

/// Bumped whenever normalisation output changes for the same input.
pub const PARSER_VERSION: u32 = 1;

/// Event flag bits (`flags: u16`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct EventFlags(pub u16);

impl EventFlags {
    pub const RECOVERED: Self = Self(1 << 0);
    pub const PARTIAL_PARSE: Self = Self(1 << 1);

    /// True when every bit of `other` is set.
    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Sets every bit of `other`.
    pub fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }
}

/// Normalised severity; the app shows EVTX level 0 as Information.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[repr(u8)]
pub enum Severity {
    Unknown = 0,
    Info = 1,
    Low = 2,
    Medium = 3,
    High = 4,
    Critical = 5,
}

impl Severity {
    /// Maps the EVTX `Level` (1 critical, 2 error, 3 warning, 4 information, 5 verbose).
    pub fn from_evtx_level(level: Option<u8>) -> Self {
        match level {
            Some(1) => Self::Critical,
            Some(2) => Self::High,
            Some(3) => Self::Medium,
            Some(4) => Self::Info,
            Some(5) => Self::Low,
            _ => Self::Unknown,
        }
    }
}

/// EVTX record locator (ADR-028): chunk number in the file and the record id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Locator {
    pub chunk_index: u32,
    pub event_record_id: u64,
}

fn serialize_hex<S: Serializer>(id: &SourceId, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&to_hex(id))
}

/// Where an event came from, copied into every row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Provenance {
    #[serde(serialize_with = "serialize_hex")]
    pub source_id: SourceId,
    pub source_ix: u16,
    pub locator: Locator,
    pub ingest_run: u32,
    pub parser_version: u32,
    pub flags: EventFlags,
}

/// One normalised EVTX event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Event {
    #[serde(flatten)]
    pub ts: Instant,
    /// Original FILETIME, retained verbatim (ADR-027).
    pub ts_raw: u64,
    /// EVTX instants are UTC by format, so the offset is 0 (ADR-027).
    pub tz_offset_min: Option<i16>,
    pub event_code: Option<u32>,
    pub provider: Option<String>,
    pub channel: Option<String>,
    pub host: Option<String>,
    pub user: Option<String>,
    pub domain: Option<String>,
    pub level: Option<u8>,
    pub severity: Severity,
    pub message: String,
    pub provenance: Provenance,
}

/// How much a parser issue affected the ingest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum IssueSeverity {
    Warn,
    SkipRecord,
    SkipChunk,
    Fatal,
}

/// Stable machine-readable issue codes, counted per code in the report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
pub enum IssueCode {
    /// Chunk could not be read or validated (magic, header, checksum).
    ChunkInvalid,
    /// Parsing a chunk panicked; the chunk was skipped.
    ChunkPanic,
    /// Chunk checksum does not match; the chunk is still parsed.
    ChunkChecksum,
    /// A record header or body could not be parsed.
    RecordInvalid,
    /// A record's XML/JSON rendering lacked the expected structure.
    RecordUnexpectedShape,
    /// The file ends inside a chunk; the partial chunk is skipped.
    TruncatedChunk,
    /// The header declares more chunks than the file holds.
    TruncatedFile,
    /// File-level problem (header, unreadable input).
    FileInvalid,
    /// File header marks the log dirty (not closed cleanly); records may be missing.
    FileDirty,
    /// File header checksum does not match; parsing continues.
    FileHeaderChecksum,
    /// The worker process died or was killed unexpectedly; the source is partial.
    WorkerCrashed,
    /// The worker was stopped by its memory cap; the source is partial.
    WorkerMemoryLimit,
    /// The worker sent bytes the host could not understand; the source is partial.
    WorkerProtocol,
    /// The worker program could not be found or started; the source has no records.
    WorkerNotFound,
    /// The worker said nothing for too long and was stopped; the source is partial.
    WorkerTimedOut,
}

impl std::fmt::Display for IssueCode {
    /// Plain words for the analyst; the variant names are for machines.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::ChunkInvalid => "a chunk could not be read and was skipped",
            Self::ChunkPanic => "the parser failed on a chunk and the chunk was skipped",
            Self::ChunkChecksum => "a chunk checksum does not match; the chunk was still read",
            Self::RecordInvalid => "a record could not be parsed and was skipped",
            Self::RecordUnexpectedShape => "a record did not have the expected structure",
            Self::TruncatedChunk => "the file ends inside a chunk; the partial chunk was skipped",
            Self::TruncatedFile => "the file holds fewer chunks than its header declares",
            Self::FileInvalid => "the file could not be read as an event log",
            Self::FileDirty => "the log was not closed cleanly; records may be missing",
            Self::FileHeaderChecksum => "the file header checksum does not match",
            Self::WorkerCrashed => "the parser process stopped unexpectedly; the source is partial",
            Self::WorkerMemoryLimit => {
                "the parser process hit its memory limit and was stopped; the source is partial"
            }
            Self::WorkerProtocol => {
                "the parser process sent data that could not be understood; the source is partial"
            }
            Self::WorkerNotFound => {
                "the parser program was not found or could not be started; the source was not read"
            }
            Self::WorkerTimedOut => {
                "the parser process stopped answering and was stopped; the source is partial"
            }
        })
    }
}

/// One parser issue, with the locator of the record or chunk it concerns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RecordIssue {
    pub severity: IssueSeverity,
    pub code: IssueCode,
    pub chunk_index: Option<u32>,
    pub event_record_id: Option<u64>,
    pub message: String,
}

/// Overall outcome of ingesting one source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum SourceStatus {
    Complete,
    Partial,
    Failed,
    Cancelled,
}

/// Outcome of ingesting one source (§3.5). `issues` is capped; `issue_counts` is exact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SourceReport {
    #[serde(serialize_with = "serialize_hex")]
    pub source_id: SourceId,
    /// Size of the source file when it was fingerprinted, not bytes consumed by the parser.
    pub source_bytes: u64,
    pub records_ok: u64,
    pub records_skipped: u64,
    pub chunks_ok: u64,
    pub chunks_skipped: u64,
    /// Chunk slots in the file the parser did not yield: all-zero (wiped or never used)
    /// regions. Derived from file size minus chunks seen.
    pub chunks_empty: u64,
    pub issues: Vec<RecordIssue>,
    pub issue_counts: std::collections::BTreeMap<IssueCode, u64>,
    pub status: SourceStatus,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::filetime_to_instant;

    #[test]
    fn issue_codes_read_as_plain_words() {
        assert_eq!(
            IssueCode::WorkerCrashed.to_string(),
            "the parser process stopped unexpectedly; the source is partial"
        );
        assert_eq!(
            IssueCode::WorkerMemoryLimit.to_string(),
            "the parser process hit its memory limit and was stopped; the source is partial"
        );
        assert_eq!(
            IssueCode::WorkerProtocol.to_string(),
            "the parser process sent data that could not be understood; the source is partial"
        );
        assert_eq!(
            IssueCode::WorkerNotFound.to_string(),
            "the parser program was not found or could not be started; the source was not read"
        );
        assert_eq!(
            IssueCode::WorkerTimedOut.to_string(),
            "the parser process stopped answering and was stopped; the source is partial"
        );
        for (code, text) in [
            (
                IssueCode::ChunkInvalid,
                "a chunk could not be read and was skipped",
            ),
            (
                IssueCode::ChunkPanic,
                "the parser failed on a chunk and the chunk was skipped",
            ),
            (
                IssueCode::ChunkChecksum,
                "a chunk checksum does not match; the chunk was still read",
            ),
            (
                IssueCode::RecordInvalid,
                "a record could not be parsed and was skipped",
            ),
            (
                IssueCode::RecordUnexpectedShape,
                "a record did not have the expected structure",
            ),
            (
                IssueCode::TruncatedChunk,
                "the file ends inside a chunk; the partial chunk was skipped",
            ),
            (
                IssueCode::TruncatedFile,
                "the file holds fewer chunks than its header declares",
            ),
            (
                IssueCode::FileInvalid,
                "the file could not be read as an event log",
            ),
            (
                IssueCode::FileHeaderChecksum,
                "the file header checksum does not match",
            ),
        ] {
            assert_eq!(code.to_string(), text);
        }
        assert_eq!(
            IssueCode::FileDirty.to_string(),
            "the log was not closed cleanly; records may be missing"
        );
    }

    #[test]
    fn severity_mapping() {
        // EVTX Level: 1 critical, 2 error, 3 warning, 4 information, 5 verbose; else unknown.
        let got: Vec<_> = [
            Some(0),
            Some(1),
            Some(2),
            Some(3),
            Some(4),
            Some(5),
            Some(255),
            None,
        ]
        .into_iter()
        .map(Severity::from_evtx_level)
        .collect();
        assert_eq!(
            got,
            [
                Severity::Unknown,
                Severity::Critical,
                Severity::High,
                Severity::Medium,
                Severity::Info,
                Severity::Low,
                Severity::Unknown,
                Severity::Unknown,
            ]
        );
    }

    #[test]
    fn event_serialises_with_flattened_time_and_hex_source_id() {
        let event = Event {
            ts: filetime_to_instant(crate::time::FILETIME_UNIX_EPOCH_TICKS),
            ts_raw: crate::time::FILETIME_UNIX_EPOCH_TICKS,
            tz_offset_min: Some(0),
            event_code: Some(4624),
            provider: None,
            channel: None,
            host: None,
            user: None,
            domain: None,
            level: None,
            severity: Severity::Unknown,
            message: String::new(),
            provenance: Provenance {
                source_id: [0xab; 16],
                source_ix: 0,
                locator: Locator {
                    chunk_index: 2,
                    event_record_id: 7,
                },
                ingest_run: 1,
                parser_version: PARSER_VERSION,
                flags: EventFlags::default(),
            },
        };
        let v = serde_json::to_value(&event).expect("serialise");
        assert_eq!(v["ts_utc_ns"], 0);
        assert_eq!(v["provenance"]["source_id"], "ab".repeat(16));
        assert_eq!(v["provenance"]["locator"]["chunk_index"], 2);
    }
}
