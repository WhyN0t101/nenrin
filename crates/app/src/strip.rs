//! The histogram strip as plain data (design 4.4): the context cache, the brush-to-range
//! conversion in the displayed zone, bar and axis geometry, and the words. The view is
//! `stripview.rs`.

use std::sync::{Arc, atomic::AtomicBool};

use jiff::{Timestamp, tz::TimeZone};
use nenrin_core::{
    filter::{Filter, FilterResult},
    histogram::Histogram,
    store::Store,
};

use crate::{
    shell::group_thousands,
    tracker::FilterTracker,
    tz::{self, OffsetProvider},
};

/// Buckets asked from core (brief A2).
pub const BUCKETS: usize = 1024;
/// Smallest bar for a bucket that holds any event, so one event stays visible (design 4.4).
pub const MIN_BAR_PX: f32 = 2.0;

/// The strip's context histogram, valid for one filter without its time range on one store.
#[derive(Debug, Default)]
pub struct ContextCache {
    entry: Option<(Filter, Arc<Histogram>)>,
}

/// The filter as the cache sees it: the time range is the brush, which the strip ignores.
fn key(filter: &Filter) -> Filter {
    Filter {
        time_range: None,
        ..filter.clone()
    }
}

impl ContextCache {
    /// The histogram for `filter` when only its time range differs from the cached filter.
    pub fn lookup(&self, filter: &Filter) -> Option<Arc<Histogram>> {
        let (cached, histogram) = self.entry.as_ref()?;
        (*cached == key(filter)).then(|| histogram.clone())
    }

    /// Remembers the histogram computed for `filter`.
    pub fn store(&mut self, filter: &Filter, histogram: Arc<Histogram>) {
        self.entry = Some((key(filter), histogram));
    }

    /// A new dataset: the cached histogram belongs to another store.
    pub fn reset(&mut self) {
        self.entry = None;
    }
}

/// How a request is answered.
#[derive(Debug, Clone)]
pub enum Scan {
    /// One scan without the time range, histogram from it, then narrowing (core).
    Full,
    /// Only the time range changed: reuse the histogram, scan only the rows inside the range.
    Narrow(Arc<Histogram>),
}

/// Picks the cheapest correct way to answer `filter`.
pub fn plan(cache: &ContextCache, filter: &Filter) -> Scan {
    cache.lookup(filter).map_or(Scan::Full, Scan::Narrow)
}

/// True when the result on screen was made by exactly `filter`, so a scan would only build a
/// second copy of it (audit 8a F1: the controls reset after a load ask for the default).
pub fn already_shown(shown: &Filter, filter: &Filter) -> bool {
    shown == filter
}

/// What a scan produced.
pub struct Scanned {
    pub result: FilterResult,
    pub histogram: Arc<Histogram>,
}

/// Runs `how` for `filter`; `None` when `cancel` was set.
pub fn scan(store: &Store, filter: &Filter, how: Scan, cancel: &AtomicBool) -> Option<Scanned> {
    match how {
        Scan::Full => {
            let (result, histogram) = store.filter_with_histogram(filter, BUCKETS, cancel)?;
            Some(Scanned {
                result,
                histogram: Arc::new(histogram),
            })
        }
        Scan::Narrow(histogram) => Some(Scanned {
            result: store.filter_cancellable(filter, cancel)?,
            histogram,
        }),
    }
}

/// A scan for `generation` finished. A stale one is dropped and leaves the cache alone, so a
/// histogram of an older filter can never answer a newer request.
pub fn accept(
    tracker: &mut FilterTracker,
    cache: &mut ContextCache,
    generation: u64,
    filter: &Filter,
    histogram: &Arc<Histogram>,
) -> bool {
    if !tracker.finish(generation) {
        return false;
    }
    cache.store(filter, histogram.clone());
    true
}

/// Events the histogram stands for, including those without a usable time.
pub fn context_total(h: &Histogram) -> u64 {
    h.counts.iter().sum::<u64>() + h.without_time
}

/// The bucket under `x` pixels on a strip `width` wide; `None` when there is nothing to hit.
pub fn bucket_at(x: f32, width: f32, buckets: usize) -> Option<usize> {
    if buckets == 0 || width <= 0.0 {
        return None;
    }
    let at = (x / width * buckets as f32).floor();
    Some(at.clamp(0.0, (buckets - 1) as f32) as usize)
}

