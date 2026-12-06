//! Host side of the parser worker (ADR-009): the UI process never parses untrusted bytes.
//!
//! One worker process per request (one source, or one Raw XML read). The worker is a separate
//! program, `nenrin-parser`, found next to the running executable. Its output is read on a
//! thread and handed over in batches, so the calling thread can poll the cancel flag while the
//! worker is busy. A worker that dies, is killed by its memory cap, or sends bytes that do not
//! parse as protocol turns one source into a partial source with one counted issue; it is
//! never restarted (quarantine). Dropping a [`Worker`] kills it.

pub mod limits;

use std::cell::Cell;
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::time::{Duration, Instant};

use crate::evtx_source::{IngestParams, IngestTick, MAX_MESSAGE_CHARS, SourceError};
use crate::hash::{Fingerprint, fingerprint_file_until};
use crate::ipc::{self, IpcError, Request, Response, SourceCheck};
use crate::model::{
    Event, IssueCode, IssueSeverity, Locator, PARSER_VERSION, RecordIssue, SourceReport,
    SourceStatus,
};
use crate::raw_xml::RawXmlError;

pub use limits::DEFAULT_MEMORY_LIMIT;

/// How a load or Raw XML read gets its bytes parsed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParserMode {
    /// In the `nenrin-parser` worker process. The app uses only this.
    Worker,
    /// In the calling process. Exists so core tests can compare against the worker.
    InProcess,
}

/// Where the worker is and how much memory it may use.
#[derive(Debug, Clone)]
pub struct HostConfig {
    /// The worker program; `None` means next to the running executable.
    pub worker_path: Option<PathBuf>,
    pub memory_limit: u64,
    /// How long a started worker may take to say `Hello`.
    pub hello_timeout: Duration,
    /// How long a worker may say nothing during a request before it is killed. It covers the
    /// worker's hashing of the whole input, which sends nothing until it is done.
    pub silence_timeout: Duration,
    /// Receives the process id of each worker started; for tests that kill or watch it.
    pub pid_sink: Option<std::sync::Arc<std::sync::atomic::AtomicU32>>,
}

impl Default for HostConfig {
    fn default() -> Self {
        Self {
            worker_path: None,
            memory_limit: DEFAULT_MEMORY_LIMIT,
            hello_timeout: HELLO_TIMEOUT,
            silence_timeout: SILENCE_TIMEOUT,
            pid_sink: None,
        }
    }
}

/// `nenrin-parser` beside the running executable.
pub fn default_worker_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let name = format!("nenrin-parser{}", std::env::consts::EXE_SUFFIX);
    Some(exe.parent()?.join(name))
}

/// Why a worker could not deliver; becomes an [`IssueCode`] and a sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkerFailure {
    pub code: IssueCode,
    pub detail: String,
}

impl WorkerFailure {
    fn new(code: IssueCode, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: detail.into(),
        }
    }

    fn message(&self) -> String {
        format!("{} ({})", self.code, self.detail)
    }
}

enum Msg {
    Batch(Vec<Response>),
    /// The stream ended; `None` is a clean end between frames.
    End(Option<IpcError>),
}

/// Events per hand-over; any other message ends the batch at once.
const BATCH: usize = 256;
const POLL: Duration = Duration::from_millis(50);
/// A worker starts and says `Hello` in milliseconds; 10 s leaves room for a loaded machine.
pub const HELLO_TIMEOUT: Duration = Duration::from_secs(10);
/// Longest legitimate silence: the worker hashes the whole input before `Started`, then sends
/// something at least once per chunk. Measured on the 30 MB sample (hash included): 22 ms
/// at most between two messages (`benchmarks/r1-fix-core.md`). 60 s is about 2,700 times that
/// and covers hashing tens of GB at the measured rate.
pub const SILENCE_TIMEOUT: Duration = Duration::from_secs(60);
/// How long a worker may take to stop after `Cancel` before it is killed.
const CANCEL_GRACE: Duration = Duration::from_secs(2);

/// One running worker process and its limits.
struct Worker {
    child: Child,
    stdin: Option<ChildStdin>,
    rx: Receiver<Msg>,
    #[cfg(windows)]
    _job: limits::Job,
}

