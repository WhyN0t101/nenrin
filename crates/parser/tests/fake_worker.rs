//! The host against scripted workers: a shell script replays a prepared byte stream, so each
//! test controls exactly what the "worker" says. Unix only (needs `/bin/sh`).
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use std::time::Duration;

use nenrin_core::evtx_source::{IngestParams, IngestTick};
use nenrin_core::host::{HostConfig, parse_source};
use nenrin_core::ipc::{Response, write_header, write_response};
use nenrin_core::model::{IssueCode, PARSER_VERSION, SourceReport, SourceStatus};

/// Tests run one at a time: a script written while another thread is between `fork` and
/// `exec` can be refused with "text file busy", which would look like a missing worker.
fn serial() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A scratch folder per test, under Cargo's per-target temp folder.
fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("fake-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch folder");
    dir
}

fn hello(parser_version: u32) -> Response {
    Response::Hello {
        parser_version,
        worker_version: "fake".into(),
    }
}

fn progress() -> Response {
    Response::Progress(IngestTick {
        bytes_done: 0,
        issues: 0,
    })
}

fn stream(responses: &[Response]) -> Vec<u8> {
    let mut bytes = Vec::new();
    write_header(&mut bytes).expect("header");
    for r in responses {
        write_response(&mut bytes, r).expect("frame");
    }
    bytes
}

/// A worker that prints `bytes`, then waits `then` (a shell command such as `sleep 60`).
fn script(dir: &Path, bytes: &[u8], then: &str) -> PathBuf {
    std::fs::write(dir.join("stream.bin"), bytes).expect("stream");
    let path = dir.join("worker.sh");
    let body = format!(
        "#!/bin/sh\ncat '{}'\n{then}\n",
        dir.join("stream.bin").display()
    );
    std::fs::write(&path, body).expect("script");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    path
}

/// A worker that prints each part, then waits `pause` seconds before the next one.
fn script_parts(dir: &Path, parts: &[Vec<u8>], pause: &str) -> PathBuf {
    let mut body = String::from("#!/bin/sh\n");
    for (i, part) in parts.iter().enumerate() {
        let file = dir.join(format!("part{i}.bin"));
        std::fs::write(&file, part).expect("part");
        body.push_str(&format!("cat '{}'\nsleep {pause}\n", file.display()));
    }
    let path = dir.join("worker.sh");
    std::fs::write(&path, body).expect("script");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    path
}

/// A real file for the host to fingerprint when the fake worker never says `Started`.
fn input(dir: &Path) -> PathBuf {
    let path = dir.join("input.evtx");
    std::fs::write(&path, b"not evtx").expect("input");
    path
}

/// Runs `parse_source` on a thread and fails the test when it does not return in time.
fn parse_within(cfg: HostConfig, path: PathBuf, limit: Duration) -> SourceReport {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let result = parse_source(
            &cfg,
            &path,
            IngestParams::default(),
            &AtomicBool::new(false),
            |_| {},
            |_| true,
        );
        let _ = tx.send(result);
    });
    let result = rx.recv_timeout(limit).expect("the host returned in time");
    result.expect("a partial report").0
}

fn config(worker: PathBuf) -> HostConfig {
    HostConfig {
        worker_path: Some(worker),
        ..HostConfig::default()
    }
}

#[test]
fn a_worker_that_breaks_protocol_and_then_floods_cannot_wedge_the_host() {
    let _serial = serial();
    let dir = scratch("flood");
    // Hello, one frame that is not allowed while parsing, then far more frames than the
    // host's channel holds (64 slots), so its reader thread blocks on a full channel.
    let mut frames = vec![hello(PARSER_VERSION), Response::RawXmlOk(String::new())];
    frames.extend((0..400).map(|_| progress()));
    let worker = script(&dir, &stream(&frames), "exec sleep 60");
    let report = parse_within(config(worker), input(&dir), Duration::from_secs(10));
    assert_eq!(report.status, SourceStatus::Partial);
    assert_eq!(
        report.issue_counts.get(&IssueCode::WorkerProtocol),
        Some(&1)
    );
}

