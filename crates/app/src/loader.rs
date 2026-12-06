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

use nenrin_core::{
    host::{HostConfig, ParserMode},
    load::{LoadError, Loaded, Progress, load_evtx_with},
    model::SourceStatus,
};

use crate::data::Dataset;

/// How a load ended.
#[derive(Debug)]
pub enum Finished {
    /// Built on the loader thread, so the UI thread only swaps it in.
    Loaded(Arc<Dataset>),
    /// The loader returned an error; `LoadError::Cancelled` is the user's own cancel.
    Failed(LoadError),
    /// Every file was unreadable as EVTX, so nothing was loaded; the text says why. The caller
    /// keeps what is on screen (audit 5 item 3).
    Rejected(String),
    /// The loader thread ended without a result, which means it panicked.
    Died,
}

/// A running load. Poll [`LoadHandle::try_finish`]; dropping the handle cancels the load, so a
/// closed window does not leave the thread parsing (T13).
pub struct LoadHandle {
    cancel: Arc<AtomicBool>,
    progress: Arc<Mutex<Progress>>,
    result: mpsc::Receiver<Result<Result<Arc<Dataset>, String>, LoadError>>,
}

impl LoadHandle {
    /// Asks the loader to stop at the next chunk.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// Latest progress snapshot; poison from a panicked loader is recovered.
    pub fn progress(&self) -> Progress {
        *self.progress.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `Some` once the load ended, whatever the outcome.
    pub fn try_finish(&self) -> Option<Finished> {
        match self.result.try_recv() {
            Ok(Ok(Ok(data))) => Some(Finished::Loaded(data)),
            Ok(Ok(Err(reason))) => Some(Finished::Rejected(reason)),
            Ok(Err(error)) => Some(Finished::Failed(error)),
            Err(mpsc::TryRecvError::Empty) => None,
            // A sender dropped without sending: the thread panicked. Say so instead of
            // passing it off as a cancel.
            Err(mpsc::TryRecvError::Disconnected) => Some(Finished::Died),
        }
    }
}

impl Drop for LoadHandle {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// Why a load that produced no rows must not replace the current view: a file that is not
/// EVTX comes back as `Ok` with a failed report and an empty store.
fn rejection(loaded: &Loaded, paths: &[PathBuf]) -> Option<String> {
    if !loaded.store.is_empty() {
        return None;
    }
    let ix = loaded
        .reports
        .iter()
        .position(|report| report.status == SourceStatus::Failed)?;
    let name = paths
        .get(ix)
        .map_or_else(String::new, |path| crate::inspector::file_name(path));
    let detail = loaded
        .issues
        .iter()
        .find(|entry| usize::from(entry.source_ix) == ix)
        .map(|entry| format!(": {}", entry.issue.message))
        .unwrap_or_default();
    Some(format!("{name} is not a readable EVTX file{detail}"))
}

/// Where the parser worker is. In unit tests the running program is a test binary somewhere
/// under the target folder, so the worker is looked for in every folder above it, where Cargo
/// puts `nenrin-parser` (build it first: `cargo build -p nenrin-parser`).
pub fn host_config() -> HostConfig {
    #[cfg(not(test))]
    return HostConfig::default();
    #[cfg(test)]
    {
        let name = format!("nenrin-parser{}", std::env::consts::EXE_SUFFIX);
        let worker = std::env::current_exe().ok().and_then(|exe| {
            exe.ancestors()
                .skip(1)
                .map(|dir| dir.join(&name))
                .find(|candidate| candidate.is_file())
        });
        HostConfig {
            worker_path: worker,
            ..HostConfig::default()
        }
    }
}

/// Starts a load of `paths` on a background thread. The app never parses evidence in its own
/// process: every file goes through the worker (ADR-009).
pub fn spawn(paths: Vec<PathBuf>) -> LoadHandle {
    spawn_using(paths, host_config())
}

/// [`spawn`] with an explicit worker setup.
fn spawn_using(paths: Vec<PathBuf>, config: HostConfig) -> LoadHandle {
    spawn_with(paths, move |paths, cancel, progress| {
        load_evtx_with(paths, cancel, progress, ParserMode::Worker, &config)
    })
}

/// Testable spawn: `work` runs on the thread and its result is sent back.
fn spawn_with(
    paths: Vec<PathBuf>,
    work: impl FnOnce(&[PathBuf], &AtomicBool, &(dyn Fn(Progress) + Sync)) -> Result<Loaded, LoadError>
    + Send
    + 'static,
) -> LoadHandle {
    let cancel = Arc::new(AtomicBool::new(false));
    let progress = Arc::new(Mutex::new(Progress::default()));
    let (tx, result) = mpsc::channel();
    let (worker_cancel, worker_progress) = (cancel.clone(), progress.clone());
    thread::spawn(move || {
        let outcome = work(&paths, &worker_cancel, &|p| {
            *worker_progress
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = p;
        })
        .map(|loaded| match rejection(&loaded, &paths) {
            Some(reason) => Err(reason),
            None => Ok(Dataset::first(loaded, paths, &worker_cancel).map(Arc::new)),
        })
        // A cancel during the first scan ends the load like a cancel during the parse.
        .and_then(|checked| match checked {
            Ok(Some(data)) => Ok(Ok(data)),
            Ok(None) => Err(LoadError::Cancelled),
            Err(reason) => Ok(Err(reason)),
        });
        // The receiver is gone when the window closed; nothing left to tell.
        let _ = tx.send(outcome);
    });
    LoadHandle {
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

    fn wait(handle: &LoadHandle) -> Finished {
        for _ in 0..600 {
            if let Some(result) = handle.try_finish() {
                return result;
            }
            thread::sleep(Duration::from_millis(50));
        }
        panic!("load did not finish in 30 s");
    }

    fn loaded(finished: Finished) -> Arc<Dataset> {
        match finished {
            Finished::Loaded(data) => data,
            other => panic!("expected a loaded store, got {other:?}"),
        }
    }

    #[test]
    fn a_panic_in_the_loader_is_reported_as_died_not_as_a_cancel() {
        // Audit 5 finding 4: a crash must not look like the user's cancel.
        let handle = spawn_with(vec![], |_, _, _| panic!("loader bug"));
        assert!(matches!(wait(&handle), Finished::Died));
    }

    #[test]
    fn dropping_the_handle_cancels_the_running_load() {
        // T13: a closed window drops the handle; the loader must see the cancel flag.
        let (seen_tx, seen) = mpsc::channel();
        let handle = spawn_with(vec![], move |_, cancel, _| {
            while !cancel.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_millis(5));
            }
            let _ = seen_tx.send(());
            Err(LoadError::Cancelled)
        });
        drop(handle);
        assert!(seen.recv_timeout(Duration::from_secs(10)).is_ok());
    }