/// Inclusive range covering buckets `a` and `b` (either order): what a drag or click selects.
pub fn brush_range(h: &Histogram, a: usize, b: usize) -> Option<(i64, i64)> {
    let (low, high) = (a.min(b), a.max(b));
    Some((h.bucket_range(low)?.0, h.bucket_range(high)?.1))
}

/// `YYYY-MM-DD HH:MM:SS[.fraction]` of wall-clock nanoseconds, the form the From and To fields
/// read; the fraction has no trailing zeros.
fn wall_text(wall_ns: i64) -> Option<String> {
    let at = Timestamp::from_nanosecond(i128::from(wall_ns)).ok()?;
    let t = at.to_zoned(TimeZone::UTC).datetime();
    let mut text = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        t.year(),
        t.month(),
        t.day(),
        t.hour(),
        t.minute(),
        t.second()
    );
    let nanos = t.subsec_nanosecond();
    if nanos != 0 {
        let fraction = format!("{nanos:09}");
        text.push('.');
        text.push_str(fraction.trim_end_matches('0'));
    }
    Some(text)
}

/// One instant as From or To text in `zone`; parsing it with the same zone gives the instant
/// back, except in the repeated hour of a clock change, where the earlier reading wins.
pub fn instant_text(ns: i64, zone: &dyn OffsetProvider) -> Option<String> {
    wall_text(tz::to_wall_ns(ns, zone))
}

/// True when the From or To text of `range` reads back, in `zone`, as another instant: the
/// repeated hour of a clock change, where a text field cannot name the second reading (F5).
pub fn is_ambiguous(range: (i64, i64), zone: &dyn OffsetProvider) -> bool {
    [range.0, range.1].into_iter().any(|ns| {
        instant_text(ns, zone).and_then(|text| tz::parse_in_zone(&text, zone)) != Some(ns)
    })
}

/// Whether a drag in progress still points at the same buckets after a new histogram arrives:
/// the same span and bucket count, which is what a brush-only change leaves (F11).
pub fn drag_survives(old: Option<&Histogram>, new: Option<&Histogram>) -> bool {
    match (old, new) {
        (Some(a), Some(b)) => {
            (a.start_ns, a.end_ns, a.counts.len()) == (b.start_ns, b.end_ns, b.counts.len())
        }
        _ => false,
    }
}

/// The From and To texts for an inclusive range.
pub fn range_texts(range: (i64, i64), zone: &dyn OffsetProvider) -> Option<(String, String)> {
    Some((instant_text(range.0, zone)?, instant_text(range.1, zone)?))
}

/// Bars drawn on a strip `width_px` wide: one column per bucket, or fewer, wider columns when
/// the strip is narrower than the bucket count (counts of merged buckets add up).
pub fn columns(counts: &[u64], width_px: f32) -> Vec<u64> {
    let wanted = (width_px.floor().max(1.0) as usize).min(counts.len());
    if wanted == 0 {
        return Vec::new();
    }
    let mut out = vec![0_u64; wanted];
    for (i, count) in counts.iter().enumerate() {
        let col = (i * wanted / counts.len()).min(wanted - 1);
        if let Some(slot) = out.get_mut(col) {
            *slot += count;
        }
    }
    out
}

/// Bar height in pixels: linear in the count, at least [`MIN_BAR_PX`] for any event.
pub fn bar_height(count: u64, max: u64, area_px: f32) -> f32 {
    if count == 0 || max == 0 {
        return 0.0;
    }
    (area_px * count as f32 / max as f32).max(MIN_BAR_PX)
}

/// The brushed range as fractions of the strip, clamped to the histogram span; `None` when it
/// does not overlap the span.
pub fn marker(h: &Histogram, range: (i64, i64)) -> Option<(f32, f32)> {
    if h.counts.is_empty() || range.1 < h.start_ns || range.0 > h.end_ns {
        return None;
    }
    let span = (i128::from(h.end_ns) - i128::from(h.start_ns) + 1) as f64;
    let at = |t: i64, end: bool| {
        let t = t.clamp(h.start_ns, h.end_ns);
        let offset = (i128::from(t) - i128::from(h.start_ns)) + i128::from(end);
        (offset as f64 / span) as f32
    };
    Some((at(range.0, false), at(range.1, true)))
}

