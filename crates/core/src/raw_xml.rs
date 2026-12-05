//! Raw XML of one record, re-parsed from its source file on demand (ADR-028, design 5.3-5.4).
//!
//! The file is opened read-only. Only the one chunk named by the locator is read; the file is
//! first compared with the fingerprint recorded at ingest so that XML is never shown from a
//! file that is not the evidence that was loaded.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use evtx::EvtxChunkData;
use evtx::err::EvtxError;

use crate::evtx_source::{CHUNK_BYTES, FILE_HEADER_BYTES, parser_settings};
use crate::hash::{Fingerprint, HashError, fingerprint_file};
use crate::model::Locator;

/// Why the XML of a record could not be produced. Each cause is its own variant.
#[derive(Debug, thiserror::Error)]
pub enum RawXmlError {
    #[error("source file not found: {}", path.display())]
    FileMissing { path: PathBuf },
    #[error("cannot read {}: {source}", path.display())]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("source file size changed: recorded {recorded} bytes, found {found}")]
    SizeChanged { recorded: u64, found: u64 },
    #[error("source file modified time changed since ingest")]
    MtimeChanged {
        recorded: Option<SystemTime>,
        found: Option<SystemTime>,
    },
    #[error("chunk {chunk_index} lies beyond the end of the file")]
    ChunkOutOfRange { chunk_index: u32 },
    #[error("chunk {chunk_index} cannot be parsed: {message}")]
    BadChunk { chunk_index: u32, message: String },
    #[error("record {event_record_id} is not in chunk {chunk_index}")]
    RecordNotFound {
        chunk_index: u32,
        event_record_id: u64,
    },
    #[error("record {event_record_id} in chunk {chunk_index} cannot be rendered: {message}")]
    RecordUnreadable {
        chunk_index: u32,
        event_record_id: u64,
        message: String,
    },
}

/// Why a chosen file is not the recorded source.
#[derive(Debug, thiserror::Error)]
pub enum VerifyError {
    #[error(transparent)]
    Hash(#[from] HashError),
    #[error("different size: recorded {recorded} bytes, found {found}")]
    SizeDiffers { recorded: u64, found: u64 },
    #[error("different SHA-256")]
    Sha256Differs,
}

/// XML of the record at `locator`, re-parsed from `path`.
///
/// `recorded` is the fingerprint taken at ingest; size and mtime must still match. The hash is
/// not recomputed here (it would read the whole file on every click); use
/// [`verify_source_file`] for that.
pub fn raw_xml(
    path: &Path,
    locator: &Locator,
    recorded: &Fingerprint,
) -> Result<String, RawXmlError> {
    let io = |source: std::io::Error| match source.kind() {
        std::io::ErrorKind::NotFound => RawXmlError::FileMissing {
            path: path.to_path_buf(),
        },
        _ => RawXmlError::Io {
            path: path.to_path_buf(),
            source,
        },
    };
    let mut file = File::open(path).map_err(io)?;
    let meta = file.metadata().map_err(io)?;
    if meta.len() != recorded.size {
        return Err(RawXmlError::SizeChanged {
            recorded: recorded.size,
            found: meta.len(),
        });
    }
    let found = meta.modified().ok();
    if found != recorded.mtime {
        return Err(RawXmlError::MtimeChanged {
            recorded: recorded.mtime,
            found,
        });
    }
    let chunk_index = locator.chunk_index;
    let out_of_range = || RawXmlError::ChunkOutOfRange { chunk_index };
    let start = u64::from(chunk_index)
        .checked_mul(CHUNK_BYTES)
        .and_then(|o| o.checked_add(FILE_HEADER_BYTES))
        .ok_or_else(out_of_range)?;
    if start
        .checked_add(CHUNK_BYTES)
        .is_none_or(|end| end > meta.len())
    {
        return Err(out_of_range());
    }
    file.seek(SeekFrom::Start(start)).map_err(io)?;
    let mut data = Vec::new();
    file.take(CHUNK_BYTES).read_to_end(&mut data).map_err(io)?;
    // The parser is third-party code on hostile bytes; a panic becomes a typed error.
    catch_unwind(AssertUnwindSafe(|| {
        render(data, chunk_index, locator.event_record_id)
    }))
    .unwrap_or_else(|_| {
        Err(RawXmlError::BadChunk {
            chunk_index,
            message: "parser panicked".into(),
        })
    })
}

fn render(data: Vec<u8>, chunk_index: u32, event_record_id: u64) -> Result<String, RawXmlError> {
    let bad = |message: String| RawXmlError::BadChunk {
        chunk_index,
        message,
    };
    // Checksums are not enforced, as at ingest: a record shown in the table must be showable.
    let mut chunk = EvtxChunkData::new(data, false).map_err(|e| bad(e.to_string()))?;
    chunk.number = Some(u64::from(chunk_index));
    let mut parsed = chunk
        .parse(std::sync::Arc::new(parser_settings()))
        .map_err(|e| bad(e.to_string()))?;
    let unreadable = |message: String| RawXmlError::RecordUnreadable {
        chunk_index,
        event_record_id,
        message,
    };
    for record in parsed.iter() {
        match record {
            Ok(record) if record.event_record_id == event_record_id => {
                return record
                    .into_xml()
                    .map(|r| r.data)
                    .map_err(|e| unreadable(e.to_string()));
            }
            Err(EvtxError::FailedToParseRecord { record_id, source })
                if record_id == event_record_id =>
            {
                return Err(unreadable(source.to_string()));
            }
            _ => {}
        }
    }
    Err(RawXmlError::RecordNotFound {
        chunk_index,
        event_record_id,
    })
}

/// Checks that the file at `path` is the recorded source: size first (cheap), then SHA-256.
/// Mtime is not compared, since a copy of the evidence has its own.
pub fn verify_source_file(path: &Path, recorded: &Fingerprint) -> Result<(), VerifyError> {
    let size = std::fs::metadata(path)
        .map_err(|source| HashError::Io {
            path: path.to_path_buf(),
            source,
        })?
        .len();
    if size != recorded.size {
        return Err(VerifyError::SizeDiffers {
            recorded: recorded.size,
            found: size,
        });
    }
    if fingerprint_file(path)?.sha256 != recorded.sha256 {
        return Err(VerifyError::Sha256Differs);
    }
    Ok(())
}
