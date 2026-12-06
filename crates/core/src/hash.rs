//! Streaming SHA-256 and the evidence guard (ADR-013, ADR-028).
//!
//! Evidence files are only ever opened read-only.

use std::fmt::Write as _;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use sha2::{Digest, Sha256};

const READ_BUF: usize = 1 << 20;

/// First 16 bytes of the file's SHA-256 (ADR-028).
pub type SourceId = [u8; 16];

/// Failure to read a file while hashing it.
#[derive(Debug, thiserror::Error)]
pub enum HashError {
    #[error("cannot read {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

/// What changed in a file between [`EvidenceGuard::begin`] and [`EvidenceGuard::verify`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Size,
    Mtime,
    Sha256,
}

/// Why an evidence check failed.
#[derive(Debug, thiserror::Error)]
pub enum GuardError {
    #[error(transparent)]
    Hash(#[from] HashError),
    #[error("evidence file changed during ingest: {0:?}")]
    Changed(Vec<Change>),
}

/// Size, mtime and SHA-256 of one file at one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fingerprint {
    pub size: u64,
    pub mtime: Option<SystemTime>,
    pub sha256: [u8; 32],
}

impl Fingerprint {
    /// The 16-byte source id derived from the SHA-256.
    pub fn source_id(&self) -> SourceId {
        source_id(&self.sha256)
    }

    /// The full SHA-256 as lowercase hex.
    pub fn sha256_hex(&self) -> String {
        to_hex(&self.sha256)
    }
}

/// Takes the first 16 bytes of a SHA-256 as the source id (ADR-028).
pub fn source_id(sha256: &[u8; 32]) -> SourceId {
    let mut id = [0_u8; 16];
    id.copy_from_slice(&sha256[..16]);
    id
}

/// Lowercase hex of `bytes`.
pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut out, b| {
        // Writing to a String cannot fail.
        let _ = write!(out, "{b:02x}");
        out
    })
}

/// Hashes the file in a streaming pass; size and mtime come from the same open handle.
pub fn fingerprint_file(path: &Path) -> Result<Fingerprint, HashError> {
    let io_err = |source| HashError::Io {
        path: path.to_path_buf(),
        source,
    };
    let mut file = File::open(path).map_err(io_err)?;
    let meta = file.metadata().map_err(io_err)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0_u8; READ_BUF];
    let mut size = 0_u64;
    loop {
        let n = file.read(&mut buf).map_err(io_err)?;
        if n == 0 {
            break;
        }
        // read() never returns more than buf.len(), so the slice is in range.
        hasher.update(buf.get(..n).unwrap_or_default());
        size += n as u64;
    }
    Ok(Fingerprint {
        size,
        mtime: meta.modified().ok(),
        sha256: hasher.finalize().into(),
    })
}

/// Like [`fingerprint_file`], for a caller that must stay responsive: `cancel` is read before
/// every block (`None` when it was set), and at most the size the file has when it is opened
/// is read, so a file that keeps growing cannot make the pass endless.
pub fn fingerprint_file_until(
    path: &Path,
    cancel: &AtomicBool,
) -> Result<Option<Fingerprint>, HashError> {
    let io_err = |source| HashError::Io {
        path: path.to_path_buf(),
        source,
    };
    let mut file = File::open(path).map_err(io_err)?;
    let meta = file.metadata().map_err(io_err)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0_u8; READ_BUF];
    let mut size = 0_u64;
    while size < meta.len() {
        if cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let room = usize::try_from(meta.len() - size).map_or(buf.len(), |r| r.min(buf.len()));
        let n = file
            .read(buf.get_mut(..room).unwrap_or_default())
            .map_err(io_err)?;
        if n == 0 {
            break;
        }
        // read() never returns more than the slice it was given.
        hasher.update(buf.get(..n).unwrap_or_default());
        size += n as u64;
    }
    Ok(Some(Fingerprint {
        size,
        mtime: meta.modified().ok(),
        sha256: hasher.finalize().into(),
    }))
}

/// Records the fingerprint before parsing and checks it again after (ADR-028).
#[derive(Debug)]
pub struct EvidenceGuard {
    path: PathBuf,
    before: Fingerprint,
}