impl Worker {
    fn spawn(cfg: &HostConfig) -> Result<Self, WorkerFailure> {
        let not_found = |detail: String| WorkerFailure::new(IssueCode::WorkerNotFound, detail);
        let path = cfg
            .worker_path
            .clone()
            .or_else(default_worker_path)
            .ok_or_else(|| not_found("cannot locate the running program".into()))?;
        #[cfg(windows)]
        let job = limits::Job::new(cfg.memory_limit)
            .map_err(|e| not_found(format!("cannot create the process limit: {e}")))?;
        let mut command = Command::new(&path);
        command
            .arg(format!("--memory-limit={}", cfg.memory_limit))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // No console window for a worker of a GUI program.
            command.creation_flags(0x0800_0000);
        }
        let mut child = command
            .spawn()
            .map_err(|e| not_found(format!("{}: {e}", path.display())))?;
        if let Some(sink) = &cfg.pid_sink {
            sink.store(child.id(), Ordering::SeqCst);
        }
        #[cfg(windows)]
        if let Err(e) = job.assign(&child) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(not_found(format!("cannot limit the parser process: {e}")));
        }
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(not_found("the parser pipes could not be opened".into()));
        };
        let (tx, rx) = sync_channel(64);
        // Never joined, see `Drop`.
        std::thread::spawn(move || read_loop(BufReader::with_capacity(1 << 18, stdout), &tx));
        Ok(Self {
            child,
            stdin: Some(stdin),
            rx,
            #[cfg(windows)]
            _job: job,
        })
    }

    fn send(&mut self, req: &Request) -> Result<(), IpcError> {
        let stdin = self.stdin.as_mut().ok_or(IpcError::Eof)?;
        ipc::write_header(stdin)?;
        ipc::write_request(stdin, req)?;
        stdin.flush()?;
        Ok(())
    }

    /// Turns the end of the stream into a failure, after the process has been reaped.
    fn diagnose(&mut self, err: Option<IpcError>) -> WorkerFailure {
        match err {
            Some(
                e @ (IpcError::BadMagic
                | IpcError::Version { .. }
                | IpcError::FrameTooLarge { .. }
                | IpcError::EmptyFrame
                | IpcError::UnknownKind(_)
                | IpcError::Malformed(_)),
            ) => {
                let _ = self.child.kill();
                let _ = self.child.wait();
                WorkerFailure::new(IssueCode::WorkerProtocol, e.to_string())
            }
            _ => {
                let status = self.reap();
                classify_exit(status)
            }
        }
    }

    /// Waits briefly for the process to be gone, then kills it.
    fn reap(&mut self) -> Option<ExitStatus> {
        let deadline = Instant::now() + Duration::from_secs(1);
        loop {
            match self.child.try_wait() {
                Ok(Some(status)) => return Some(status),
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(5))
                }
                _ => break,
            }
        }
        let _ = self.child.kill();
        self.child.wait().ok()
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stdin = None;
        let _ = self.child.kill();
        let _ = self.child.wait();
        // The reader may be blocked sending into a full channel; with the receiver gone its
        // send fails and it returns.
        drop(std::mem::replace(&mut self.rx, sync_channel(0).1));
        // The reader is not joined: a descendant of a hostile worker may hold the pipe open,
        // and the reader would then block in `read` for as long as it likes. With the
        // receiver gone it ends at its next `send` or at end of file.
    }
}

fn read_loop(mut r: BufReader<std::process::ChildStdout>, tx: &SyncSender<Msg>) {
    let end = |err: IpcError| (!matches!(err, IpcError::Eof)).then_some(err);
    if let Err(e) = ipc::read_header(&mut r) {
        let _ = tx.send(Msg::End(end(e)));
        return;
    }
    let mut batch = Vec::new();
    loop {
        match ipc::read_response(&mut r) {
            Ok(resp) => {
                let is_event = matches!(resp, Response::Event(_));
                batch.push(resp);
                if (!is_event || batch.len() >= BATCH)
                    && tx.send(Msg::Batch(std::mem::take(&mut batch))).is_err()
                {
                    return;
                }
            }
            Err(e) => {
                if !batch.is_empty() && tx.send(Msg::Batch(batch)).is_err() {
                    return;
                }
                let _ = tx.send(Msg::End(end(e)));
                return;
            }
        }
    }
}

