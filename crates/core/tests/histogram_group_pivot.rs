//! R1b core: histogram, `filter_with_histogram`, group counts and pivot filters.

mod common;

use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;

use common::synth::{self, Rng};
use nenrin_core::filter::{Filter, SortDir};
use nenrin_core::group::{GroupCounts, GroupKey};
use nenrin_core::histogram::MAX_BUCKETS;
use nenrin_core::model::Event;
use nenrin_core::pivot::{Pivot, PivotError, pivot_filter};
use nenrin_core::store::{Store, StoreBuilder};
use nenrin_core::time::TsStatus;

const NS: i64 = 1_000_000_000;

fn build(events: &[Event]) -> Store {
    let mut b = StoreBuilder::new();
    for e in events {
        b.push(e).expect("push");
    }
    b.build()
}

/// A bare event: only time, status and the given fields.
fn event(ts: i64, status: TsStatus) -> Event {
    let mut e = synth::events(1, 1).remove(0);
    e.ts.ts_utc_ns = ts;
    e.ts.status = status;
    e.event_code = None;
    e.provider = None;
    e.channel = None;
    e.host = None;
    e.user = None;
    e.level = None;
    e
}

fn dated(times: &[i64]) -> Vec<Event> {
    times.iter().map(|&t| event(t, TsStatus::Ok)).collect()
}

fn all(store: &Store) -> nenrin_core::filter::FilterResult {
    store.filter(&Filter::default())
}

// ---- histogram ----------------------------------------------------------------------------

#[test]
fn histogram_buckets_follow_the_documented_boundaries() {
    // span = 31, two buckets: [0, 15) and [15, 31).
    let mut events = dated(&[0, 14, 15, 30]);
    events.push(event(i64::MIN, TsStatus::Unknown));
    events.push(event(i64::MIN, TsStatus::OutOfRange));
    let store = build(&events);
    let h = store.histogram(&all(&store), 2);
    assert_eq!((h.start_ns, h.end_ns), (0, 30));
    assert_eq!(h.counts, vec![2, 2]);
    assert_eq!(h.without_time, 2);
    assert_eq!(h.bucket_range(0), Some((0, 14)));
    assert_eq!(h.bucket_range(1), Some((15, 30)));
    assert_eq!(h.bucket_range(2), None);
}

#[test]
fn one_known_instant_gives_one_bucket() {
    let store = build(&dated(&[7, 7, 7]));
    let h = store.histogram(&all(&store), 1024);
    assert_eq!(h.counts, vec![3]);
    assert_eq!((h.start_ns, h.end_ns), (7, 7));
    assert_eq!(h.bucket_range(0), Some((7, 7)));
}

#[test]
fn a_span_shorter_than_the_bucket_count_gets_one_bucket_per_instant() {
    let store = build(&dated(&[0, 1, 1]));
    let h = store.histogram(&all(&store), 10);
    assert_eq!(h.counts, vec![1, 2]);
}

#[test]
fn no_known_row_gives_no_buckets_and_the_unknown_count() {
    let store = build(&[
        event(i64::MIN, TsStatus::Unknown),
        event(i64::MIN, TsStatus::OutOfRange),
    ]);
    let h = store.histogram(&all(&store), 64);
    assert!(h.counts.is_empty());
    assert_eq!(h.without_time, 2);
    assert_eq!(h.bucket_range(0), None);
}

#[test]
fn bucket_count_is_clamped_to_the_upper_bound_and_at_least_one() {
    let store = build(&dated(&[0, 1_000_000]));
    let r = all(&store);
    assert_eq!(store.histogram(&r, usize::MAX).counts.len(), MAX_BUCKETS);
    assert_eq!(store.histogram(&r, 0).counts, vec![2]);
}

#[test]
fn a_span_over_the_whole_i64_range_does_not_overflow() {
    let store = build(&dated(&[i64::MIN + 1, 0, i64::MAX]));
    let h = store.histogram(&all(&store), 4);
    assert_eq!(h.counts.iter().sum::<u64>(), 3);
    assert_eq!(h.counts.len(), 4);
    assert_eq!(h.counts.first(), Some(&1));
    assert_eq!(h.counts.last(), Some(&1));
    assert_eq!(h.bucket_range(3).map(|r| r.1), Some(i64::MAX));
    assert_eq!(h.bucket_range(0).map(|r| r.0), Some(i64::MIN + 1));
}

