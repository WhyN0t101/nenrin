//! Raw XML of one record, re-parsed from its source file on demand (ADR-028, design 5.3-5.4).
//!
//! The file is opened read-only. Only the one chunk named by the locator is read; the file is
//! first compared with the fingerprint recorded at ingest so that XML is never shown from a
//! file that is not the evidence that was loaded.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use evtx::EvtxChunkData;
use evtx::err::EvtxError;
use sha2::{Digest, Sha256};

use crate::evtx_source::{CHUNK_BYTES, FILE_HEADER_BYTES, parser_settings};
use crate::hash::{Fingerprint, HashError, fingerprint_file};
use crate::host::{self, HostConfig, ParserMode};
use crate::ipc::SourceCheck;
use crate::model::{IssueCode, Locator};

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
    #[error("different size: recorded {recorded} bytes, found {found}")]
    SizeDiffers { recorded: u64, found: u64 },
    #[error("different SHA-256")]
    Sha256Differs,
    #[error("the file changed while it was being read")]
    ChangedWhileReading,
    /// The worker process failed while producing the XML; `code` says how.
    #[error("{code} ({detail})")]
    Worker { code: IssueCode, detail: String },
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
    let start = chunk_start(locator.chunk_index, meta.len())?;
    file.seek(SeekFrom::Start(start)).map_err(io)?;
    let mut data = Vec::new();
    file.take(CHUNK_BYTES).read_to_end(&mut data).map_err(io)?;
    render_guarded(data, locator)
}

/// Byte offset of chunk `chunk_index`, or `ChunkOutOfRange` when it does not fit in `len`.
fn chunk_start(chunk_index: u32, len: u64) -> Result<u64, RawXmlError> {
    let out_of_range = || RawXmlError::ChunkOutOfRange { chunk_index };
    let start = u64::from(chunk_index)
        .checked_mul(CHUNK_BYTES)
        .and_then(|o| o.checked_add(FILE_HEADER_BYTES))
        .ok_or_else(out_of_range)?;
    if start.checked_add(CHUNK_BYTES).is_none_or(|end| end > len) {
        return Err(out_of_range());
    }
    Ok(start)
}