fn classify_exit(status: Option<ExitStatus>) -> WorkerFailure {
    let Some(status) = status else {
        return WorkerFailure::new(IssueCode::WorkerCrashed, "the process could not be reaped");
    };
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        // A failed allocation under the cap aborts the Rust worker with SIGABRT.
        if status.signal() == Some(6) {
            return WorkerFailure::new(
                IssueCode::WorkerMemoryLimit,
                "the process aborted (signal 6); probably an allocation failed at its memory limit, but any other abort looks the same",
            );
        }
    }
    #[cfg(windows)]
    {
        // Abort (fast fail), no memory and commitment limit: how a Job Object cap shows.
        if matches!(
            status.code().map(|c| c as u32),
            Some(0xC000_0409 | 0xC000_0017 | 0xC000_012D)
        ) {
            return WorkerFailure::new(
                IssueCode::WorkerMemoryLimit,
                format!("the process ended with {status}, the way it does at its memory limit"),
            );
        }
    }
    WorkerFailure::new(
        IssueCode::WorkerCrashed,
        format!("the process ended: {status}"),
    )
}

enum Step {
    Continue,
    Stop,
}

enum RunEnd {
    /// The handler took a final response.
    Stopped,
    Cancelled,
    Failed(WorkerFailure),
}

/// Runs one request in a fresh worker, feeding every response to `handle`.
fn run(
    cfg: &HostConfig,
    req: &Request,
    cancelled: &dyn Fn() -> bool,
    mut handle: impl FnMut(Response) -> Result<Step, WorkerFailure>,
) -> RunEnd {
    let mut worker = match Worker::spawn(cfg) {
        Ok(w) => w,
        Err(f) => return RunEnd::Failed(f),
    };
    // A write error means the worker is already gone, and what it printed before that is
    // still in the pipe: the read loop below turns it into the failure, as for a cancel.
    let _ = worker.send(req);
    let mut said_hello = false;
    let mut cancel_sent: Option<Instant> = None;
    let mut last_heard = Instant::now();
    loop {
        let msg = worker.rx.recv_timeout(POLL);
        match msg {
            Ok(Msg::Batch(batch)) => {
                for resp in batch {
                    if !said_hello {
                        said_hello = true;
                        match resp {
                            Response::Hello { parser_version, .. }
                                if parser_version == PARSER_VERSION => {}
                            other => {
                                let _ = worker.child.kill();
                                return RunEnd::Failed(WorkerFailure::new(
                                    IssueCode::WorkerProtocol,
                                    format!("unexpected first message: {}", describe(&other)),
                                ));
                            }
                        }
                        continue;
                    }
                    match handle(resp) {
                        Ok(Step::Continue) => {}
                        Ok(Step::Stop) => return RunEnd::Stopped,
                        Err(f) => {
                            let _ = worker.child.kill();
                            return RunEnd::Failed(f);
                        }
                    }
                }
                // A slow handler is not the worker's silence.
                last_heard = Instant::now();
            }
            Ok(Msg::End(err)) => {
                return if cancel_sent.is_some() {
                    RunEnd::Cancelled
                } else {
                    RunEnd::Failed(worker.diagnose(err))
                };
            }
            Err(RecvTimeoutError::Timeout) => {
                let (limit, what) = if said_hello {
                    (cfg.silence_timeout, "no message")
                } else {
                    (cfg.hello_timeout, "no hello")
                };
                if cancel_sent.is_none() && last_heard.elapsed() > limit {
                    let _ = worker.child.kill();
                    return RunEnd::Failed(WorkerFailure::new(
                        IssueCode::WorkerTimedOut,
                        format!("{what} for {} s", limit.as_secs_f32()),
                    ));
                }
            }
            Err(RecvTimeoutError::Disconnected) => {
                return RunEnd::Failed(worker.diagnose(None));
            }
        }
        if cancelled() {
            match cancel_sent {
                None => {
                    // A write error means the worker is already gone; the next read says so.
                    let _ = worker.send_cancel();
                    cancel_sent = Some(Instant::now());
                }
                Some(at) if at.elapsed() > CANCEL_GRACE => return RunEnd::Cancelled,
                Some(_) => {}
            }
        }
    }
}

impl Worker {
    fn send_cancel(&mut self) -> Result<(), IpcError> {
        let stdin = self.stdin.as_mut().ok_or(IpcError::Eof)?;
        ipc::write_request(stdin, &Request::Cancel)?;
        stdin.flush()?;
        Ok(())
    }
}

