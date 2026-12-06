//! The worker against in-process parsing, and what the host does when the worker misbehaves.
//! A worker test that cannot find its sample skips locally and fails in CI (`CI` is set).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use nenrin_core::evtx_source::{IngestParams, SourceError, ingest_to_vec};
use nenrin_core::hash::fingerprint_file;
use nenrin_core::host::{HostConfig, ParserMode, parse_source};
use nenrin_core::load::{LoadError, load_evtx_with};
use nenrin_core::model::{Event, IssueCode, SourceStatus};

const FIXTURES: [&str; 3] = [
    "new-user-security.evtx",
    "Application_no_crc32.evtx",
    "out-of-range-time.evtx",
];
const BAD_CHUNK: &str = "sample_with_a_bad_chunk_magic.evtx";
const BIG: &str = "security_big_sample.evtx";

fn sample(name: &str) -> Option<PathBuf> {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests");
    for dir in ["fixtures/evtx", "samples"] {
        let path = tests.join(dir).join(name);
        if path.is_file() {
            return Some(path);
        }
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "sample {name} missing in CI; run scripts/fetch-samples.sh"
    );
    eprintln!("SKIPPED: sample {name} not found; run scripts/fetch-samples.sh");
    None
}

fn config() -> HostConfig {
    HostConfig {
        worker_path: Some(PathBuf::from(env!("CARGO_BIN_EXE_nenrin-parser"))),
        ..HostConfig::default()
    }
}

fn via_worker(path: &Path, cfg: &HostConfig) -> (Vec<Event>, nenrin_core::model::SourceReport) {
    let mut events = Vec::new();
    let (report, _) = parse_source(
        cfg,
        path,
        IngestParams::default(),
        &AtomicBool::new(false),
        |e| events.push(e),
        |_| true,
    )
    .expect("worker parse");
    (events, report)
}

fn alive(pid: u32) -> bool {
    #[cfg(target_os = "linux")]
    {
        // A zombie is dead; it only waits for its parent to collect it.
        std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .map(|s| {
                s.rsplit_once(')')
                    .is_some_and(|(_, rest)| !rest.trim_start().starts_with('Z'))
            })
            .unwrap_or(false)
    }
    #[cfg(windows)]
    {
        std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH"])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).contains(&pid.to_string()))
            .unwrap_or(false)
    }
}

fn kill_process(pid: u32) {
    #[cfg(unix)]
    let status = std::process::Command::new("kill")
        .args(["-9", &pid.to_string()])
        .status();
    #[cfg(windows)]
    let status = std::process::Command::new("taskkill")
        .args(["/F", "/PID", &pid.to_string()])
        .status();
    assert!(status.expect("run kill").success(), "kill {pid}");
}

fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn worker_output_equals_in_process_output_for_every_fixture() {
    for name in FIXTURES.into_iter().chain([BAD_CHUNK]) {
        let Some(path) = sample(name) else { continue };
        let (expected_events, expected_report) =
            ingest_to_vec(&path, IngestParams::default()).expect("in-process");
        let (events, report) = via_worker(&path, &config());
        assert_eq!(events, expected_events, "{name}: events");
        assert_eq!(report, expected_report, "{name}: report");
    }
}

#[test]
fn worker_load_equals_in_process_load() {
    let paths: Vec<_> = FIXTURES.iter().filter_map(|n| sample(n)).collect();
    let go = |mode| {
        load_evtx_with(&paths, &AtomicBool::new(false), &|_| {}, mode, &config()).expect("load")
    };
    let (a, b) = (go(ParserMode::InProcess), go(ParserMode::Worker));
    assert_eq!(a.store.len(), b.store.len());
    assert_eq!(a.reports, b.reports);
    assert_eq!(a.fingerprints, b.fingerprints);
    assert_eq!(a.issues, b.issues);
    for id in 0..u32::try_from(a.store.len()).expect("small") {
        let (x, y) = (a.store.row(id).expect("row"), b.store.row(id).expect("row"));
        assert_eq!(
            (
                x.ts_utc_ns(),
                x.event_code(),
                x.provider(),
                x.user(),
                x.message()
            ),
            (
                y.ts_utc_ns(),
                y.event_code(),
                y.provider(),
                y.user(),
                y.message()
            )
        );
        assert_eq!(
            (x.source_ix(), x.chunk_index(), x.event_record_id()),
            (y.source_ix(), y.chunk_index(), y.event_record_id())
        );
    }
}