/// Axis labels `(fraction, text)` in `zone`: `count` of them, the date on the first and on
/// every one where the date changes (design 4.4).
pub fn axis_labels(h: &Histogram, zone: &dyn OffsetProvider, count: usize) -> Vec<(f32, String)> {
    if h.counts.is_empty() || count == 0 {
        return Vec::new();
    }
    let span = i128::from(h.end_ns) - i128::from(h.start_ns) + 1;
    let with_seconds = span < 3_600 * 1_000_000_000;
    let mut last_date = String::new();
    let mut labels = Vec::with_capacity(count);
    for i in 0..count {
        let offset = span * i as i128 / count as i128;
        let Ok(ns) = i64::try_from(i128::from(h.start_ns) + offset) else {
            continue;
        };
        let Some(text) = instant_text(ns, zone) else {
            continue;
        };
        let (date, clock) = (text.get(..10).unwrap_or(""), text.get(11..).unwrap_or(""));
        let clock = clock
            .get(..if with_seconds { 8 } else { 5 })
            .unwrap_or(clock);
        let label = if date == last_date {
            clock.to_string()
        } else {
            format!("{date} {clock}")
        };
        last_date = date.to_string();
        labels.push((i as f32 / count as f32, label));
    }
    labels
}

/// The unknown-time line (design 4.4); `None` when every row has a time.
pub fn unknown_time_line(without_time: u64, brushed: bool) -> Option<String> {
    if without_time == 0 {
        return None;
    }
    let noun = if without_time == 1 { "event" } else { "events" };
    let mut line = format!(
        "{} {noun} without a usable time",
        group_thousands(without_time as usize)
    );
    if brushed {
        line.push_str(" (excluded by the time range)");
    }
    Some(line)
}