fn describe(r: &Response) -> &'static str {
    match r {
        Response::Hello { .. } => "hello with another parser version",
        Response::Started(_) => "started",
        Response::Event(_) => "event",
        Response::Progress(_) => "progress",
        Response::Done { .. } => "done",
        Response::SourceFailed(_) => "source failed",
        Response::RawXmlOk(_) => "xml",
        Response::RawXmlFailed(_) => "xml failed",
    }
}

/// Parses `path` in a worker and streams its events to `sink`, like
/// [`crate::evtx_source::ingest_path_fingerprinted`]. `tick` returning `false`, or `cancel`
/// being set, stops the worker. A worker failure is not an `Err`: it yields a partial report
/// holding the events received so far and one counted issue.
pub fn parse_source(
    cfg: &HostConfig,
    path: &Path,
    params: IngestParams,
    cancel: &AtomicBool,
    mut sink: impl FnMut(Event),
    mut tick: impl FnMut(IngestTick) -> bool,
) -> Result<(SourceReport, Fingerprint), SourceError> {
    let stopped = Cell::new(false);
    let started: Cell<Option<Fingerprint>> = Cell::new(None);
    let events = Cell::new(0_u64);
    let mut outcome: Option<Result<(SourceReport, Fingerprint), SourceError>> = None;
    let request = Request::ParseSource {
        path: path.to_path_buf(),
        params,
    };
    let end = run(
        cfg,
        &request,
        &|| cancel.load(Ordering::Relaxed) || stopped.get(),
        |resp| {
            match resp {
                Response::Started(fp) => started.set(Some(fp)),
                Response::Event(mut event) => {
                    events.set(events.get() + 1);
                    clamp_event(&mut event);
                    sink(*event);
                }
                Response::Progress(t) => {
                    if !tick(t) {
                        stopped.set(true);
                    }
                }
                Response::Done {
                    report,
                    fingerprint,
                } => {
                    let mut report = *report;
                    for issue in &mut report.issues {
                        clamp(&mut issue.message);
                    }
                    outcome = Some(Ok((report, fingerprint)));
                    return Ok(Step::Stop);
                }
                Response::SourceFailed(e) => {
                    outcome = Some(Err(e));
                    return Ok(Step::Stop);
                }
                other => {
                    return Err(WorkerFailure::new(
                        IssueCode::WorkerProtocol,
                        format!("unexpected message while parsing: {}", describe(&other)),
                    ));
                }
            }
            Ok(Step::Continue)
        },
    );
    match end {
        RunEnd::Stopped => outcome.unwrap_or(Err(SourceError::Cancelled)),
        RunEnd::Cancelled => Err(SourceError::Cancelled),
        RunEnd::Failed(failure) => partial(path, started.take(), events.get(), &failure, cancel),
    }
}

/// Longest string the host keeps from the worker: the longest message the parser builds
/// ([`MAX_MESSAGE_CHARS`] and its ellipsis). A frame may carry 16 MiB per string, so the host
/// does not trust the worker to have cut.
const MAX_WORKER_CHARS: usize = MAX_MESSAGE_CHARS + 1;

fn clamp(s: &mut String) {
    if let Some((cut, _)) = s.char_indices().nth(MAX_WORKER_CHARS) {
        s.truncate(cut);
    }
}

fn clamp_event(event: &mut Event) {
    let fields = [
        &mut event.provider,
        &mut event.channel,
        &mut event.host,
        &mut event.user,
        &mut event.domain,
    ];
    for text in fields.into_iter().flatten() {
        clamp(text);
    }
    clamp(&mut event.message);
}