    #[test]
    fn a_file_that_is_not_evtx_is_rejected_so_the_view_stays() {
        // Audit 5 item 3: the examiner's table must survive a mistaken open.
        let junk = std::env::temp_dir().join(format!("nenrin-junk-{}.evtx", std::process::id()));
        std::fs::write(&junk, b"not an evtx file").expect("temp file");
        let outcome = wait(&spawn(vec![junk.clone()]));
        let _ = std::fs::remove_file(&junk);
        match outcome {
            Finished::Rejected(reason) => {
                assert!(reason.contains("is not a readable EVTX file"), "{reason}")
            }
            other => panic!("expected a rejection, got {other:?}"),
        }
    }

    #[test]
    fn one_good_file_among_junk_still_loads() {
        let junk = std::env::temp_dir().join(format!("nenrin-mixed-{}.evtx", std::process::id()));
        std::fs::write(&junk, b"junk").expect("temp file");
        let outcome = wait(&spawn(vec![
            junk.clone(),
            fixture("new-user-security.evtx"),
        ]));
        let _ = std::fs::remove_file(&junk);
        assert!(matches!(outcome, Finished::Loaded(_)), "{outcome:?}");
    }

    #[test]
    fn a_worker_that_cannot_start_leaves_a_partial_source_with_its_issue_in_words() {
        // Brief B1: a lost worker is a partial source, not a dead window or a failed load.
        let config = HostConfig {
            worker_path: Some(PathBuf::from("/nonexistent/nenrin-parser")),
            ..HostConfig::default()
        };
        let data = loaded(wait(&spawn_using(
            vec![fixture("new-user-security.evtx")],
            config,
        )));
        assert_eq!(data.partial_sources(), 1);
        let issue = &data.loaded.issues.first().expect("one counted issue").issue;
        assert_eq!(
            issue.code.to_string(),
            "the parser program was not found or could not be started; the source was not read"
        );
    }

