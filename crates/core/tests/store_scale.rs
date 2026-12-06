//! Scale benchmarks at 1M and 5M rows. Run on an idle machine:
//! `cargo test -p nenrin-core --release --test store_scale -- --ignored --nocapture`
//!
//! `security_big_sample.evtx` is parsed once; its events are replicated with a distinct
//! `source_ix` per copy and timestamps shifted by one sample span per copy.

mod common;

use std::time::Instant;

use common::sample;
use nenrin_core::evtx_source::{IngestParams, ingest_to_vec};
use std::sync::atomic::AtomicBool;

use nenrin_core::filter::{Filter, SortDir};
use nenrin_core::group::GroupKey;
use nenrin_core::model::Event;
use nenrin_core::store::{Store, StoreBuilder};
use nenrin_core::time::TsStatus;

const READINGS: usize = 3;

/// Peak resident set (`VmHWM`) in MiB; Linux only.
fn peak_rss_mib() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let kib: u64 = status
        .lines()
        .find(|l| l.starts_with("VmHWM:"))?
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()?;
    Some(kib / 1024)
}

fn time_span(events: &[Event]) -> (i64, i64) {
    let known = events.iter().filter(|e| e.ts.status == TsStatus::Ok);
    let (mut lo, mut hi) = (i64::MAX, i64::MIN);
    for e in known {
        lo = lo.min(e.ts.ts_utc_ns);
        hi = hi.max(e.ts.ts_utc_ns);
    }
    (lo, hi)
}

fn replicate(base: &[Event], rows: usize) -> Store {
    let (lo, hi) = time_span(base);
    let span = hi - lo + 1;
    let per_copy: usize = base.iter().map(|e| e.message.len()).sum();
    let mut builder = if std::env::var_os("NO_RESERVE").is_some() {
        StoreBuilder::new()
    } else {
        StoreBuilder::with_capacity(rows, per_copy * rows.div_ceil(base.len())).expect("reserve")
    };
    let mut scratch = base[0].clone();
    for copy in 0..rows.div_ceil(base.len()) {
        for e in base {
            if builder.len() == rows {
                break;
            }
            scratch.clone_from(e);
            if scratch.ts.status == TsStatus::Ok {
                scratch.ts.ts_utc_ns += span * copy as i64;
            }
            scratch.provenance.source_ix = (copy % usize::from(u16::MAX)) as u16;
            builder.push(&scratch).expect("push");
        }
    }
    builder.build()
}

