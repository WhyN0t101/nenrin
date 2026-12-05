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
    let dir = scratch("flood");
    // Hello, one frame that is not allowed while parsing, then far more frames than the
    // host's channel holds (64 slots), so its reader thread blocks on a full channel.
    let mut frames = vec![hello(PARSER_VERSION), Response::RawXmlOk(String::new())];
    frames.extend((0..400).map(|_| progress()));
    let worker = script(&dir, &stream(&frames), "sleep 60");
    let report = parse_within(config(worker), input(&dir), Duration::from_secs(10));
    assert_eq!(report.status, SourceStatus::Partial);
    assert_eq!(
        report.issue_counts.get(&IssueCode::WorkerProtocol),
        Some(&1)
    );
}

#[test]
fn a_hello_with_another_parser_version_is_a_protocol_error() {
    let dir = scratch("version");
    let worker = script(&dir, &stream(&[hello(PARSER_VERSION + 1)]), "sleep 60");
    let report = parse_within(config(worker), input(&dir), Duration::from_secs(10));
    assert_eq!(report.status, SourceStatus::Partial);
    assert_eq!(
        report.issue_counts.get(&IssueCode::WorkerProtocol),
        Some(&1)
    );
    assert!(report.issues[0].message.contains("another parser version"));
}
