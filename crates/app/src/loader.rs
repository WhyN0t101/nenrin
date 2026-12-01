//! Background load of `.evtx` files through the core loader. The app only reads the files:
//! the core guard fingerprints each one before and after parsing (ADR-028).

use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
};

use nenrin_core::load::{LoadError, Loaded, Progress, load_evtx};

pub type LoadResult = Result<Loaded, LoadError>;

/// A running load. Poll [`LoadHandle::try_finish`]; drop does not stop the thread, [`cancel`] does.
///
/// [`cancel`]: LoadHandle::cancel
pub struct LoadHandle {
    pub paths: Vec<PathBuf>,
    cancel: Arc<AtomicBool>,
    progress: Arc<Mutex<Progress>>,
    result: mpsc::Receiver<LoadResult>,
}

impl LoadHandle {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn progress(&self) -> Progress {
        *self.progress.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `Some` once the load ended, whatever the outcome.
    pub fn try_finish(&self) -> Option<LoadResult> {
        match self.result.try_recv() {
            Ok(result) => Some(result),
            Err(mpsc::TryRecvError::Empty) => None,
            // The thread died without a result: report it instead of waiting forever.
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(LoadError::Cancelled)),
        }
    }
}

pub fn spawn(paths: Vec<PathBuf>) -> LoadHandle {
    let cancel = Arc::new(AtomicBool::new(false));
    let progress = Arc::new(Mutex::new(Progress::default()));
    let (tx, result) = mpsc::channel();
    let (worker_cancel, worker_progress, worker_paths) =
        (cancel.clone(), progress.clone(), paths.clone());
    thread::spawn(move || {
        let outcome = load_evtx(&worker_paths, &worker_cancel, &|p| {
            *worker_progress
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = p;
        });
        // The receiver is gone when the window closed; nothing left to tell.
        let _ = tx.send(outcome);
    });
    LoadHandle {
        paths,
        cancel,
        progress,
        result,
    }
}

#[cfg(test)]
mod tests {
    use std::{path::Path, time::Duration};

    use nenrin_core::hash::fingerprint_file;

    use super::*;

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/evtx")
            .join(name)
    }

    fn wait(handle: &LoadHandle) -> LoadResult {
        for _ in 0..600 {
            if let Some(result) = handle.try_finish() {
                return result;
            }
            thread::sleep(Duration::from_millis(50));
        }
        panic!("load did not finish in 30 s");
    }

    #[test]
    fn opening_a_file_leaves_its_hash_size_and_mtime_unchanged() {
        // Hard rule 1 (AGENTS.md): evidence is read-only.
        let path = fixture("new-user-security.evtx");
        let before = fingerprint_file(&path).expect("fixture");
        let loaded = wait(&spawn(vec![path.clone()])).expect("load");
        assert!(!loaded.store.is_empty(), "the fixture holds events");
        let after = fingerprint_file(&path).expect("fixture");
        assert_eq!(before.sha256, after.sha256);
        assert_eq!(before.size, after.size);
        assert_eq!(before.mtime, after.mtime);
    }

    #[test]
    fn a_missing_file_ends_in_an_error_not_a_hang_or_panic() {
        let outcome = wait(&spawn(vec![fixture("does-not-exist.evtx")]));
        assert!(matches!(outcome, Err(LoadError::Io { .. })), "{outcome:?}");
    }

    #[test]
    fn two_files_load_into_one_store_with_one_report_each() {
        let handle = spawn(vec![
            fixture("new-user-security.evtx"),
            fixture("Application_no_crc32.evtx"),
        ]);
        let loaded = wait(&handle).expect("load");
        assert_eq!(loaded.reports.len(), 2);
        assert!(handle.progress().bytes_total > 0);
    }
}
