//! Time histogram over a [`FilterResult`], and the filter that returns it together with the
//! result. Buckets are counted by binary search on the time-ordered known prefix, so the cost
//! follows the bucket count, not the row count.

use std::sync::atomic::AtomicBool;

use crate::filter::{Filter, FilterResult};
use crate::store::Store;

/// Hard upper bound on the bucket count; larger requests are clamped to it.
pub const MAX_BUCKETS: usize = 4096;

/// Counts of rows per time bucket over the known-time rows of a result.
///
/// With `span = end_ns - start_ns + 1` and `n = counts.len()`, bucket `i` holds the instants
/// `t` with `start_ns + span * i / n <= t < start_ns + span * (i + 1) / n` (integer division
/// in `i128`). `start_ns` is the earliest and `end_ns` the latest instant in the result, so
/// every known row falls in exactly one bucket. No known row: `counts` is empty and both
/// bounds are 0. Rows without an instant are only counted in `without_time`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Histogram {
    pub start_ns: i64,
    /// Inclusive: the latest instant in the result.
    pub end_ns: i64,
    pub counts: Vec<u64>,
    /// Rows of the result with status unknown or out of range.
    pub without_time: u64,
}

impl Histogram {
    /// Inclusive `(from, to)` in ns UTC that selects exactly the instants of bucket `i`
    /// (usable as `Filter::time_range`), or `None` when `i` is out of range. Computed with
    /// the same boundaries as the counts.
    pub fn bucket_range(&self, i: usize) -> Option<(i64, i64)> {
        if i >= self.counts.len() {
            return None;
        }
        let from = self.boundary(i)?;
        let to = self.boundary(i + 1)?.checked_sub(1)?;
        Some((i64::try_from(from).ok()?, i64::try_from(to).ok()?))
    }

    fn boundary(&self, i: usize) -> Option<i128> {
        boundary(self.start_ns, self.end_ns, self.counts.len(), i)
    }
}

/// Start of bucket `i` of `n` over `[start, end]`; `i == n` gives `end + 1`.
fn boundary(start: i64, end: i64, n: usize, i: usize) -> Option<i128> {
    let span = i128::from(end) - i128::from(start) + 1;
    let step = span.checked_mul(i128::try_from(i).ok()?)?;
    Some(i128::from(start) + step / i128::try_from(n).ok().filter(|&n| n > 0)?)
}

impl Store {
    /// Histogram of the known-time rows of `result` in at most `buckets` buckets (clamped to
    /// `1..=MAX_BUCKETS`, and to the number of distinct nanoseconds in the span, so one known
    /// instant gives one bucket). `result` must come from this store.
    pub fn histogram(&self, result: &FilterResult, buckets: usize) -> Histogram {
        let ts = |row: &u32| self.ts_utc_ns.get(*row as usize).copied();
        let known = result.ids.get(..result.known).unwrap_or_default();
        let without_time = (result.ids.len() - known.len()) as u64;
        let empty = Histogram {
            start_ns: 0,
            end_ns: 0,
            counts: Vec::new(),
            without_time,
        };
        let (Some(start), Some(end)) = (known.first().and_then(ts), known.last().and_then(ts))
        else {
            return empty;
        };
        let span = i128::from(end) - i128::from(start) + 1;
        let n = span.min(buckets.clamp(1, MAX_BUCKETS) as i128);
        let Ok(n) = usize::try_from(n) else {
            return empty;
        };
        let mut counts = Vec::with_capacity(n);
        let mut prev = 0;
        for i in 1..=n {
            let Some(edge) = boundary(start, end, n, i) else {
                return empty;
            };
            let rest = known.get(prev..).unwrap_or_default();
            let pos = prev + rest.partition_point(|r| ts(r).is_none_or(|t| i128::from(t) < edge));
            counts.push((pos - prev) as u64);
            prev = pos;
        }
        Histogram {
            start_ns: start,
            end_ns: end,
            counts,
            without_time,
        }
    }

    /// Scans with `filter.time_range` removed, builds the histogram of that wider result, then
    /// narrows the result to the range. The narrowed result equals [`Store::filter`] with the
    /// same `filter`, row for row; the histogram always covers the whole distribution. `None`
    /// when `cancel` was set.
    pub fn filter_with_histogram(
        &self,
        filter: &Filter,
        buckets: usize,
        cancel: &AtomicBool,
    ) -> Option<(FilterResult, Histogram)> {
        let wide = Filter {
            time_range: None,
            ..filter.clone()
        };
        let all = self.filter_cancellable(&wide, cancel)?;
        let histogram = self.histogram(&all, buckets);
        let Some((from, to)) = filter.time_range else {
            return Some((all, histogram));
        };
        let (lo, hi) = {
            let known = all.ids.get(..all.known).unwrap_or_default();
            let ts = |row: &u32| {
                self.ts_utc_ns
                    .get(*row as usize)
                    .copied()
                    .unwrap_or(i64::MIN)
            };
            let lo = known.partition_point(|r| ts(r) < from);
            (lo, known.partition_point(|r| ts(r) <= to).max(lo))
        };
        // In place, so a wide brush does not hold a second copy of the ids.
        let mut ids = all.ids;
        ids.truncate(hi);
        ids.drain(..lo);
        let narrowed = FilterResult {
            known: ids.len(),
            ids,
        };
        Some((narrowed, histogram))
    }
}
