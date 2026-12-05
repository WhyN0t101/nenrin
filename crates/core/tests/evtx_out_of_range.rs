//! Out-of-range record times are flagged with the sentinel, never clamped (ADR-027, hard rule 2).

mod common;

use common::ingest;
use nenrin_core::model::SourceStatus;
use nenrin_core::time::{TsStatus, UNKNOWN_NS};

#[test]
fn out_of_range_times_are_flagged_with_the_sentinel_and_the_others_stay_ok() {
    let Some((events, report)) = ingest("out-of-range-time.evtx") else {
        return;
    };
    assert_eq!(events.len(), 4);
    assert_eq!(report.records_ok, 4);
    assert_eq!(report.records_skipped, 0);
    assert!(report.issue_counts.is_empty(), "{:?}", report.issue_counts);
    assert_eq!(report.status, SourceStatus::Complete);

    let got: Vec<_> = events
        .iter()
        .map(|e| (e.ts.status, e.ts_raw, e.ts.ts_utc_ns))
        .collect();
    assert_eq!(
        got,
        vec![
            // 1601 is before 1677-09-21 and 2300-01-01 is after 2262-04-11: both outside i64 ns.
            (TsStatus::OutOfRange, 1_000, i64::MIN),
            (TsStatus::OutOfRange, 220_582_656_000_000_000, i64::MIN),
            (
                TsStatus::Ok,
                130_270_189_599_891_250,
                1_382_545_359_989_125_000
            ),
            (
                TsStatus::Ok,
                130_270_189_600_360_000,
                1_382_545_360_036_000_000
            ),
        ]
    );
    // The documented sentinel is i64::MIN; written out so a changed constant is caught too.
    assert_eq!(UNKNOWN_NS, -9_223_372_036_854_775_808);
}