    #[test]
    fn a_load_ends_with_one_result_and_the_strips_histogram_from_the_same_scan() {
        // Audit 8a F1: a second scan after the load put two 20 MB results in memory at 5M.
        let data = loaded(wait(&spawn(vec![fixture("new-user-security.evtx")])));
        let histogram = data
            .first_histogram()
            .expect("histogram from the first scan");
        assert_eq!(
            histogram.counts.iter().sum::<u64>() + histogram.without_time,
            data.total() as u64
        );
        assert_eq!(data.shown(), data.total());
        assert_eq!(data.filter(), &nenrin_core::filter::Filter::default());
    }

    #[test]
    fn a_cancel_during_the_first_scan_is_a_cancelled_load() {
        let handle = spawn_with(
            vec![fixture("new-user-security.evtx")],
            |paths, cancel, p| {
                let loaded = load_evtx_with(paths, cancel, p, ParserMode::Worker, &host_config())?;
                cancel.store(true, Ordering::Relaxed);
                Ok(loaded)
            },
        );
        assert!(matches!(
            wait(&handle),
            Finished::Failed(LoadError::Cancelled)
        ));
    }

    #[test]
    fn a_cancelled_load_is_a_failure_with_the_cancel_error() {
        let handle = spawn_with(vec![], |_, _, _| Err(LoadError::Cancelled));
        assert!(matches!(
            wait(&handle),
            Finished::Failed(LoadError::Cancelled)
        ));
    }

    #[test]
    fn opening_a_file_leaves_its_hash_size_and_mtime_unchanged() {
        // Hard rule 1 (AGENTS.md): evidence is read-only.
        let path = fixture("new-user-security.evtx");
        let before = fingerprint_file(&path).expect("fixture");
        let loaded = loaded(wait(&spawn(vec![path.clone()])));
        assert!(!loaded.loaded.store.is_empty(), "the fixture holds events");
        let after = fingerprint_file(&path).expect("fixture");
        assert_eq!(before.sha256, after.sha256);
        assert_eq!(before.size, after.size);
        assert_eq!(before.mtime, after.mtime);
    }

    #[test]
    fn a_missing_file_ends_in_an_error_not_a_hang_or_panic() {
        let outcome = wait(&spawn(vec![fixture("does-not-exist.evtx")]));
        assert!(
            matches!(outcome, Finished::Failed(LoadError::Io { .. })),
            "{outcome:?}"
        );
    }

    #[test]
    fn two_files_load_into_one_store_with_one_report_each() {
        let handle = spawn(vec![
            fixture("new-user-security.evtx"),
            fixture("Application_no_crc32.evtx"),
        ]);
        let loaded = loaded(wait(&handle));
        assert_eq!(loaded.loaded.reports.len(), 2);
        assert!(handle.progress().bytes_total > 0);
    }

    /// Measurement harness (P1): load to table-ready `Dataset`, and RSS after open, a second
    /// open and a cancelled open. Run on an idle machine:
    /// `cargo test -p nenrin-app --release perf_ -- --ignored --nocapture --test-threads=1`
    mod perf {
        use std::time::Instant;

        use super::*;

        /// 62,031 events; 17 copies make the 1,054,527-row set.
        const COPIES_FOR_1M: usize = 17;

        fn sample() -> PathBuf {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/samples/security_big_sample.evtx")
        }

        fn rss_mib() -> f64 {
            let status = std::fs::read_to_string("/proc/self/status").expect("proc status");
            let kib: f64 = status
                .lines()
                .find_map(|line| line.strip_prefix("VmRSS:"))
                .and_then(|rest| rest.trim().trim_end_matches("kB").trim().parse().ok())
                .expect("VmRSS line");
            kib / 1024.0
        }

        fn load_average() -> String {
            std::fs::read_to_string("/proc/loadavg")
                .unwrap_or_default()
                .split_whitespace()
                .take(3)
                .collect::<Vec<_>>()
                .join(" ")
        }