/// One partial source for a worker that failed: what arrived stays, the failure is counted.
///
/// Hashing is not parsing, so the host may fingerprint the file when the worker died before it
/// could say. That pass stops on `cancel`, reads no more than the file's size at the start, and
/// when the file cannot be read any more the source keeps the worker's failure and gets an
/// empty fingerprint (size 0, hash all zeros) instead of failing the whole load.
fn partial(
    path: &Path,
    started: Option<Fingerprint>,
    events: u64,
    failure: &WorkerFailure,
    cancel: &AtomicBool,
) -> Result<(SourceReport, Fingerprint), SourceError> {
    let mut failure = failure.clone();
    let fingerprint = match started {
        Some(fp) => fp,
        None => match fingerprint_file_until(path, cancel) {
            Ok(Some(fp)) => fp,
            Ok(None) => return Err(SourceError::Cancelled),
            Err(e) => {
                failure.detail = format!("{}; the file could not be read: {e}", failure.detail);
                Fingerprint {
                    size: 0,
                    mtime: None,
                    sha256: [0; 32],
                }
            }
        },
    };
    let mut issue_counts = std::collections::BTreeMap::new();
    issue_counts.insert(failure.code, 1);
    let report = SourceReport {
        source_id: fingerprint.source_id(),
        source_bytes: fingerprint.size,
        records_ok: events,
        records_skipped: 0,
        chunks_ok: 0,
        chunks_skipped: 0,
        chunks_empty: 0,
        issues: vec![RecordIssue {
            severity: IssueSeverity::Fatal,
            code: failure.code,
            chunk_index: None,
            event_record_id: None,
            message: failure.message(),
        }],
        issue_counts,
        status: SourceStatus::Partial,
    };
    Ok((report, fingerprint))
}

/// XML of one record, produced by a worker. A failure of the worker is
/// [`RawXmlError::Worker`].
pub fn raw_xml(
    cfg: &HostConfig,
    path: &Path,
    locator: &Locator,
    recorded: &Fingerprint,
    check: SourceCheck,
) -> Result<String, RawXmlError> {
    let mut outcome: Option<Result<String, RawXmlError>> = None;
    let request = Request::RawXml {
        path: path.to_path_buf(),
        locator: *locator,
        recorded: recorded.clone(),
        check,
    };
    let end = run(cfg, &request, &|| false, |resp| {
        match resp {
            Response::RawXmlOk(xml) => outcome = Some(Ok(xml)),
            Response::RawXmlFailed(e) => outcome = Some(Err(e)),
            other => {
                return Err(WorkerFailure::new(
                    IssueCode::WorkerProtocol,
                    format!("unexpected message for Raw XML: {}", describe(&other)),
                ));
            }
        }
        Ok(Step::Stop)
    });
    let worker = |f: WorkerFailure| RawXmlError::Worker {
        code: f.code,
        detail: f.detail,
    };
    match end {
        RunEnd::Stopped => outcome.unwrap_or_else(|| {
            Err(worker(WorkerFailure::new(
                IssueCode::WorkerProtocol,
                "no answer",
            )))
        }),
        RunEnd::Cancelled => Err(worker(WorkerFailure::new(
            IssueCode::WorkerCrashed,
            "cancelled",
        ))),
        RunEnd::Failed(f) => Err(worker(f)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failure() -> WorkerFailure {
        WorkerFailure::new(IssueCode::WorkerCrashed, "test")
    }

    #[test]
    fn clamping_keeps_what_the_parser_may_send_and_cuts_the_rest() {
        // The parser builds at most MAX_MESSAGE_CHARS characters and an ellipsis.
        let mut ok = "é".repeat(256) + "…";
        let before = ok.clone();
        clamp(&mut ok);
        assert_eq!(ok, before);
        let mut long = "é".repeat(100_000);
        clamp(&mut long);
        assert_eq!(long.chars().count(), 257);
    }

    #[test]
    fn a_cancelled_fallback_hash_is_a_cancel_not_a_report() {
        let file = std::env::temp_dir().join(format!("nenrin-partial-{}", std::process::id()));
        std::fs::write(&file, b"abc").expect("write");
        let result = partial(&file, None, 0, &failure(), &AtomicBool::new(true));
        let _ = std::fs::remove_file(&file);
        assert!(matches!(result, Err(SourceError::Cancelled)));
    }

    #[test]
    fn a_file_that_is_gone_keeps_the_worker_failure_as_a_partial_source() {
        let gone = std::env::temp_dir().join(format!("nenrin-gone-{}", std::process::id()));
        let (report, fingerprint) =
            partial(&gone, None, 7, &failure(), &AtomicBool::new(false)).expect("a partial source");
        assert_eq!(report.status, SourceStatus::Partial);
        assert_eq!(report.records_ok, 7);
        assert_eq!(report.issue_counts.get(&IssueCode::WorkerCrashed), Some(&1));
        assert_eq!(fingerprint.size, 0);
        assert!(report.issues[0].message.contains("could not be read"));
    }
}
