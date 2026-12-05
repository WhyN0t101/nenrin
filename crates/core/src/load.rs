//! App-facing loader: one or more `.evtx` files into one [`Store`].
//!
//! Each file is ingested with its own [`crate::hash::EvidenceGuard`] and `source_ix` (its
//! position in `paths`). The cancel flag and the progress callback are served once per chunk.
//! A load either returns a complete store or an error; a cancelled or failed load never
//! yields a partial one.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::evtx_source::{IngestParams, IngestTick, SourceError, ingest_path_fingerprinted};
use crate::hash::Fingerprint;
use crate::host::{self, HostConfig, ParserMode};
use crate::model::{RecordIssue, SourceReport};
use crate::store::{Store, StoreBuilder, StoreError};

/// Running totals for the status bar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Progress {
    pub bytes_read: u64,
    pub bytes_total: u64,
    pub events: u64,
    pub issues: u64,
}

/// A stored parser issue tagged with its source index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadIssue {
    pub source_ix: u16,
    pub issue: RecordIssue,
}

/// The result of a successful load: one store, one report per source, and flattened issues.
#[derive(Debug)]
pub struct Loaded {
    pub store: Store,
    /// One per input path, in input order; index = `source_ix`.
    pub reports: Vec<SourceReport>,
    /// Size, mtime and full SHA-256 of each input as recorded at ingest; same order as `reports`.
    pub fingerprints: Vec<Fingerprint>,
    /// Stored issues of every report, in source order. Each report keeps at most
    /// [`crate::evtx_source::MAX_STORED_ISSUES`]; `issue_counts` there stays exact.
    pub issues: Vec<LoadIssue>,
}

/// Why a load failed; no partial store is returned.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error("load cancelled")]
    Cancelled,
    #[error("cannot read {}: {source}", path.display())]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{}: {source}", path.display())]
    Source {
        source_ix: u16,
        path: PathBuf,
        source: SourceError,
    },
    #[error("at most {} sources can be loaded at once", u16::MAX)]
    TooManySources,
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// Loads `paths` into one store with the worker found next to the running executable.
/// See [`load_evtx_with`].
pub fn load_evtx<P: AsRef<Path>>(
    paths: &[P],
    cancel: &AtomicBool,
    progress: &(dyn Fn(Progress) + Sync),
    mode: ParserMode,
) -> Result<Loaded, LoadError> {
    load_evtx_with(paths, cancel, progress, mode, &HostConfig::default())
}

/// Loads `paths` into one store. `cancel` is read between chunks; `progress` is called from
/// the calling thread before each chunk and after each file. With [`ParserMode::Worker`] a
/// worker that fails turns its source into a partial one (status `Partial`, one counted
/// issue) instead of failing the load.
pub fn load_evtx_with<P: AsRef<Path>>(
    paths: &[P],
    cancel: &AtomicBool,
    progress: &(dyn Fn(Progress) + Sync),
    mode: ParserMode,
    host_config: &HostConfig,
) -> Result<Loaded, LoadError> {
    if u16::try_from(paths.len()).is_err() {
        return Err(LoadError::TooManySources);
    }
    let sizes = paths
        .iter()
        .map(|p| {
            let path = p.as_ref();
            std::fs::metadata(path)
                .map(|m| m.len())
                .map_err(|source| LoadError::Io {
                    path: path.to_path_buf(),
                    source,
                })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut totals = Progress {
        bytes_total: sizes.iter().sum(),
        ..Progress::default()
    };
    let mut builder = StoreBuilder::new();
    let mut reports = Vec::with_capacity(paths.len());
    let mut fingerprints = Vec::with_capacity(paths.len());
    let mut issues = Vec::new();

    for (ix, path) in paths.iter().enumerate() {
        let path = path.as_ref();
        let source_ix = u16::try_from(ix).map_err(|_| LoadError::TooManySources)?;
        let params = IngestParams {
            source_ix,
            ingest_run: 0,
        };
        // The sink cannot return an error, so the first store error is parked here and
        // stops the ingest through `tick`.
        let store_err: RefCell<Option<StoreError>> = RefCell::new(None);
        let base = totals;
        let events = Cell::new(base.events);
        let sink = |event| {
            if store_err.borrow().is_some() {
                return;
            }
            match builder.push(&event) {
                Ok(_) => events.set(events.get() + 1),
                Err(e) => *store_err.borrow_mut() = Some(e),
            }
        };
        let tick = |tick: IngestTick| {
            if cancel.load(Ordering::Relaxed) || store_err.borrow().is_some() {
                return false;
            }
            progress(Progress {
                bytes_read: base.bytes_read + tick.bytes_done,
                events: events.get(),
                issues: base.issues + tick.issues,
                ..base
            });
            true
        };
        let report = match mode {
            ParserMode::InProcess => ingest_path_fingerprinted(path, params, sink, tick),
            ParserMode::Worker => host::parse_source(host_config, path, params, cancel, sink, tick),
        };
        if let Some(e) = store_err.into_inner() {
            return Err(e.into());
        }
        let (report, fingerprint) = report.map_err(|source| match source {
            SourceError::Cancelled => LoadError::Cancelled,
            source => LoadError::Source {
                source_ix,
                path: path.to_path_buf(),
                source,
            },
        })?;
        totals.events = events.get();
        totals.bytes_read += sizes.get(ix).copied().unwrap_or(0);
        totals.issues += report.issue_counts.values().sum::<u64>();
        progress(totals);
        issues.extend(report.issues.iter().map(|issue| LoadIssue {
            source_ix,
            issue: issue.clone(),
        }));
        reports.push(report);
        fingerprints.push(fingerprint);
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(LoadError::Cancelled);
    }
    Ok(Loaded {
        store: builder.build(),
        reports,
        fingerprints,
        issues,
    })
}