#[test]
fn killing_the_worker_mid_parse_gives_one_partial_source_and_a_live_host() {
    let Some(big) = sample(BIG) else { return };
    let pid = Arc::new(AtomicU32::new(0));
    let cfg = HostConfig {
        pid_sink: Some(Arc::clone(&pid)),
        ..config()
    };
    let mut seen = 0_u64;
    let (report, fingerprint) = parse_source(
        &cfg,
        &big,
        IngestParams::default(),
        &AtomicBool::new(false),
        |_| {
            seen += 1;
            if seen == 1 {
                // The host stops reading here, so the worker blocks on a full pipe, still
                // parsing, when it is killed.
                kill_process(pid.load(Ordering::SeqCst));
            }
        },
        |_| true,
    )
    .expect("a dead worker is a partial source, not an error");
    assert_eq!(report.status, SourceStatus::Partial);
    assert_eq!(report.issue_counts.get(&IssueCode::WorkerCrashed), Some(&1));
    assert_eq!(report.issue_counts.len(), 1);
    assert_eq!(report.records_ok, seen);
    assert!(seen >= 1);
    assert_eq!(fingerprint, fingerprint_file(&big).expect("hash"));
    assert!(!alive(pid.load(Ordering::SeqCst)));
    // The host is still usable: the next source parses completely.
    let small = sample(FIXTURES[0]).expect("committed");
    let (_, again) = via_worker(&small, &config());
    assert_eq!(again.status, SourceStatus::Complete);
}

#[test]
fn a_missing_worker_binary_is_a_partial_source_with_a_counted_issue() {
    let Some(path) = sample(FIXTURES[0]) else {
        return;
    };
    let cfg = HostConfig {
        worker_path: Some(PathBuf::from("/nonexistent/nenrin-parser")),
        ..HostConfig::default()
    };
    let (events, report) = via_worker(&path, &cfg);
    assert!(events.is_empty());
    assert_eq!(report.status, SourceStatus::Partial);
    assert_eq!(
        report.issue_counts.get(&IssueCode::WorkerNotFound),
        Some(&1)
    );
    assert_eq!(report.records_ok, 0);
}

#[cfg(unix)]
#[test]
fn a_worker_that_exits_at_once_is_a_crash() {
    let Some(path) = sample(FIXTURES[0]) else {
        return;
    };
    let cfg = HostConfig {
        worker_path: Some(PathBuf::from("/bin/true")),
        ..HostConfig::default()
    };
    let (events, report) = via_worker(&path, &cfg);
    assert!(events.is_empty());
    assert_eq!(report.status, SourceStatus::Partial);
    assert_eq!(report.issue_counts.get(&IssueCode::WorkerCrashed), Some(&1));
}

#[cfg(unix)]
#[test]
fn a_worker_that_writes_garbage_is_a_protocol_error() {
    let Some(path) = sample(FIXTURES[0]) else {
        return;
    };
    // `echo` prints its arguments, which are not a Nenrin stream.
    let cfg = HostConfig {
        worker_path: Some(PathBuf::from("/bin/echo")),
        ..HostConfig::default()
    };
    let (events, report) = via_worker(&path, &cfg);
    assert!(events.is_empty());
    assert_eq!(report.status, SourceStatus::Partial);
    assert_eq!(
        report.issue_counts.get(&IssueCode::WorkerProtocol),
        Some(&1)
    );
}

#[cfg(target_os = "linux")]
#[test]
fn a_worker_over_its_memory_cap_is_reported_as_a_memory_limit() {
    // Measured with this file (benchmarks/r1-fix-core.md): at 2 MiB the worker panics before
    // reading (exit 101), at 3 MiB an allocation aborts it, at 4 MiB it parses everything and
    // fails late, from 5 MiB it succeeds. 3 MiB is the middle of the only window that gives
    // the abort. The classification itself is also tested with a scripted abort
    // (`tests/fake_worker.rs`), which does not depend on the allocator.
    let Some(path) = sample(BIG) else {
        return;
    };
    let cfg = HostConfig {
        memory_limit: 3 << 20,
        ..config()
    };
    let (events, report) = via_worker(&path, &cfg);
    // How far it got before the cap stopped it is not the point and varies.
    let _ = events;
    assert_eq!(report.status, SourceStatus::Partial);
    assert_eq!(
        report.issue_counts.get(&IssueCode::WorkerMemoryLimit),
        Some(&1)
    );
    assert!(report.issues[0].message.contains("probably"));
}

#[test]
fn cancel_stops_the_worker_and_leaves_no_process() {
    let Some(big) = sample(BIG) else { return };
    let pid = Arc::new(AtomicU32::new(0));
    let cfg = HostConfig {
        pid_sink: Some(Arc::clone(&pid)),
        ..config()
    };
    let cancel = AtomicBool::new(false);
    let started = Instant::now();
    let result = parse_source(
        &cfg,
        &big,
        IngestParams::default(),
        &cancel,
        |_| cancel.store(true, Ordering::Relaxed),
        |_| true,
    );
    assert!(matches!(result, Err(SourceError::Cancelled)));
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(!alive(pid.load(Ordering::SeqCst)));
}