#[test]
fn a_hello_with_another_parser_version_is_a_protocol_error() {
    let _serial = serial();
    let dir = scratch("version");
    let worker = script(&dir, &stream(&[hello(PARSER_VERSION + 1)]), "exec sleep 60");
    let report = parse_within(config(worker), input(&dir), Duration::from_secs(10));
    assert_eq!(report.status, SourceStatus::Partial);
    assert_eq!(
        report.issue_counts.get(&IssueCode::WorkerProtocol),
        Some(&1)
    );
    assert!(report.issues[0].message.contains("another parser version"));
}

const SHORT: Duration = Duration::from_millis(400);

#[test]
fn a_worker_that_never_says_hello_is_timed_out() {
    let _serial = serial();
    let dir = scratch("no-hello");
    let worker = script(&dir, &[], "exec sleep 60");
    let cfg = HostConfig {
        hello_timeout: SHORT,
        ..config(worker)
    };
    let report = parse_within(cfg, input(&dir), Duration::from_secs(10));
    assert_eq!(report.status, SourceStatus::Partial);
    assert_eq!(
        report.issue_counts.get(&IssueCode::WorkerTimedOut),
        Some(&1)
    );
}

#[test]
fn a_worker_that_goes_silent_after_hello_is_timed_out() {
    let _serial = serial();
    let dir = scratch("silent");
    let worker = script(&dir, &stream(&[hello(PARSER_VERSION)]), "exec sleep 60");
    let cfg = HostConfig {
        silence_timeout: SHORT,
        ..config(worker)
    };
    let report = parse_within(cfg, input(&dir), Duration::from_secs(10));
    assert_eq!(
        report.issue_counts.get(&IssueCode::WorkerTimedOut),
        Some(&1)
    );
}

#[test]
fn the_silence_limit_counts_from_the_last_message_not_from_the_start() {
    let _serial = serial();
    let dir = scratch("slow-but-alive");
    // Hello, then a progress frame every 0.5 s for 2 s (longer than the 1.2 s limit in
    // total), then a protocol violation that ends the run at once.
    let mut parts = vec![stream(&[hello(PARSER_VERSION)])];
    parts.extend((0..4).map(|_| {
        let mut b = Vec::new();
        write_response(&mut b, &progress()).expect("frame");
        b
    }));
    let mut bad = Vec::new();
    write_response(&mut bad, &Response::RawXmlOk(String::new())).expect("frame");
    parts.push(bad);
    let worker = script_parts(&dir, &parts, "0.5");
    let cfg = HostConfig {
        silence_timeout: Duration::from_millis(1200),
        ..config(worker)
    };
    let report = parse_within(cfg, input(&dir), Duration::from_secs(10));
    assert_eq!(
        report.issue_counts.get(&IssueCode::WorkerProtocol),
        Some(&1)
    );
}

#[test]
fn a_descendant_that_holds_the_pipe_open_cannot_keep_the_host_waiting() {
    let _serial = serial();
    let dir = scratch("grandchild");
    // `sleep` is a child of the script, not the script itself: killing the worker leaves it
    // holding the worker's stdout for 20 s.
    let worker = script(&dir, &stream(&[hello(PARSER_VERSION)]), "sleep 20");
    let cfg = HostConfig {
        silence_timeout: SHORT,
        ..config(worker)
    };
    let report = parse_within(cfg, input(&dir), Duration::from_secs(10));
    assert_eq!(
        report.issue_counts.get(&IssueCode::WorkerTimedOut),
        Some(&1)
    );
}

#[test]
fn an_abort_is_a_memory_limit_whose_detail_says_it_is_inferred() {
    let _serial = serial();
    let dir = scratch("abort");
    // SIGABRT is what a failed allocation under the cap does to the Rust worker.
    let worker = script(&dir, &stream(&[hello(PARSER_VERSION)]), "kill -ABRT $$");
    let report = parse_within(config(worker), input(&dir), Duration::from_secs(10));
    assert_eq!(
        report.issue_counts.get(&IssueCode::WorkerMemoryLimit),
        Some(&1)
    );
    assert!(report.issues[0].message.contains("probably"));
    assert!(report.issues[0].message.contains("signal 6"));
}