#[test]
fn bucket_ranges_tile_the_span_and_select_their_own_counts() {
    let events = synth::events(0xBEEF, 3000);
    let store = build(&events);
    let h = store.histogram(&all(&store), 37);
    let mut next = h.start_ns;
    for (i, &n) in h.counts.iter().enumerate() {
        let (from, to) = h.bucket_range(i).expect("range");
        assert_eq!(from, next, "bucket {i} starts where the last ended");
        next = to + 1;
        let f = Filter {
            time_range: Some((from, to)),
            ..Filter::default()
        };
        assert_eq!(store.filter(&f).count() as u64, n, "bucket {i}");
    }
    assert_eq!(next - 1, h.end_ns);
}

#[test]
fn histogram_matches_a_naive_bucket_assignment() {
    let events = synth::events(0xFACE, 4000);
    let store = build(&events);
    let mut rng = Rng(0x1234);
    for _ in 0..40 {
        let f = Filter {
            event_codes: if rng.below(2) == 0 {
                vec![4624, 4625]
            } else {
                vec![]
            },
            ..Filter::default()
        };
        let r = store.filter(&f);
        let n_req = rng.below(300) as usize + 1;
        let h = store.histogram(&r, n_req);
        let times: Vec<i64> = events
            .iter()
            .filter(|e| {
                e.ts.status == TsStatus::Ok
                    && (f.event_codes.is_empty()
                        || e.event_code.is_some_and(|c| f.event_codes.contains(&c)))
            })
            .map(|e| e.ts.ts_utc_ns)
            .collect();
        let (start, end) = (
            *times.iter().min().expect("min"),
            *times.iter().max().expect("max"),
        );
        let n = h.counts.len() as i128;
        let span = i128::from(end - start) + 1;
        let mut expected = vec![0_u64; h.counts.len()];
        for &t in &times {
            let slot = (0..n)
                .find(|i| {
                    let lo = i128::from(start) + span * i / n;
                    let hi = i128::from(start) + span * (i + 1) / n;
                    (lo..hi).contains(&i128::from(t))
                })
                .expect("every instant is in a bucket");
            expected[slot as usize] += 1;
        }
        assert_eq!(h.counts, expected);
        let undated = events.iter().filter(|e| e.ts.status != TsStatus::Ok);
        let without = undated
            .filter(|e| {
                f.event_codes.is_empty() || e.event_code.is_some_and(|c| f.event_codes.contains(&c))
            })
            .count();
        assert_eq!(h.without_time, without as u64);
    }
}

#[test]
fn histogram_survives_an_empty_store_an_empty_result_and_a_foreign_result() {
    let empty = Store::default();
    let h = empty.histogram(&all(&empty), 16);
    assert!(h.counts.is_empty());
    assert_eq!(h.without_time, 0);

    let store = build(&dated(&[1, 2, 3]));
    let none = store.filter(&Filter {
        users: vec!["nobody".into()],
        ..Filter::default()
    });
    assert!(store.histogram(&none, 16).counts.is_empty());

    // Row ids from a larger store: must not panic.
    let big = build(&dated(&(0..50).collect::<Vec<_>>()));
    let foreign = all(&big);
    let _ = store.histogram(&foreign, 16);
    let _ = empty.histogram(&foreign, 16);
}

// ---- filter_with_histogram ------------------------------------------------------------------