#[test]
fn a_cancelled_load_is_an_error_not_a_partial_store() {
    let Some(big) = sample(BIG) else { return };
    let cancel = AtomicBool::new(true);
    let result = load_evtx_with(&[&big], &cancel, &|_| {}, ParserMode::Worker, &config());
    assert!(matches!(result, Err(LoadError::Cancelled)));
}

/// Runs only as the child of `worker_dies_with_a_killed_host`: acts as a host that is busy
/// reading a long parse, and prints the worker's pid.
#[test]
#[ignore = "child role of worker_dies_with_a_killed_host"]
fn host_child_role() {
    let (Some(file), Some(worker)) = (
        std::env::var_os("NENRIN_TEST_FILE"),
        std::env::var_os("NENRIN_TEST_WORKER"),
    ) else {
        return;
    };
    let pid = Arc::new(AtomicU32::new(0));
    let cfg = HostConfig {
        worker_path: Some(PathBuf::from(worker)),
        pid_sink: Some(Arc::clone(&pid)),
        ..HostConfig::default()
    };
    let _ = parse_source(
        &cfg,
        Path::new(&file),
        IngestParams::default(),
        &AtomicBool::new(false),
        |_| {
            println!("PID {}", pid.load(Ordering::SeqCst));
            // Stay here, so the worker blocks on a full pipe.
            std::thread::sleep(Duration::from_secs(120));
        },
        |_| true,
    );
}

#[test]
fn worker_dies_with_a_killed_host() {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    let Some(big) = sample(BIG) else { return };
    let mut host = Command::new(std::env::current_exe().expect("test exe"))
        .args(["host_child_role", "--exact", "--ignored", "--nocapture"])
        .env("NENRIN_TEST_FILE", &big)
        .env("NENRIN_TEST_WORKER", env!("CARGO_BIN_EXE_nenrin-parser"))
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn host");
    let stdout = host.stdout.take().expect("pipe");
    let pid: u32 = BufReader::new(stdout)
        .lines()
        .map_while(Result::ok)
        .find_map(|l| l.strip_prefix("PID ").and_then(|p| p.parse().ok()))
        .expect("host printed the worker pid");
    assert!(alive(pid), "the worker runs while its host lives");
    host.kill().expect("kill host");
    host.wait().expect("reap host");
    wait_until("the worker to exit after its host was killed", || {
        !alive(pid)
    });
}

#[test]
fn worker_exits_when_stdin_closes_even_if_it_is_blocked_writing() {
    use std::process::{Command, Stdio};
    let Some(big) = sample(BIG) else { return };
    let mut worker = Command::new(env!("CARGO_BIN_EXE_nenrin-parser"))
        .arg("--memory-limit=2147483648")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn worker");
    {
        let stdin = worker.stdin.as_mut().expect("stdin");
        nenrin_core::ipc::write_header(stdin).expect("header");
        nenrin_core::ipc::write_request(
            stdin,
            &nenrin_core::ipc::Request::ParseSource {
                path: big,
                params: IngestParams::default(),
            },
        )
        .expect("request");
    }
    // Nobody reads stdout, so the worker fills the pipe and blocks writing. Closing stdin
    // is the only signal it gets.
    std::thread::sleep(Duration::from_millis(500));
    drop(worker.stdin.take());
    wait_until("the blocked worker to exit on stdin EOF", || {
        worker.try_wait().expect("wait").is_some()
    });
    drop(worker.stdout.take());
}

#[test]
fn a_worker_without_a_usable_memory_cap_refuses_to_run() {
    use std::process::{Command, Stdio};
    for args in [
        &[][..],
        &["--memory-limit=lots"][..],
        &["--memory-limit="][..],
    ] {
        let status = Command::new(env!("CARGO_BIN_EXE_nenrin-parser"))
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .status()
            .expect("spawn worker");
        // 3 is the "memory cap cannot be applied" exit status.
        assert_eq!(status.code(), Some(3), "{args:?}");
    }
}

/// Linux only: the worker sets `PR_SET_NO_NEW_PRIVS` on itself before it reads a request.
/// The flag is read from the real process, after the worker said Hello (so after start-up)
/// and while it waits for its request.
#[cfg(target_os = "linux")]
#[test]
fn the_worker_runs_with_no_new_privileges() {
    use std::process::{Command, Stdio};
    let mut worker = Command::new(env!("CARGO_BIN_EXE_nenrin-parser"))
        .arg("--memory-limit=2147483648")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn worker");
    let mut stdout = worker.stdout.take().expect("stdout");
    nenrin_core::ipc::read_header(&mut stdout).expect("worker header");
    let status = std::fs::read_to_string(format!("/proc/{}/status", worker.id()));
    drop(worker.stdin.take());
    worker.wait().expect("reap worker");
    let status = status.expect("read worker status");
    let flag = status
        .lines()
        .find_map(|l| l.strip_prefix("NoNewPrivs:"))
        .map(str::trim);
    assert_eq!(flag, Some("1"));
}