/// The words under the strip while a range is set.
pub fn brush_words(
    range: (i64, i64),
    zone: &dyn OffsetProvider,
    shown: usize,
    context: u64,
    ambiguous: bool,
) -> Option<String> {
    // A range typed with one end open reads "start" or "end", not the limit of the i64 range.
    let end = |ns: i64, open: i64, word: &str| {
        if ns == open {
            Some(word.to_string())
        } else {
            instant_text(ns, zone)
        }
    };
    let (from, to) = (
        end(range.0, i64::MIN, "start")?,
        end(range.1, i64::MAX, "end")?,
    );
    let mut words = format!(
        "From {from} to {to} \u{b7} {} of {} events",
        group_thousands(shown),
        group_thousands(context as usize)
    );
    if ambiguous {
        words.push_str(" \u{b7} repeated hour: read as the earlier time, use UTC for the later");
    }
    Some(words)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        data::test_dataset,
        tz::{OffsetProvider, Utc},
    };
    use nenrin_core::time::TsStatus;
    use std::sync::atomic::Ordering;

    /// US Eastern 2024: UTC-5, UTC-4 from 2024-03-10 07:00 UTC to 2024-11-03 06:00 UTC.
    struct Eastern;
    impl OffsetProvider for Eastern {
        fn offset_secs(&self, utc_secs: i64) -> i32 {
            if (1_710_054_000..1_730_613_600).contains(&utc_secs) {
                -4 * 3600
            } else {
                -5 * 3600
            }
        }
    }

    const SEC: i64 = 1_000_000_000;

    fn hist(start: i64, end: i64, counts: Vec<u64>, without_time: u64) -> Histogram {
        Histogram {
            start_ns: start,
            end_ns: end,
            counts,
            without_time,
        }
    }

    fn rows() -> Vec<(i64, TsStatus)> {
        (0..10).map(|i| (i * SEC, TsStatus::Ok)).collect()
    }

    #[test]
    fn a_brush_in_utc_becomes_the_literal_field_texts() {
        // 2024-03-10 06:30:00 UTC to 07:30:00.999999999 UTC.
        let from = 1_710_052_200 * SEC;
        let to = 1_710_055_800 * SEC + 999_999_999;
        assert_eq!(
            range_texts((from, to), &Utc),
            Some((
                "2024-03-10 06:30:00".to_string(),
                "2024-03-10 07:30:00.999999999".to_string()
            ))
        );
    }

    #[test]
    fn a_brush_over_the_spring_forward_gap_uses_the_offset_at_each_end() {
        // 06:30 UTC is 01:30 EST (-5); 07:30 UTC is 03:30 EDT (-4): wall clock jumps by 2 h.
        let from = 1_710_052_200 * SEC;
        let to = 1_710_055_800 * SEC;
        assert_eq!(
            range_texts((from, to), &Eastern),
            Some((
                "2024-03-10 01:30:00".to_string(),
                "2024-03-10 03:30:00".to_string()
            ))
        );
    }

    #[test]
    fn the_field_texts_parse_back_to_the_brushed_instants_in_both_zones() {
        // The filter is built from the typed text, so the table must select what was brushed.
        let range = (1_710_052_200 * SEC + 5, 1_710_055_800 * SEC + 7);
        for zone in [&Utc as &dyn OffsetProvider, &Eastern] {
            let (from, to) = range_texts(range, zone).expect("texts");
            assert_eq!(tz::parse_in_zone(&from, zone), Some(range.0));
            assert_eq!(tz::parse_in_zone(&to, zone), Some(range.1));
        }
    }

    #[test]
    fn a_brush_in_the_repeated_hour_reads_back_as_the_earlier_instant() {
        // 2024-11-03 06:30 UTC is 01:30 EST, the second 01:30 of that night; the first one
        // (05:30 UTC, EDT) is what the text means. Known limit of a text field, see report.
        let second = 1_730_615_400 * SEC;
        let first = 1_730_611_800 * SEC;
        let (text, _) = range_texts((second, second), &Eastern).expect("texts");
        assert_eq!(text, "2024-11-03 01:30:00");
        assert_eq!(tz::parse_in_zone(&text, &Eastern), Some(first));
    }

    #[test]
    fn a_drag_selects_the_buckets_between_its_ends_in_either_direction() {
        // 4 buckets over a span of exactly 40 s: edges at 0, 10, 20, 30 s.
        let h = hist(0, 40 * SEC - 1, vec![1, 1, 1, 1], 0);
        assert_eq!(brush_range(&h, 1, 2), Some((10 * SEC, 30 * SEC - 1)));
        assert_eq!(brush_range(&h, 2, 1), Some((10 * SEC, 30 * SEC - 1)));
        assert_eq!(brush_range(&h, 3, 3), Some((30 * SEC, 40 * SEC - 1)));
        assert_eq!(brush_range(&h, 0, 9), None, "past the last bucket");
    }

    #[test]
    fn a_pixel_maps_to_its_bucket_and_clamps_at_the_edges() {
        assert_eq!(bucket_at(0.0, 400.0, 4), Some(0));
        assert_eq!(bucket_at(99.9, 400.0, 4), Some(0));
        assert_eq!(bucket_at(100.0, 400.0, 4), Some(1));
        assert_eq!(bucket_at(-30.0, 400.0, 4), Some(0));
        assert_eq!(bucket_at(900.0, 400.0, 4), Some(3));
        assert_eq!(bucket_at(5.0, 400.0, 0), None);
        assert_eq!(bucket_at(5.0, 0.0, 4), None);
    }

    #[test]
    fn a_narrow_strip_merges_buckets_and_keeps_every_event() {
        assert_eq!(columns(&[1, 2, 3, 4], 2.0), vec![3, 7]);
        assert_eq!(columns(&[1, 2, 3, 4], 100.0), vec![1, 2, 3, 4]);
        assert!(columns(&[], 100.0).is_empty());
    }

    #[test]
    fn one_event_still_draws_a_bar_and_an_empty_bucket_none() {
        assert_eq!(bar_height(0, 100, 44.0), 0.0);
        assert_eq!(bar_height(1, 1_000_000, 44.0), MIN_BAR_PX);
        assert_eq!(bar_height(50, 100, 44.0), 22.0);
    }

    #[test]
    fn the_brush_marker_is_clamped_to_the_span_and_absent_outside_it() {
        let h = hist(0, 100 * SEC - 1, vec![1; 10], 0);
        assert_eq!(marker(&h, (0, 50 * SEC - 1)), Some((0.0, 0.5)));
        assert_eq!(marker(&h, (-500 * SEC, 1_000 * SEC)), Some((0.0, 1.0)));
        assert_eq!(marker(&h, (200 * SEC, 300 * SEC)), None);
    }

    #[test]
    fn a_filter_equal_to_the_one_on_screen_needs_no_scan_and_any_other_does() {
        let shown = Filter {
            event_codes: vec![4624],
            ..Filter::default()
        };
        assert!(already_shown(&shown, &shown.clone()));
        assert!(already_shown(&Filter::default(), &Filter::default()));
        let brushed = Filter {
            time_range: Some((0, 5)),
            ..shown.clone()
        };
        assert!(!already_shown(&shown, &brushed), "a brush still narrows");
        assert!(!already_shown(&shown, &Filter::default()));
    }

    #[test]
    fn the_marker_includes_the_last_nanosecond_of_the_brush() {
        // Audit 8a F6: a span of 4 ns, so a missing +1 ns on the end shows as 0.25 less.
        let h = hist(0, 3, vec![1; 4], 0);
        assert_eq!(marker(&h, (1, 2)), Some((0.25, 0.75)));
        assert_eq!(marker(&h, (0, 0)), Some((0.0, 0.25)));
        assert_eq!(marker(&h, (3, 3)), Some((0.75, 1.0)));
    }

    #[test]
    fn only_a_brush_in_the_repeated_hour_is_ambiguous_in_local_time() {
        // F5: 2024-11-03 06:30 UTC is the second 01:30 in Eastern, 05:30 UTC the first.
        let first = 1_730_611_800 * SEC;
        let second = 1_730_615_400 * SEC;
        assert!(is_ambiguous((second, second + SEC), &Eastern));
        assert!(is_ambiguous((first - SEC, second), &Eastern));
        assert!(
            !is_ambiguous((first, first + SEC), &Eastern),
            "the earlier reading is what the text means"
        );
        assert!(!is_ambiguous((second, second), &Utc));
        let noon = 1_730_646_000 * SEC;
        assert!(!is_ambiguous((noon, noon + SEC), &Eastern));
    }

    #[test]
    fn the_words_warn_about_a_repeated_hour_only_when_asked() {
        let at = 1_730_615_400 * SEC;
        let plain = brush_words((at, at), &Eastern, 1, 2, false).expect("words");
        let warned = brush_words((at, at), &Eastern, 1, 2, true).expect("words");
        assert!(!plain.contains("repeated hour"));
        assert!(warned.starts_with(&plain));
        assert!(warned.ends_with("repeated hour: read as the earlier time, use UTC for the later"));
    }

    #[test]
    fn a_drag_survives_a_result_with_the_same_buckets_and_not_another_span() {
        // F11: a result that lands mid-drag must not cancel the drag, unless its buckets moved.
        let a = hist(0, 39, vec![1; 4], 0);
        assert!(drag_survives(Some(&a), Some(&hist(0, 39, vec![5; 4], 3))));
        assert!(!drag_survives(Some(&a), Some(&hist(0, 79, vec![1; 4], 0))));
        assert!(!drag_survives(Some(&a), Some(&hist(0, 39, vec![1; 8], 0))));
        assert!(!drag_survives(None, Some(&a)));
        assert!(!drag_survives(Some(&a), None));
    }

    #[test]
    fn axis_labels_carry_the_date_first_and_where_it_changes() {
        // 2024-03-10 22:00 UTC for 4 hours: labels at 22:00, 23:00, 00:00, 01:00.
        let start = 1_710_108_000 * SEC;
        let h = hist(start, start + 4 * 3600 * SEC - 1, vec![1; 4], 0);
        let labels: Vec<_> = axis_labels(&h, &Utc, 4)
            .into_iter()
            .map(|(_, t)| t)
            .collect();
        assert_eq!(
            labels,
            ["2024-03-10 22:00", "23:00", "2024-03-11 00:00", "01:00"]
        );
    }

    #[test]
    fn the_unknown_time_line_is_in_words_with_the_exclusion_note() {
        assert_eq!(unknown_time_line(0, false), None);
        assert_eq!(
            unknown_time_line(1, false).as_deref(),
            Some("1 event without a usable time")
        );
        assert_eq!(
            unknown_time_line(1_204, true).as_deref(),
            Some("1,204 events without a usable time (excluded by the time range)")
        );
    }

    #[test]
    fn the_brush_words_name_the_range_and_both_counts() {
        let range = (1_710_052_200 * SEC, 1_710_055_800 * SEC);
        assert_eq!(
            brush_words(range, &Utc, 18_402, 142_003, false).as_deref(),
            Some("From 2024-03-10 06:30:00 to 2024-03-10 07:30:00 \u{b7} 18,402 of 142,003 events")
        );
    }

    #[test]
    fn an_open_ended_range_is_worded_as_start_or_end() {
        let at = 1_710_052_200 * SEC;
        assert_eq!(
            brush_words((i64::MIN, at), &Utc, 5, 9, false).as_deref(),
            Some("From start to 2024-03-10 06:30:00 \u{b7} 5 of 9 events")
        );
        assert_eq!(
            brush_words((at, i64::MAX), &Utc, 5, 9, false).as_deref(),
            Some("From 2024-03-10 06:30:00 to end \u{b7} 5 of 9 events")
        );
    }

    #[test]
    fn only_a_time_range_change_reuses_the_cached_histogram() {
        let data = test_dataset(&rows());
        let base = Filter {
            event_codes: vec![4624],
            ..Filter::default()
        };
        let first = scan(
            &data.loaded.store,
            &base,
            Scan::Full,
            &AtomicBool::new(false),
        )
        .expect("scan");
        let mut cache = ContextCache::default();
        assert!(matches!(plan(&cache, &base), Scan::Full), "empty cache");
        cache.store(&base, first.histogram.clone());

        let brushed = Filter {
            time_range: Some((2 * SEC, 5 * SEC)),
            ..base.clone()
        };
        let Scan::Narrow(reused) = plan(&cache, &brushed) else {
            panic!("a brush alone must reuse the context");
        };
        assert!(Arc::ptr_eq(&reused, &first.histogram));
        let narrowed = scan(
            &data.loaded.store,
            &brushed,
            Scan::Narrow(reused),
            &AtomicBool::new(false),
        )
        .expect("scan");
        assert_eq!(narrowed.result, data.loaded.store.filter(&brushed));
        assert_eq!(narrowed.result.count(), 4, "2, 3, 4 and 5 s inclusive");
        assert_eq!(narrowed.histogram.counts, first.histogram.counts);

        // Clearing the brush is a time-only change as well.
        assert!(matches!(plan(&cache, &base), Scan::Narrow(_)));
    }

    #[test]
    fn a_change_to_any_other_field_rescans() {
        let data = test_dataset(&rows());
        let base = Filter::default();
        let mut cache = ContextCache::default();
        cache.store(
            &base,
            scan(
                &data.loaded.store,
                &base,
                Scan::Full,
                &AtomicBool::new(false),
            )
            .expect("scan")
            .histogram,
        );
        let others = [
            Filter {
                event_codes: vec![4624],
                ..Filter::default()
            },
            Filter {
                channels: vec!["Security".into()],
                ..Filter::default()
            },
            Filter {
                providers: vec!["P".into()],
                ..Filter::default()
            },
            Filter {
                hosts: vec!["H".into()],
                ..Filter::default()
            },
            Filter {
                users: vec!["jdoe".into()],
                ..Filter::default()
            },
            Filter {
                levels: vec![4],
                ..Filter::default()
            },
            Filter {
                text: Some("msg".into()),
                ..Filter::default()
            },
        ];
        for other in others {
            // Same change with a brush on top still rescans.
            let with_brush = Filter {
                time_range: Some((SEC, 2 * SEC)),
                ..other.clone()
            };
            assert!(matches!(plan(&cache, &other), Scan::Full), "{other:?}");
            assert!(matches!(plan(&cache, &with_brush), Scan::Full), "{other:?}");
        }
    }

    #[test]
    fn a_new_dataset_empties_the_cache() {
        let mut cache = ContextCache::default();
        cache.store(&Filter::default(), Arc::new(hist(0, 0, vec![1], 0)));
        cache.reset();
        assert!(matches!(plan(&cache, &Filter::default()), Scan::Full));
    }

    #[test]
    fn a_stale_scan_is_dropped_and_does_not_fill_the_cache() {
        let mut tracker = FilterTracker::default();
        let mut cache = ContextCache::default();
        let old = tracker.request();
        let new = tracker.request();
        let stale = Arc::new(hist(0, 9, vec![1; 10], 0));
        let old_filter = Filter {
            levels: vec![2],
            ..Filter::default()
        };
        assert!(!accept(&mut tracker, &mut cache, old, &old_filter, &stale));
        assert!(
            matches!(plan(&cache, &old_filter), Scan::Full),
            "a stale histogram must not answer later requests"
        );
        let fresh = Arc::new(hist(0, 9, vec![2; 5], 0));
        assert!(accept(
            &mut tracker,
            &mut cache,
            new,
            &Filter::default(),
            &fresh
        ));
        let Scan::Narrow(held) = plan(&cache, &Filter::default()) else {
            panic!("the current scan fills the cache");
        };
        assert!(Arc::ptr_eq(&held, &fresh));
    }

    #[test]
    fn a_cancelled_scan_returns_nothing_for_either_plan() {
        let data = test_dataset(&rows());
        let cancelled = AtomicBool::new(true);
        let filter = Filter::default();
        assert!(scan(&data.loaded.store, &filter, Scan::Full, &cancelled).is_none());
        let h = Arc::new(hist(0, 9, vec![1], 0));
        assert!(scan(&data.loaded.store, &filter, Scan::Narrow(h), &cancelled).is_none());
        assert!(cancelled.load(Ordering::Relaxed));
    }
}
