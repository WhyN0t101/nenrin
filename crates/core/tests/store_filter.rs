//! Filter semantics and the oracle test against a naive scan.

mod common;

use common::synth::{self, Rng};
use nenrin_core::filter::{Filter, SortDir};
use nenrin_core::model::Event;
use nenrin_core::store::{Store, StoreBuilder};
use nenrin_core::time::TsStatus;

fn build(events: &[Event]) -> Store {
    let mut b = StoreBuilder::new();
    for e in events {
        b.push(e).expect("push");
    }
    b.build()
}

/// Simple Unicode lowercase: each `char` on its own, so no context rule (Greek final sigma).
fn lower(s: &str) -> String {
    s.chars().flat_map(char::to_lowercase).collect()
}

/// Rows with no usable instant, written out independently of `TsStatus::has_instant`.
fn undated(e: &Event) -> bool {
    matches!(e.ts.status, TsStatus::Unknown | TsStatus::OutOfRange)
}

/// The predicate the store must reproduce, written the obvious way.
fn naive_matches(e: &Event, f: &Filter) -> bool {
    let in_set = |set: &[String], v: &Option<String>| {
        set.is_empty() || v.as_ref().is_some_and(|v| set.contains(v))
    };
    f.time_range
        .is_none_or(|(a, b)| !undated(e) && (a..=b).contains(&e.ts.ts_utc_ns))
        && (f.event_codes.is_empty() || e.event_code.is_some_and(|c| f.event_codes.contains(&c)))
        && in_set(&f.channels, &e.channel)
        && in_set(&f.providers, &e.provider)
        && in_set(&f.hosts, &e.host)
        && in_set(&f.users, &e.user)
        && (f.levels.is_empty() || e.level.is_some_and(|l| f.levels.contains(&l)))
        && f.text
            .as_deref()
            .is_none_or(|t| t.is_empty() || lower(&e.message).contains(&lower(t)))
}

/// Ascending display order: known timestamps by (ts, row), then the rest by row.
fn naive_ids(events: &[Event], f: &Filter) -> Vec<u32> {
    let mut keys: Vec<(bool, i64, u32)> = events
        .iter()
        .enumerate()
        .filter(|(_, e)| naive_matches(e, f))
        .map(|(i, e)| (undated(e), e.ts.ts_utc_ns, i as u32))
        .collect();
    keys.sort();
    keys.into_iter().map(|k| k.2).collect()
}

/// Descending: known timestamps reversed, then the rest in row order (ascending already is).
fn naive_desc(events: &[Event], asc: &[u32]) -> Vec<u32> {
    let known = |r: &u32| !undated(&events[*r as usize]);
    let split = asc.iter().position(|r| !known(r)).unwrap_or(asc.len());
    let mut out: Vec<u32> = asc[..split].iter().rev().copied().collect();
    out.extend_from_slice(&asc[split..]);
    out
}

fn random_filter(rng: &mut Rng) -> Filter {
    let subset = |rng: &mut Rng, items: &[&str]| -> Vec<String> {
        (0..rng.below(4))
            .map(|_| {
                // Sometimes a value that was never ingested.
                if rng.below(6) == 0 {
                    "never-seen".to_string()
                } else {
                    rng.pick(items).to_string()
                }
            })
            .collect()
    };
    Filter {
        time_range: (rng.below(3) != 0).then(|| {
            let a = rng.below(220) as i64 * 1_000 - 10_000;
            let b = a + rng.below(120) as i64 * 1_000 - 5_000; // sometimes inverted
            (a, b)
        }),
        event_codes: (0..rng.below(3))
            .map(|_| *rng.pick(&[4624, 4625, 4688, 1, 7036, 0, 99]))
            .collect(),
        channels: subset(rng, &synth::CHANNELS),
        providers: subset(rng, &synth::PROVIDERS),
        hosts: subset(rng, &synth::HOSTS),
        users: subset(rng, &["alice", "bob"]),
        levels: (0..rng.below(3))
            .map(|_| *rng.pick(&[0_u8, 1, 2, 3, 4, 5, 255, 9]))
            .collect(),
        text: match rng.below(4) {
            0 => None,
            1 => Some(String::new()),
            _ => Some(
                rng.pick(&["LOGON", "failed", "ü", "ça", "STRASSE", "zzz", "x c", "É"])
                    .to_string(),
            ),
        },
    }
}

