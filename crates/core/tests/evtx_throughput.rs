//! Throughput on the 30 MB sample: parse plus the two SHA-256 passes of the evidence guard. Run:
//! `cargo test -p nenrin-core --release --test evtx_throughput -- --ignored --nocapture`

mod common;

use std::time::Instant;

use common::sample;
use nenrin_core::evtx_source::{IngestParams, ingest_path};

/// Peak resident set (`VmHWM`) in KiB; Linux only.
fn peak_rss_kib() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|l| l.starts_with("VmHWM:"))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

/// Process CPU seconds (user + system) from `/proc/self/stat`; Linux only, 100 ticks/s.
/// Wall time is unreliable on a loaded machine; CPU time is not.
fn cpu_seconds() -> Option<f64> {
    let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
    // Fields after the `(comm)` entry; utime and stime are fields 14 and 15 overall.
    let rest = stat.rsplit_once(')')?.1;
    let mut fields = rest.split_whitespace().skip(11);
    let utime: u64 = fields.next()?.parse().ok()?;
    let stime: u64 = fields.next()?.parse().ok()?;
    Some((utime + stime) as f64 / 100.0)
}

#[test]
#[ignore = "throughput measurement; run explicitly in release mode"]
fn security_big_sample_throughput() {
    let Some(path) = sample("security_big_sample.evtx") else {
        return;
    };
    let bytes = std::fs::metadata(&path).expect("metadata").len();
    let hash_started = Instant::now();
    nenrin_core::hash::fingerprint_file(&path).expect("hash");
    println!(
        "one_sha256_pass_seconds={:.3}",
        hash_started.elapsed().as_secs_f64()
    );
    let cpu_before = cpu_seconds();
    let started = Instant::now();
    let mut events = 0_u64;
    let report = ingest_path(&path, IngestParams::default(), |_| events += 1).expect("ingest");
    let secs = started.elapsed().as_secs_f64();
    let mb = bytes as f64 / (1024.0 * 1024.0);
    println!(
        "events={events} skipped={} bytes={bytes} seconds={secs:.3} MiB/s={:.1} events/s={:.0} peak_rss_kib={}",
        report.records_skipped,
        mb / secs,
        events as f64 / secs,
        peak_rss_kib().map_or_else(|| "n/a".into(), |k| k.to_string()),
    );
    if let (Some(a), Some(b)) = (cpu_before, cpu_seconds()) {
        println!(
            "cpu_seconds={:.2} MiB/cpu-s={:.1}",
            b - a,
            mb / (b - a).max(0.01)
        );
    }
    assert_eq!(events, report.records_ok);
}