/// The parser is third-party code on hostile bytes; a panic becomes a typed error.
fn render_guarded(data: Vec<u8>, locator: &Locator) -> Result<String, RawXmlError> {
    let chunk_index = locator.chunk_index;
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

/// XML of the record at `locator` from a file the user chose, checked and read in one pass on
/// one open handle (F6, audit 7): size and SHA-256 must equal `recorded`, and the chunk comes
/// from the very bytes that were hashed. A swap of the path after the open is not seen (the
/// handle keeps the old file); a change of the file during the pass changes the hash. Reads
/// the whole file, so it is for the choose-another-copy case, not for every click.
pub fn raw_xml_verified(
    path: &Path,
    locator: &Locator,
    recorded: &Fingerprint,
) -> Result<String, RawXmlError> {
    let io = |source: io::Error| match source.kind() {
        io::ErrorKind::NotFound => RawXmlError::FileMissing {
            path: path.to_path_buf(),
        },
        _ => RawXmlError::Io {
            path: path.to_path_buf(),
            source,
        },
    };
    let mut file = File::open(path).map_err(io)?;
    let len = file.metadata().map_err(io)?.len();
    if len != recorded.size {
        return Err(RawXmlError::SizeDiffers {
            recorded: recorded.size,
            found: len,
        });
    }
    let start = chunk_start(locator.chunk_index, len)?;
    let data = hash_and_capture(&mut file, start, recorded)?.map_err(io)?;
    render_guarded(data, locator)
}

/// Reads `r` to its end, hashing every byte and keeping the `CHUNK_BYTES` at `start`.
/// The outer error is a mismatch with `recorded`; the inner one is an I/O failure.
fn hash_and_capture(
    r: &mut impl Read,
    start: u64,
    recorded: &Fingerprint,
) -> Result<io::Result<Vec<u8>>, RawXmlError> {
    let mut hasher = Sha256::new();
    let mut buf = vec![0_u8; 1 << 20];
    let mut captured = Vec::with_capacity(usize::try_from(CHUNK_BYTES).unwrap_or(0));
    let mut offset = 0_u64;
    loop {
        let n = match r.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Ok(Err(e)),
        };
        let block = buf.get(..n).unwrap_or_default();
        hasher.update(block);
        let from = start.saturating_sub(offset);
        if let Some(part) = usize::try_from(from).ok().and_then(|f| block.get(f..)) {
            let room = usize::try_from(CHUNK_BYTES).unwrap_or(0) - captured.len();
            captured.extend_from_slice(part.get(..part.len().min(room)).unwrap_or_default());
        }
        offset += n as u64;
        // A file that grows while it is read must not make the pass endless.
        if offset > recorded.size {
            return Err(RawXmlError::SizeDiffers {
                recorded: recorded.size,
                found: offset,
            });
        }
    }
    if offset != recorded.size {
        return Err(RawXmlError::SizeDiffers {
            recorded: recorded.size,
            found: offset,
        });
    }
    if <[u8; 32]>::from(hasher.finalize()) != recorded.sha256 {
        return Err(RawXmlError::Sha256Differs);
    }
    Ok(Ok(captured))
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

/// XML of one record, parsed by `mode`: in the worker process (`Worker`, the only mode the app
/// uses) or in this process. `check` says how the file is compared with `recorded` first.
pub fn raw_xml_with(
    mode: ParserMode,
    cfg: &HostConfig,
    path: &Path,
    locator: &Locator,
    recorded: &Fingerprint,
    check: SourceCheck,
) -> Result<String, RawXmlError> {
    match (mode, check) {
        (ParserMode::Worker, check) => host::raw_xml(cfg, path, locator, recorded, check),
        (ParserMode::InProcess, SourceCheck::SizeAndMtime) => raw_xml(path, locator, recorded),
        (ParserMode::InProcess, SourceCheck::Sha256) => raw_xml_verified(path, locator, recorded),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evtx_source::{IngestParams, ingest_to_vec};
    use crate::hash::fingerprint_file;

    fn fixture() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/evtx/new-user-security.evtx")
    }

    fn first_locator() -> Locator {
        let (events, _) = ingest_to_vec(&fixture(), IngestParams::default()).expect("ingest");
        events.first().expect("an event").provenance.locator
    }

    #[test]
    fn a_verified_read_of_an_identical_copy_gives_the_same_xml_whatever_its_mtime() {
        let original = fixture();
        let recorded = fingerprint_file(&original).expect("hash");
        let copy = std::env::temp_dir().join(format!("nenrin-f6-copy-{}.evtx", std::process::id()));
        std::fs::copy(&original, &copy).expect("copy");
        let locator = first_locator();
        let expected = raw_xml(&original, &locator, &recorded).expect("original");
        let got = raw_xml_verified(&copy, &locator, &recorded);
        std::fs::remove_file(&copy).expect("cleanup");
        assert_eq!(got.expect("verified"), expected);
    }

    #[test]
    fn a_source_that_never_ends_is_refused_once_it_passes_the_recorded_size() {
        let recorded = Fingerprint {
            size: 3 << 20,
            mtime: None,
            sha256: [0; 32],
        };
        // Zeros without end: before the bound this loop never returned.
        let result = hash_and_capture(&mut io::repeat(0), FILE_HEADER_BYTES, &recorded);
        assert!(matches!(
            result,
            Err(RawXmlError::SizeDiffers { recorded: 3_145_728, found }) if found > 3_145_728
        ));
    }

    fn capture(data: &[u8], recorded: &Fingerprint) -> Result<io::Result<Vec<u8>>, RawXmlError> {
        hash_and_capture(&mut io::Cursor::new(data), FILE_HEADER_BYTES, recorded)
    }

    #[test]
    fn a_byte_that_changes_anywhere_in_the_pass_refuses_the_read() {
        let bytes = std::fs::read(fixture()).expect("read");
        let recorded = fingerprint_file(&fixture()).expect("hash");
        let chunk = usize::try_from(CHUNK_BYTES).expect("small");
        let in_chunk = usize::try_from(FILE_HEADER_BYTES).expect("small") + 100;
        let last = bytes.len() - 1;
        // The unchanged bytes pass and yield exactly the chunk at the given offset.
        let ok = capture(&bytes, &recorded).expect("match").expect("io");
        assert_eq!(ok.as_slice(), &bytes[4096..4096 + chunk]);
        for at in [in_chunk, last, 10] {
            let mut changed = bytes.clone();
            changed[at] ^= 1;
            assert!(
                matches!(
                    capture(&changed, &recorded),
                    Err(RawXmlError::Sha256Differs)
                ),
                "byte {at}"
            );
        }
    }

    #[test]
    fn a_file_that_grew_or_shrank_during_the_pass_is_a_size_difference() {
        let bytes = std::fs::read(fixture()).expect("read");
        let recorded = fingerprint_file(&fixture()).expect("hash");
        let mut longer = bytes.clone();
        longer.push(0);
        assert!(matches!(
            capture(&longer, &recorded),
            Err(RawXmlError::SizeDiffers { .. })
        ));
        assert!(matches!(
            capture(&bytes[..bytes.len() - 1], &recorded),
            Err(RawXmlError::SizeDiffers { .. })
        ));
    }
}