#[test]
fn store_matches_the_naive_scan_for_randomised_filters() {
    let events = synth::events(0xC0FFEE, 4000);
    let store = build(&events);
    let mut rng = Rng(0xDEC0DE);
    let (mut empty, mut nonempty) = (0, 0);
    for round in 0..2000 {
        let f = random_filter(&mut rng);
        let expected = naive_ids(&events, &f);
        let got = store.filter(&f);
        assert_eq!(got.ids(SortDir::Asc), expected, "round {round}: {f:?}");
        assert_eq!(
            got.ids(SortDir::Desc),
            naive_desc(&events, &expected),
            "round {round} desc"
        );
        assert_eq!(got.count(), expected.len());
        if expected.is_empty() {
            empty += 1
        } else {
            nonempty += 1
        }
    }
    // The generator must exercise both outcomes or the oracle proves little.
    assert!(
        empty > 50 && nonempty > 500,
        "empty={empty} nonempty={nonempty}"
    );
}

/// The scan is split across threads only above a few thousand rows; this store is large
/// enough that every filter is scanned in many pieces, whose results must keep display order.
#[test]
fn parallel_scan_matches_the_naive_scan_on_a_large_store() {
    let events = synth::events(0xBEEF, 60_000);
    let store = build(&events);
    let mut rng = Rng(0xFACADE);
    for round in 0..40 {
        let f = random_filter(&mut rng);
        assert_eq!(
            store.filter(&f).ids(SortDir::Asc),
            naive_ids(&events, &f),
            "round {round}: {f:?}"
        );
    }
}

#[test]
fn unknown_timestamps_come_last_and_are_excluded_by_a_range() {
    let events = synth::events(7, 500);
    let store = build(&events);
    let all = store.filter(&Filter::default());
    assert_eq!(all.count(), events.len());
    let ids = all.ids(SortDir::Asc);
    let first_unknown = ids
        .iter()
        .position(|&r| events[r as usize].ts.status != TsStatus::Ok)
        .expect("generator yields unknown timestamps");
    assert!(
        ids[first_unknown..]
            .iter()
            .all(|&r| events[r as usize].ts.status != TsStatus::Ok)
    );
    let ranged = store.filter(&Filter {
        time_range: Some((i64::MIN, i64::MAX)),
        ..Filter::default()
    });
    assert_eq!(ranged.count(), first_unknown);
    let desc = all.ids(SortDir::Desc);
    assert!(
        desc[..first_unknown]
            .iter()
            .all(|&r| events[r as usize].ts.status == TsStatus::Ok),
        "descending lists known timestamps first"
    );
    assert_eq!(
        desc[first_unknown..],
        ids[first_unknown..],
        "unknown stay in row order"
    );
}

#[test]
fn page_accessor_clamps_and_respects_direction() {
    let events = synth::events(11, 50);
    let store = build(&events);
    let r = store.filter(&Filter::default());
    let asc = r.ids(SortDir::Asc);
    assert_eq!(r.rows(SortDir::Asc, 5..8), asc[5..8]);
    let desc = r.ids(SortDir::Desc);
    assert_eq!(desc, naive_desc(&events, &asc));
    assert_eq!(r.rows(SortDir::Desc, 0..3), desc[..3]);
    // A page that straddles the known/unknown boundary.
    let known = asc
        .iter()
        .filter(|&&r| events[r as usize].ts.status == TsStatus::Ok)
        .count();
    assert!(known > 2 && known + 2 < asc.len(), "generator must mix");
    assert_eq!(
        r.rows(SortDir::Desc, known - 2..known + 2),
        desc[known - 2..known + 2]
    );
    // 50 rows: a page from 48 past the end holds the last 2.
    assert_eq!(r.rows(SortDir::Asc, 48..1000).len(), 2);
    assert_eq!(r.rows(SortDir::Asc, 48..1000), asc[48..]);
    assert!(r.rows(SortDir::Desc, 60..70).is_empty());
    assert!(
        r.rows(SortDir::Asc, std::ops::Range { start: 9, end: 3 })
            .is_empty()
    );
}

#[test]
fn text_search_is_case_insensitive_for_unicode() {
    let mut e = synth::events(1, 1).remove(0);
    e.message = "Failed logon ÇA va".into();
    let store = build(&[e]);
    let hit = |t: &str| {
        store
            .filter(&Filter {
                text: Some(t.into()),
                ..Filter::default()
            })
            .count()
    };
    assert_eq!((hit("FAILED"), hit("ça VA"), hit("missing")), (1, 1, 0));
}

#[test]
fn unseen_string_value_matches_nothing() {
    let events = synth::events(3, 100);
    let store = build(&events);
    let f = Filter {
        hosts: vec!["no-such-host".into()],
        ..Filter::default()
    };
    assert_eq!(store.filter(&f).count(), 0);
}