impl EvidenceGuard {
    /// Fingerprints `path` before parsing starts.
    pub fn begin(path: &Path) -> Result<Self, HashError> {
        Ok(Self {
            path: path.to_path_buf(),
            before: fingerprint_file(path)?,
        })
    }

    /// The fingerprint recorded at [`begin`](Self::begin).
    pub fn before(&self) -> &Fingerprint {
        &self.before
    }

    /// The source id of the recorded fingerprint.
    pub fn source_id(&self) -> SourceId {
        self.before.source_id()
    }

    /// Re-hashes the file and compares size, mtime and SHA-256 with the recorded values.
    pub fn verify(&self) -> Result<Fingerprint, GuardError> {
        let after = fingerprint_file(&self.path)?;
        let mut changed = Vec::new();
        if after.size != self.before.size {
            changed.push(Change::Size);
        }
        if after.mtime != self.before.mtime {
            changed.push(Change::Mtime);
        }
        if after.sha256 != self.before.sha256 {
            changed.push(Change::Sha256);
        }
        if changed.is_empty() {
            Ok(after)
        } else {
            Err(GuardError::Changed(changed))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const ABC_SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn temp_with(content: &[u8]) -> tempfile::NamedTempFile {
        let mut f = tempfile::NamedTempFile::new().expect("tempfile");
        f.write_all(content).expect("write");
        f.flush().expect("flush");
        f
    }

    #[test]
    fn the_cancellable_pass_gives_the_same_fingerprint_and_stops_when_cancelled() {
        let f = temp_with(b"abc");
        let fp = fingerprint_file_until(f.path(), &AtomicBool::new(false))
            .expect("fingerprint")
            .expect("not cancelled");
        assert_eq!(fp.sha256_hex(), ABC_SHA256);
        assert_eq!(fp.size, 3);
        let stopped = fingerprint_file_until(f.path(), &AtomicBool::new(true)).expect("no error");
        assert!(stopped.is_none());
    }

    #[test]
    fn known_vector() {
        let f = temp_with(b"abc");
        let fp = fingerprint_file(f.path()).expect("fingerprint");
        assert_eq!(fp.sha256_hex(), ABC_SHA256);
        assert_eq!(fp.size, 3);
        assert_eq!(fp.source_id(), fp.sha256[..16]);
    }

    #[test]
    fn large_file_spans_buffers() {
        let data = vec![0x5a_u8; READ_BUF * 2 + 17];
        let f = temp_with(&data);
        let fp = fingerprint_file(f.path()).expect("fingerprint");
        assert_eq!(fp.size, data.len() as u64);
        assert_eq!(fp.sha256, <[u8; 32]>::from(Sha256::digest(&data)));
    }

    #[test]
    fn missing_file_is_typed_error() {
        let err = fingerprint_file(Path::new("/nonexistent/nenrin/x")).expect_err("must fail");
        assert!(matches!(err, HashError::Io { .. }));
    }

    #[test]
    fn guard_accepts_unchanged_file() {
        let f = temp_with(b"abc");
        let guard = EvidenceGuard::begin(f.path()).expect("begin");
        assert_eq!(guard.verify().expect("verify"), *guard.before());
    }

    #[test]
    fn guard_detects_content_change_with_same_size() {
        let f = temp_with(b"abc");
        let guard = EvidenceGuard::begin(f.path()).expect("begin");
        std::fs::write(f.path(), b"abd").expect("rewrite");
        match guard.verify() {
            Err(GuardError::Changed(c)) => assert!(c.contains(&Change::Sha256)),
            other => panic!("expected Changed, got {other:?}"),
        }
    }

    #[test]
    fn guard_detects_size_change() {
        let f = temp_with(b"abc");
        let guard = EvidenceGuard::begin(f.path()).expect("begin");
        std::fs::write(f.path(), b"abcd").expect("rewrite");
        match guard.verify() {
            Err(GuardError::Changed(c)) => assert!(c.contains(&Change::Size)),
            other => panic!("expected Changed, got {other:?}"),
        }
    }

    #[test]
    fn read_only_file_can_be_fingerprinted() {
        let f = temp_with(b"abc");
        let mut perms = std::fs::metadata(f.path()).expect("meta").permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(f.path(), perms).expect("chmod");
        assert!(EvidenceGuard::begin(f.path()).is_ok());
    }
}