fn random_filter(rng: &mut Rng) -> Filter {
    let mut f = Filter {
        event_codes: (0..rng.below(3))
            .map(|_| *rng.pick(&synth::CODES))
            .collect(),
        channels: (0..rng.below(2))
            .map(|_| rng.pick(&synth::CHANNELS).to_string())
            .collect(),
        hosts: (0..rng.below(3))
            .map(|_| rng.pick(&synth::HOSTS).to_string())
            .collect(),
        levels: (0..rng.below(3))
            .map(|_| *rng.pick(&[0_u8, 1, 2, 3, 4, 5]))
            .collect(),
        text: (rng.below(3) == 0).then(|| rng.pick(&synth::WORDS).to_string()),
        ..Filter::default()
    };
    f.time_range = match rng.below(5) {
        0 => None,
        1 => Some((-50_000, -1)),      // outside, before
        2 => Some((500_000, 900_000)), // outside, after
        3 => Some((rng.below(200) as i64 * 1000, rng.below(200) as i64 * 1000)), // may be inverted
        _ => Some((-30_000, rng.below(200) as i64 * 1000)), // partly overlapping
    };
    f
}

#[test]
fn filter_with_histogram_equals_filter_row_for_row() {
    let store = build(&synth::events(0xC0DE, 4000));
    let mut rng = Rng(0xABCD);
    let cancel = AtomicBool::new(false);
    let (mut empty, mut inside) = (0, 0);
    for round in 0..600 {
        let f = random_filter(&mut rng);
        let plain = store.filter(&f);
        let (got, hist) = store
            .filter_with_histogram(&f, 64, &cancel)
            .expect("not cancelled");
        assert_eq!(got, plain, "round {round}: {f:?}");
        assert_eq!(got.ids(SortDir::Desc), plain.ids(SortDir::Desc));
        // The strip always shows the distribution without the brush.
        let wide = store.filter(&Filter {
            time_range: None,
            ..f.clone()
        });
        assert_eq!(hist, store.histogram(&wide, 64), "round {round}");
        match plain.count() {
            0 => empty += 1,
            _ if f.time_range.is_some() => inside += 1,
            _ => {}
        }
    }
    assert!(empty > 20 && inside > 20, "empty={empty} inside={inside}");
}

#[test]
fn a_range_with_start_after_end_narrows_to_nothing() {
    let store = build(&dated(&[1, 2, 3]));
    let f = Filter {
        time_range: Some((3, 1)),
        ..Filter::default()
    };
    let (r, h) = store
        .filter_with_histogram(&f, 8, &AtomicBool::new(false))
        .expect("result");
    assert_eq!(r.count(), 0);
    assert_eq!(h.counts.iter().sum::<u64>(), 3);
}

#[test]
fn narrowing_drops_rows_without_time_and_keeps_extreme_instants() {
    let mut events = dated(&[i64::MIN + 1, i64::MAX]);
    events.push(event(i64::MIN, TsStatus::Unknown));
    let store = build(&events);
    let f = Filter {
        time_range: Some((i64::MIN, i64::MAX)),
        ..Filter::default()
    };
    let (r, h) = store
        .filter_with_histogram(&f, 8, &AtomicBool::new(false))
        .expect("result");
    assert_eq!(r.ids(SortDir::Asc), vec![0, 1]);
    assert_eq!(h.without_time, 1);
    assert_eq!(r, store.filter(&f));
}

#[test]
fn filter_with_histogram_stops_when_cancelled() {
    let store = build(&dated(&[1, 2, 3]));
    let cancel = AtomicBool::new(true);
    assert!(
        store
            .filter_with_histogram(&Filter::default(), 8, &cancel)
            .is_none()
    );
}

#[test]
fn filter_with_histogram_on_an_empty_store_is_empty() {
    let store = Store::default();
    let f = Filter {
        time_range: Some((0, 10)),
        ..Filter::default()
    };
    let (r, h) = store
        .filter_with_histogram(&f, 8, &AtomicBool::new(false))
        .expect("result");
    assert_eq!(r.count(), 0);
    assert!(h.counts.is_empty());
}

// ---- group_counts ---------------------------------------------------------------------------

fn tagged(host: Option<&str>, code: Option<u32>, level: Option<u8>) -> Event {
    let mut e = event(0, TsStatus::Ok);
    e.host = host.map(String::from);
    e.event_code = code;
    e.level = level;
    e
}