#[test]
fn text_search_has_no_final_sigma_context_rule() {
    let mut e = synth::events(1, 1).remove(0);
    e.message = "ΑΣΤΡΟ".into();
    let store = build(&[e]);
    let hit = |t: &str| {
        store
            .filter(&Filter {
                text: Some(t.into()),
                ..Filter::default()
            })
            .count()
    };
    // A whole-string `to_lowercase` maps the query "ΑΣ" to "ας" but the message's Σ to "σ".
    assert_eq!((hit("ΑΣ"), hit("Ασ"), hit("ΑΣΤ"), hit("ας")), (1, 1, 1, 0));
}

#[test]
fn assumed_timezone_rows_are_ranged_and_ordered_like_known_ones() {
    let mut events = synth::events(5, 3);
    for (e, (ts, status)) in events.iter_mut().zip([
        (300, TsStatus::Ok),
        (200, TsStatus::AssumedTz),
        (100, TsStatus::AmbiguousTz),
    ]) {
        e.ts.ts_utc_ns = ts;
        e.ts.status = status;
    }
    let store = build(&events);
    let ranged = store.filter(&Filter {
        time_range: Some((150, 350)),
        ..Filter::default()
    });
    assert_eq!(ranged.ids(SortDir::Asc), [1, 0]);
    let all = store.filter(&Filter::default());
    assert_eq!(all.ids(SortDir::Asc), [2, 1, 0]);
    assert_eq!(all.ids(SortDir::Desc), [0, 1, 2]);
}

#[test]
fn final_sigma_in_the_message_matches_a_plain_sigma_query() {
    // Spec (brief M2a item 3): simple per-char lowercase on both sides, so the final Σ of
    // ΟΔΟΣ lowercases to σ like the query's σ; `str::to_lowercase` would give ς.
    let mut e = synth::events(1, 1).remove(0);
    e.message = "ΟΔΟΣ".into();
    let store = build(&[e]);
    let hits = store
        .filter(&Filter {
            text: Some("οδοσ".into()),
            ..Filter::default()
        })
        .count();
    assert_eq!(hits, 1);
}

/// The ASCII search anchors on one needle byte and compares the window around it; a window
/// cut by either end of the message, a first anchor hit that fails, and characters whose
/// lowercase is ASCII (Kelvin sign, dotted capital I) must all agree with the naive scan.
#[test]
fn text_search_agrees_with_the_naive_scan_on_edge_cases() {
    let messages = [
        "Administrator",
        "xADMINISTRATOR",
        "admin adminISTRATOR",
        "Domain\\Administrators logged on",
        "a",
        "",
        "kilo",
        "\u{212A}ILO",
        "\u{130}stanbul",
        "ÉCOLE Admin",
        "straße mm",
        "C:\\Windows\\cmd.exe",
    ];
    let queries = [
        "administrator",
        "ADMIN",
        "r",
        "ra",
        "torx",
        "xadm",
        "k",
        "\u{212A}",
        "i",
        "i\u{307}",
        "é",
        "mm",
        " ",
        "\\cmd.",
        "ss",
    ];
    let events: Vec<Event> = messages
        .iter()
        .zip(synth::events(9, messages.len()))
        .map(|(m, mut e)| {
            e.message = (*m).into();
            e
        })
        .collect();
    let store = build(&events);
    for q in queries {
        let f = Filter {
            text: Some(q.into()),
            ..Filter::default()
        };
        let mut got = store.filter(&f).ids(SortDir::Asc);
        got.sort_unstable();
        let expected: Vec<u32> = (0..messages.len() as u32)
            .filter(|&i| lower(messages[i as usize]).contains(&lower(q)))
            .collect();
        assert_eq!(got, expected, "query {q:?}");
    }
}

/// The sort flip asks for one row's position; the answer must equal the index of that row in
/// the full display list, for every row, filtered or not, in both directions.
#[test]
fn position_of_matches_the_index_in_the_display_list() {
    let events = synth::events(0x5EED, 3000);
    let store = build(&events);
    let mut rng = Rng(0xA11);
    let filters =
        std::iter::once(Filter::default()).chain((0..30).map(|_| random_filter(&mut rng)));
    for f in filters {
        let result = store.filter(&f);
        for dir in [SortDir::Asc, SortDir::Desc] {
            let shown = result.ids(dir);
            for id in 0..events.len() as u32 + 2 {
                let naive = shown.iter().position(|&r| r == id);
                assert_eq!(
                    store.position_of(&result, id, dir),
                    naive,
                    "id {id} {dir:?} {f:?}"
                );
            }
        }
    }
}

