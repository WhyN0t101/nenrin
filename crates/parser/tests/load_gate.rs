//! Load gate (R1 brief, Part A item 6): in-process against worker, on the 62k sample and
//! replicated sets. Linux only (reads /proc). Run on an idle machine, release build:
//! `cargo test -p nenrin-parser --release --test load_gate -- --ignored --nocapture --test-threads=1`

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Instant;

use nenrin_core::host::{HostConfig, ParserMode};
use nenrin_core::load::load_evtx_with;

/// 62,031 events per copy.
const COPIES_1M: usize = 17;
const COPIES_5M: usize = 80;

fn big() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/samples/security_big_sample.evtx")
}

fn proc_kib(pid: &str, key: &str) -> u64 {
    std::fs::read_to_string(format!("/proc/{pid}/status"))
        .ok()
        .and_then(|s| {
            s.lines().find_map(|l| {
                l.strip_prefix(key)?
                    .trim()
                    .trim_end_matches("kB")
                    .trim()
                    .parse()
                    .ok()
            })
        })
        .unwrap_or(0)
}

fn load_average() -> String {
    std::fs::read_to_string("/proc/loadavg")
        .unwrap_or_default()
        .split_whitespace()
        .take(3)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Loads `copies` of the sample; returns seconds, rows, and the largest worker VmHWM seen.
fn run(copies: usize, mode: ParserMode) -> (f64, usize, u64) {
    let pid = Arc::new(AtomicU32::new(0));
    let cfg = HostConfig {
        worker_path: Some(PathBuf::from(env!("CARGO_BIN_EXE_nenrin-parser"))),
        pid_sink: Some(Arc::clone(&pid)),
        ..HostConfig::default()
    };
    let stop = Arc::new(AtomicBool::new(false));
    let sampler = {
        let (pid, stop) = (Arc::clone(&pid), Arc::clone(&stop));
        std::thread::spawn(move || {
            let mut peak = 0;
            while !stop.load(Ordering::Relaxed) {
                let p = pid.load(Ordering::SeqCst);
                if p != 0 {
                    peak = peak.max(proc_kib(&p.to_string(), "VmHWM:"));
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            peak
        })
    };
    let paths = vec![big(); copies];
    let start = Instant::now();
    let loaded =
        load_evtx_with(&paths, &AtomicBool::new(false), &|_| {}, mode, &cfg).expect("load");
    let secs = start.elapsed().as_secs_f64();
    stop.store(true, Ordering::Relaxed);
    let worker_kib = sampler.join().expect("sampler");
    (secs, loaded.store.len(), worker_kib)
}

#[test]
#[ignore = "measurement; needs tests/samples and an idle machine"]
fn load_gate_timing() {
    for (name, copies) in [("62k", 1), ("1M", COPIES_1M)] {
        for mode in [ParserMode::InProcess, ParserMode::Worker] {
            for reading in 1..=3 {
                let (secs, rows, worker_kib) = run(copies, mode);
                println!(
                    "{name} {mode:?} #{reading}: {rows} rows {secs:.2} s, worker peak {} MiB, load avg {}",
                    worker_kib / 1024,
                    load_average()
                );
            }
        }
    }
}

#[test]
#[ignore = "measurement; needs tests/samples, an idle machine and about 1.5 GiB"]
fn load_gate_5m_peak_rss() {
    let (secs, rows, worker_kib) = run(COPIES_5M, ParserMode::Worker);
    println!(
        "5M Worker: {rows} rows {secs:.2} s; UI process peak {} MiB, worker peak {} MiB, sum {} MiB, load avg {}",
        proc_kib("self", "VmHWM:") / 1024,
        worker_kib / 1024,
        (proc_kib("self", "VmHWM:") + worker_kib) / 1024,
        load_average()
    );
}