        fn poll(handle: &LoadHandle) -> Finished {
            loop {
                if let Some(result) = handle.try_finish() {
                    return result;
                }
                thread::sleep(Duration::from_millis(1));
            }
        }

        fn open(paths: Vec<PathBuf>) -> Arc<Dataset> {
            loaded(poll(&spawn(paths)))
        }

        #[test]
        #[ignore = "measurement; needs tests/samples and an idle machine"]
        fn perf_load_to_dataset() {
            for (name, copies) in [("big sample", 1), ("1M set", COPIES_FOR_1M)] {
                for reading in 1..=3 {
                    let paths = vec![sample(); copies];
                    let start = Instant::now();
                    let data = open(paths);
                    let total = start.elapsed();
                    println!(
                        "{name} #{reading}: rows {} to table-ready dataset {:.0} ms, load avg {}",
                        data.shown(),
                        total.as_secs_f64() * 1e3,
                        load_average()
                    );
                }
            }
        }

        /// Peak resident memory (`VmHWM`, MiB) of process `pid`, if it still exists.
        fn peak_mib(pid: &str) -> Option<f64> {
            let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
            let kib: f64 = status
                .lines()
                .find_map(|line| line.strip_prefix("VmHWM:"))?
                .trim()
                .trim_end_matches("kB")
                .trim()
                .parse()
                .ok()?;
            Some(kib / 1024.0)
        }

        /// A6-07: peak memory of a 5M-row load through the worker. The UI process high-water
        /// mark plus the largest worker high-water mark (sampled while a worker runs) is an
        /// upper bound of the combined peak; workers run one at a time.
        #[test]
        #[ignore = "measurement; needs tests/samples and an idle machine"]
        fn perf_peak_rss_5m_worker() {
            const COPIES_FOR_5M: usize = 81;
            let pid_sink = Arc::new(std::sync::atomic::AtomicU32::new(0));
            let config = HostConfig {
                pid_sink: Some(pid_sink.clone()),
                ..host_config()
            };
            let stop = Arc::new(AtomicBool::new(false));
            let sampler = {
                let (stop, pid_sink) = (stop.clone(), pid_sink.clone());
                thread::spawn(move || {
                    let mut worst: f64 = 0.0;
                    while !stop.load(Ordering::Relaxed) {
                        let pid = pid_sink.load(Ordering::SeqCst);
                        if let Some(mib) = peak_mib(&pid.to_string()) {
                            worst = worst.max(mib);
                        }
                        thread::sleep(Duration::from_millis(2));
                    }
                    worst
                })
            };
            let start = Instant::now();
            let data = loaded(poll(&spawn_using(vec![sample(); COPIES_FOR_5M], config)));
            let seconds = start.elapsed().as_secs_f64();
            stop.store(true, Ordering::Relaxed);
            let worker = sampler.join().expect("sampler");
            let ui = peak_mib("self").expect("own status");
            println!(
                "5M worker load: rows {}, {seconds:.1} s, UI peak {ui:.0} MiB, largest worker peak {worker:.0} MiB, sum {:.0} MiB, load avg {}",
                data.shown(),
                ui + worker,
                load_average()
            );
        }

        #[test]
        #[ignore = "measurement; needs tests/samples and an idle machine"]
        fn perf_rss_open_reopen_cancel() {
            println!("start: {:.0} MiB, load avg {}", rss_mib(), load_average());
            let paths = || vec![sample(); COPIES_FOR_1M];
            let first = open(paths());
            println!("after open: {:.0} MiB", rss_mib());
            // The shell keeps the shown dataset until the new one arrives, then drops it.
            let current = open(paths());
            drop(first);
            println!("after second open: {:.0} MiB", rss_mib());
            let handle = spawn(paths());
            thread::sleep(Duration::from_millis(500));
            handle.cancel();
            assert!(matches!(
                poll(&handle),
                Finished::Failed(LoadError::Cancelled)
            ));
            println!("after cancelled open: {:.0} MiB", rss_mib());
            let mut current = current;
            for round in 3..=6 {
                let next = open(paths());
                drop(std::mem::replace(&mut current, next));
                println!("after open {round}: {:.0} MiB", rss_mib());
            }
            drop(current);
            println!(
                "after close: {:.0} MiB, load avg {}",
                rss_mib(),
                load_average()
            );
        }
    }
}