/// `get` is the allocation-free form of `rows`: same row at every position, `None` past the end.
#[test]
fn get_matches_the_naive_order_and_the_page_accessor() {
    let events = synth::events(0xFACE, 600);
    let store = build(&events);
    let mut rng = Rng(0x5EED);
    let mut undated_seen = false;
    for round in 0..200 {
        let f = random_filter(&mut rng);
        let asc = naive_ids(&events, &f);
        let desc = naive_desc(&events, &asc);
        let got = store.filter(&f);
        undated_seen |= asc.iter().any(|&r| undated(&events[r as usize]));
        for (dir, expected) in [(SortDir::Asc, &asc), (SortDir::Desc, &desc)] {
            for (pos, &row) in expected.iter().enumerate() {
                assert_eq!(got.get(dir, pos), Some(row), "round {round} {dir:?} {pos}");
                assert_eq!(got.rows(dir, pos..pos + 1), vec![row]);
            }
            assert_eq!(got.get(dir, expected.len()), None, "round {round} {dir:?}");
            assert_eq!(got.get(dir, usize::MAX), None);
        }
    }
    assert!(
        undated_seen,
        "generator never produced a row without a time"
    );
}

#[test]
fn user_filter_is_or_within_and_and_across_fields() {
    let mut events = synth::events(0xABCD, 300);
    for (i, e) in events.iter_mut().enumerate() {
        e.user = match i % 4 {
            0 => Some("alice".into()),
            1 => Some("bob".into()),
            2 => Some("carol".into()),
            _ => None,
        };
        e.event_code = Some(if i % 2 == 0 { 4624 } else { 4625 });
    }
    let store = build(&events);
    let ids = |f: &Filter| store.filter(f).ids(SortDir::Asc).len();
    let users = |u: &[&str]| Filter {
        users: u.iter().map(|s| s.to_string()).collect(),
        ..Filter::default()
    };
    // Rows 0..300: 75 alice, 75 bob, 75 carol, 75 without a user.
    assert_eq!(ids(&users(&["alice"])), 75);
    assert_eq!(ids(&users(&["alice", "bob"])), 150);
    assert_eq!(ids(&users(&["nobody"])), 0);
    assert_eq!(ids(&users(&[])), 300);
    // alice rows are i % 4 == 0, all even, so all have code 4624; bob rows are all odd.
    let both = Filter {
        event_codes: vec![4624],
        ..users(&["alice", "bob"])
    };
    assert_eq!(ids(&both), 75);
}

#[test]
fn facet_counts_list_each_value_with_its_rows() {
    let mut events = synth::events(1, 6);
    let set = [
        ("a", "P1", "H1", "u1"),
        ("b", "P2", "H1", "u2"),
        ("b", "P2", "H1", "u2"),
    ];
    for (i, e) in events.iter_mut().enumerate() {
        match set.get(i) {
            Some(&(c, p, h, u)) => {
                e.channel = Some(c.into());
                e.provider = Some(p.into());
                e.host = Some(h.into());
                e.user = Some(u.into());
            }
            None => {
                e.channel = None;
                e.provider = None;
                e.host = None;
                e.user = None;
            }
        }
    }
    let s = build(&events);
    assert_eq!(s.channel_counts(), vec![("b", 2), ("a", 1)]);
    assert_eq!(s.provider_counts(), vec![("P2", 2), ("P1", 1)]);
    assert_eq!(s.host_counts(), vec![("H1", 3)]);
    assert_eq!(s.user_counts(), vec![("u2", 2), ("u1", 1)]);
}

#[test]
fn a_cancelled_scan_returns_at_once_and_an_uncancelled_one_matches_filter() {
    use std::sync::atomic::AtomicBool;
    use std::time::{Duration, Instant};

    let store = build(&synth::events(11, 1_000_000));
    for filter in [
        Filter {
            text: Some("logon".into()),
            ..Filter::default()
        },
        Filter {
            channels: vec!["Security".into()],
            ..Filter::default()
        },
    ] {
        let started = Instant::now();
        let full = store
            .filter_cancellable(&filter, &AtomicBool::new(false))
            .expect("not cancelled");
        let full_time = started.elapsed();
        assert_eq!(full, store.filter(&filter));
        assert!(full.count() > 0);

        let started = Instant::now();
        let cancelled = store.filter_cancellable(&filter, &AtomicBool::new(true));
        let cancelled_time = started.elapsed();
        assert!(cancelled.is_none());
        // Stated bound: a scan cancelled before it starts costs under 1 ms plus a tenth of the
        // full scan; one over a million rows reads no candidate block at all.
        assert!(
            cancelled_time < Duration::from_millis(1) + full_time / 10,
            "cancelled {cancelled_time:?}, full {full_time:?}"
        );
    }
}