#[test]
fn group_counts_sort_by_count_then_label_and_split_limit_and_missing() {
    let events = vec![
        tagged(Some("b"), Some(10), Some(2)),
        tagged(Some("a"), Some(9), Some(2)),
        tagged(Some("b"), Some(10), Some(4)),
        tagged(Some("c"), Some(9), None),
        tagged(Some("d"), None, Some(4)),
        tagged(None, Some(10), Some(4)),
    ];
    let store = build(&events);
    let r = all(&store);
    let g = |key, limit| store.group_counts(&r, key, limit);
    let s = |v: &[(&str, u64)]| {
        v.iter()
            .map(|(l, n)| (l.to_string(), *n))
            .collect::<Vec<_>>()
    };

    assert_eq!(
        g(GroupKey::Computer, 10),
        GroupCounts {
            groups: s(&[("b", 2), ("a", 1), ("c", 1), ("d", 1)]),
            other: 0,
            without_value: 1,
        }
    );
    // Limit 2 keeps the two largest; the rest go to `other`.
    let top = g(GroupKey::Computer, 2);
    assert_eq!(top.groups, s(&[("b", 2), ("a", 1)]));
    assert_eq!((top.other, top.without_value), (2, 1));
    assert_eq!(g(GroupKey::Computer, 0).other, 5);

    // Ties by label as text: "10" < "9".
    assert_eq!(
        g(GroupKey::EventId, 10),
        GroupCounts {
            groups: s(&[("10", 3), ("9", 2)]),
            other: 0,
            without_value: 1,
        }
    );
    assert_eq!(
        g(GroupKey::Level, 10),
        GroupCounts {
            groups: s(&[("4", 3), ("2", 2)]),
            other: 0,
            without_value: 1,
        }
    );
    // A column nobody set is all "without value".
    assert_eq!(g(GroupKey::User, 10).without_value, 6);
}

#[test]
fn group_counts_match_a_naive_tally_of_a_filtered_result() {
    let events = synth::events(0x77, 3000);
    let store = build(&events);
    let f = Filter {
        time_range: Some((20_000, 120_000)),
        ..Filter::default()
    };
    let r = store.filter(&f);
    let keep: Vec<&Event> = events
        .iter()
        .filter(|e| e.ts.status == TsStatus::Ok && (20_000..=120_000).contains(&e.ts.ts_utc_ns))
        .collect();
    type Pick = fn(&Event) -> Option<String>;
    let keys: [(GroupKey, Pick); 6] = [
        (GroupKey::Level, |e| e.level.map(|v| v.to_string())),
        (GroupKey::EventId, |e| e.event_code.map(|v| v.to_string())),
        (GroupKey::Channel, |e| e.channel.clone()),
        (GroupKey::Provider, |e| e.provider.clone()),
        (GroupKey::Computer, |e| e.host.clone()),
        (GroupKey::User, |e| e.user.clone()),
    ];
    for (key, pick) in keys {
        let mut tally: BTreeMap<String, u64> = BTreeMap::new();
        let mut none = 0;
        for e in &keep {
            match pick(e) {
                Some(v) => *tally.entry(v).or_insert(0) += 1,
                None => none += 1,
            }
        }
        let mut expected: Vec<(String, u64)> = tally.into_iter().collect();
        expected.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let got = store.group_counts(&r, key, 2);
        let other: u64 = expected.iter().skip(2).map(|g| g.1).sum();
        expected.truncate(2);
        assert_eq!(got.groups, expected, "{key:?}");
        assert_eq!(got.other, other, "{key:?}");
        assert_eq!(got.without_value, none, "{key:?}");
    }
}

#[test]
fn group_counts_survive_an_empty_store_an_empty_result_and_a_foreign_result() {
    let empty = Store::default();
    let g = empty.group_counts(&all(&empty), GroupKey::Channel, 5);
    assert_eq!((g.groups.len(), g.other, g.without_value), (0, 0, 0));

    let store = build(&dated(&[1, 2, 3]));
    let none = store.filter(&Filter {
        users: vec!["nobody".into()],
        ..Filter::default()
    });
    assert_eq!(
        store.group_counts(&none, GroupKey::Level, 5).without_value,
        0
    );

    // Ids 0..50 against a three-row store: the 47 unknown ids have no value; nothing panics.
    let big = build(&dated(&(0..50).collect::<Vec<_>>()));
    let g = store.group_counts(&all(&big), GroupKey::Computer, 5);
    assert_eq!(g.without_value, 50);
}