fn bench(label: &str, rows: usize, mut run: impl FnMut() -> usize) {
    let mut ms = Vec::new();
    let mut hits = 0;
    for _ in 0..READINGS {
        let t = Instant::now();
        hits = run();
        ms.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    println!("rows={rows} {label}: hits={hits} ms={ms:.1?}");
}

#[test]
#[ignore = "benchmark; run explicitly in release mode on an idle machine"]
fn store_scale() {
    let Some(path) = sample("security_big_sample.evtx") else {
        return;
    };
    let (base, report) = ingest_to_vec(&path, IngestParams::default()).expect("ingest");
    println!("base events={} status={:?}", base.len(), report.status);
    let (lo, hi) = time_span(&base);
    for rows in [1_000_000, 5_000_000] {
        let t = Instant::now();
        let store = replicate(&base, rows);
        println!(
            "rows={rows} build_ms={:.0} peak_rss_mib={:?}",
            t.elapsed().as_secs_f64() * 1000.0,
            peak_rss_mib()
        );
        let span = (hi - lo + 1) * (rows.div_ceil(base.len()) as i64);
        let mid = lo + span / 2;
        let facet = Filter {
            event_codes: vec![4624],
            ..Filter::default()
        };
        let combined = Filter {
            event_codes: vec![4624, 4625],
            channels: vec!["Security".into()],
            time_range: Some((mid, mid + span / 10)),
            ..Filter::default()
        };
        let text = Filter {
            text: Some("administrator".into()),
            ..Filter::default()
        };
        bench("one facet (event 4624)", rows, || {
            store.filter(&facet).count()
        });
        bench("facets + time range", rows, || {
            store.filter(&combined).count()
        });
        bench("text 'administrator'", rows, || store.filter(&text).count());
        let all = store.filter(&Filter::default());
        let id = (rows / 2) as u32;
        bench("position_of (sort flip)", rows, || {
            store.position_of(&all, id, SortDir::Desc).unwrap_or(0)
        });
        bench("allocate and scan (old flip)", rows, || {
            let shown = all.ids(SortDir::Desc);
            shown.iter().position(|&r| r == id).unwrap_or(0)
        });
        drop(store);
    }
}

/// R1b gates: `cargo test -p nenrin-core --release --test store_scale r1b -- --ignored --nocapture`
#[test]
#[ignore = "benchmark; run explicitly in release mode on an idle machine"]
fn r1b_scale() {
    let Some(path) = sample("security_big_sample.evtx") else {
        return;
    };
    let (base, _) = ingest_to_vec(&path, IngestParams::default()).expect("ingest");
    let (lo, hi) = time_span(&base);
    let rows = 5_000_000;
    let store = replicate(&base, rows);
    let span = (hi - lo + 1) * (rows.div_ceil(base.len()) as i64);
    let mid = lo + span / 2;
    println!("rows={} load_avg={}", store.len(), load_avg());
    let cancel = AtomicBool::new(false);
    let all = store.filter(&Filter::default());
    println!(
        "peak_rss_mib after build and first full filter: {:?}",
        peak_rss_mib()
    );
    bench("histogram 1024 buckets (full result)", rows, || {
        store.histogram(&all, 1024).counts.len()
    });
    println!("peak_rss_mib after histogram x3: {:?}", peak_rss_mib());
    bench("filter, default", rows, || {
        store.filter(&Filter::default()).count()
    });
    println!("peak_rss_mib after plain filter x3: {:?}", peak_rss_mib());
    bench("filter_with_histogram, default", rows, || {
        store
            .filter_with_histogram(&Filter::default(), 1024, &cancel)
            .map_or(0, |(r, _)| r.count())
    });
    println!(
        "peak_rss_mib after filter_with_histogram x3: {:?}",
        peak_rss_mib()
    );
    let ranged = Filter {
        time_range: Some((mid, mid + span / 10)),
        ..Filter::default()
    };
    bench("filter, 10% time range", rows, || {
        store.filter(&ranged).count()
    });
    bench("filter_with_histogram, 10% time range", rows, || {
        store
            .filter_with_histogram(&ranged, 1024, &cancel)
            .map_or(0, |(r, _)| r.count())
    });
    let facet = Filter {
        event_codes: vec![4624],
        ..Filter::default()
    };
    bench("filter, event 4624", rows, || store.filter(&facet).count());
    bench("filter_with_histogram, event 4624", rows, || {
        store
            .filter_with_histogram(&facet, 1024, &cancel)
            .map_or(0, |(r, _)| r.count())
    });
    for key in [
        GroupKey::Level,
        GroupKey::EventId,
        GroupKey::Channel,
        GroupKey::Provider,
        GroupKey::Computer,
        GroupKey::User,
    ] {
        bench(&format!("group_counts {key:?} (full result)"), rows, || {
            store.group_counts(&all, key, 50).groups.len()
        });
    }
    println!(
        "peak_rss_mib at end: {:?} load_avg={}",
        peak_rss_mib(),
        load_avg()
    );
}

/// Audit 8a F12: `group_counts` with 100,000 distinct users and computers, and rows in a
/// shuffled time order.
/// `cargo test -p nenrin-core --release --test store_scale r1_fix_cardinality -- --ignored --nocapture`
#[test]
#[ignore = "benchmark; run explicitly in release mode on an idle machine"]
fn r1_fix_cardinality() {
    let Some(path) = sample("security_big_sample.evtx") else {
        return;
    };
    let (base, _) = ingest_to_vec(&path, IngestParams::default()).expect("ingest");
    let rows = 5_000_000_usize;
    for shuffled in [false, true] {
        let mut builder = StoreBuilder::new();
        let mut e = base[0].clone();
        for i in 0..rows {
            // 2_654_435_761 is odd and rows is not a multiple of it: `i * k mod rows` is a
            // permutation of 0..rows when gcd(k, rows) = 1 (5,000,000 = 2^6 * 5^7).
            let slot = if shuffled {
                i * 2_654_435_761 % rows
            } else {
                i
            };
            e.ts.status = TsStatus::Ok;
            e.ts.ts_utc_ns = 1_600_000_000_000_000_000 + slot as i64 * 1_000_000;
            e.user = Some(format!("user{}", i % 100_000));
            e.host = Some(format!("host{}", (i * 7) % 100_000));
            e.provenance.source_ix = 0;
            builder.push(&e).expect("push");
        }
        let store = builder.build();
        let all = store.filter(&Filter::default());
        let label = if shuffled { "shuffled" } else { "ordered" };
        for key in [GroupKey::User, GroupKey::Computer] {
            bench(
                &format!("group_counts {key:?} 100k distinct, {label}"),
                rows,
                || store.group_counts(&all, key, 50).groups.len(),
            );
        }
        bench(&format!("histogram 1024, {label}"), rows, || {
            store.histogram(&all, 1024).counts.len()
        });
        println!(
            "peak_rss_mib {label}: {:?} load_avg={}",
            peak_rss_mib(),
            load_avg()
        );
    }
}

fn load_avg() -> String {
    std::fs::read_to_string("/proc/loadavg")
        .map(|s| s.split_whitespace().take(3).collect::<Vec<_>>().join(" "))
        .unwrap_or_default()
}