// ---- pivot_filter ---------------------------------------------------------------------------

fn full_event(ts: i64, status: TsStatus) -> Event {
    let mut e = event(ts, status);
    e.host = Some("DC-01".into());
    e.user = Some("alice".into());
    e.provider = Some("Auditing".into());
    e.event_code = Some(4624);
    e
}

#[test]
fn pivots_build_literal_filters_from_stored_fields() {
    let store = build(&[full_event(1_000 * NS, TsStatus::Ok)]);
    let row = store.row(0).expect("row");
    assert_eq!(
        pivot_filter(&row, Pivot::SameComputer),
        Ok(Filter {
            hosts: vec!["DC-01".into()],
            ..Filter::default()
        })
    );
    assert_eq!(
        pivot_filter(&row, Pivot::SameUser),
        Ok(Filter {
            users: vec!["alice".into()],
            ..Filter::default()
        })
    );
    assert_eq!(
        pivot_filter(&row, Pivot::SameProviderAndEvent),
        Ok(Filter {
            providers: vec!["Auditing".into()],
            event_codes: vec![4624],
            ..Filter::default()
        })
    );
    // 5 minutes = 300 s either side of 1000 s.
    assert_eq!(
        pivot_filter(&row, Pivot::TimeWindow),
        Ok(Filter {
            time_range: Some((700 * NS, 1_300 * NS)),
            ..Filter::default()
        })
    );
}

#[test]
fn a_row_without_a_usable_time_has_no_time_pivot() {
    for status in [TsStatus::Unknown, TsStatus::OutOfRange] {
        // A mid-range value: the status alone, not an overflow, must refuse the window.
        let store = build(&[full_event(1_000 * NS, status)]);
        let row = store.row(0).expect("row");
        assert_eq!(
            pivot_filter(&row, Pivot::TimeWindow),
            Err(PivotError::NoTime)
        );
        // The field pivots still work.
        assert!(pivot_filter(&row, Pivot::SameComputer).is_ok());
    }
}

#[test]
fn a_window_that_would_pass_the_i64_limits_is_no_time_not_clamped() {
    let store = build(&[
        full_event(i64::MAX - 1, TsStatus::Ok),
        full_event(i64::MIN + 1, TsStatus::Ok),
    ]);
    for id in 0..2 {
        let row = store.row(id).expect("row");
        assert_eq!(
            pivot_filter(&row, Pivot::TimeWindow),
            Err(PivotError::NoTime)
        );
    }
}

#[test]
fn a_missing_field_gives_no_value() {
    let store = build(&[event(5, TsStatus::Ok)]);
    let row = store.row(0).expect("row");
    for p in [
        Pivot::SameComputer,
        Pivot::SameUser,
        Pivot::SameProviderAndEvent,
    ] {
        assert_eq!(pivot_filter(&row, p), Err(PivotError::NoValue), "{p:?}");
    }
    // Provider present but no event id is also not a pivot.
    let mut e = event(5, TsStatus::Ok);
    e.provider = Some("p".into());
    let store = build(&[e]);
    let row = store.row(0).expect("row");
    assert_eq!(
        pivot_filter(&row, Pivot::SameProviderAndEvent),
        Err(PivotError::NoValue)
    );
}

#[test]
fn a_pivot_filter_selects_the_source_row_and_only_equal_rows() {
    let events = synth::events(0x99, 2000);
    let store = build(&events);
    let src = events
        .iter()
        .position(|e| e.provider.is_some() && e.event_code.is_some() && e.ts.status == TsStatus::Ok)
        .expect("source row");
    let row = store.row(src as u32).expect("row");
    let f = pivot_filter(&row, Pivot::SameProviderAndEvent).expect("filter");
    let got = store.filter(&f).ids(SortDir::Asc);
    assert!(got.contains(&(src as u32)));
    for id in got {
        let e = &events[id as usize];
        assert_eq!(
            (&e.provider, e.event_code),
            (&events[src].provider, events[src].event_code)
        );
    }
}
