# R1b core report

Branch `feat/r1b-core`, from `integrate/r1` (brief: `docs/briefs/r1b-histogram-grouping-brief.md`, Part A). No new dependency, no `unsafe`, no `TWEAK:` line, no app file touched.

## API (all in `nenrin-core`)

### `nenrin_core::histogram`

```rust
pub const MAX_BUCKETS: usize = 4096;

pub struct Histogram {
    pub start_ns: i64,      // earliest instant in the result
    pub end_ns: i64,        // latest instant in the result (inclusive)
    pub counts: Vec<u64>,   // one per bucket; empty when no row has an instant
    pub without_time: u64,  // rows with status Unknown or OutOfRange
}
impl Histogram {
    /// Inclusive (from, to) selecting exactly bucket i; None when i >= counts.len().
    pub fn bucket_range(&self, i: usize) -> Option<(i64, i64)>;
}
impl Store {
    pub fn histogram(&self, result: &FilterResult, buckets: usize) -> Histogram;
    pub fn filter_with_histogram(
        &self, filter: &Filter, buckets: usize, cancel: &AtomicBool,
    ) -> Option<(FilterResult, Histogram)>; // None only when cancelled
}
```

- Bucket i of n covers `start + span*i/n <= t < start + span*(i+1)/n`, `span = end - start + 1`, integer arithmetic in `i128`. The latest instant lands in the last bucket.
- `buckets` is clamped to `1..=MAX_BUCKETS` and to `span`, so one known instant (or `span` smaller than the request) gives fewer buckets, never empty ones. No known row: `counts` empty, bounds 0.
- Rows without an instant appear only in `without_time`; never in a bucket.
- Cost is about `buckets` binary searches; no row scan.
- `bucket_range` is an addition beyond the brief's list: the app needs the same boundaries to turn a clicked bar into a `Filter::time_range`; computing them twice would drift.
- `filter_with_histogram`: the histogram covers the result without `time_range`; the returned result equals `Store::filter(filter)` row for row (asserted with `==` on `FilterResult`). The narrowing is in place (no second copy of the ids).
- `result` must come from this store; a foreign result never panics (unknown ids sort as the earliest instant, group as no value).

### `nenrin_core::group`

```rust
pub enum GroupKey { Level, EventId, Channel, Provider, Computer, User }
pub struct GroupCounts {
    pub groups: Vec<(String, u64)>, // at most `limit`; count desc, ties by label (text order)
    pub other: u64,                 // rows in groups beyond `limit`
    pub without_value: u64,         // rows with no value in the column
}
impl Store {
    pub fn group_counts(&self, result: &FilterResult, key: GroupKey, limit: usize) -> GroupCounts;
}
```

Labels: `Level` and `EventId` are the decimal number (the form `Filter::levels` and `Filter::event_codes` take); the others are the stored string, usable as is in `Filter::channels`, `providers`, `hosts`, `users`. `Computer` is the `hosts` column, `User` the `users` column. `groups`, `other` and `without_value` add up to `result.count()`. The ordering of numeric labels is textual ("10" before "9"). One pass over the ids; memory is one counter per distinct value.

### `nenrin_core::pivot`

```rust
pub const WINDOW_NS: i64 = 300_000_000_000;
pub enum Pivot { SameComputer, SameUser, SameProviderAndEvent, TimeWindow }
pub enum PivotError { NoTime, NoValue }   // thiserror; Display text is plain words
pub fn pivot_filter(row: &RowView<'_>, pivot: Pivot) -> Result<Filter, PivotError>;
```

`SameComputer` sets `hosts`, `SameUser` sets `users`, `SameProviderAndEvent` sets `providers` and `event_codes`, `TimeWindow` sets `time_range = (t - WINDOW_NS, t + WINDOW_NS)`. Nothing else is set; the app merges it into the current filter. `NoTime`: status Unknown or OutOfRange, or the window would pass the `i64` range (checked arithmetic, never clamped). `NoValue`: the row has none of the needed field(s). Only stored fields; nothing is parsed from the message.

## Items

1. Histogram: `histogram_buckets_follow_the_documented_boundaries`, `histogram_matches_a_naive_bucket_assignment`, `bucket_ranges_tile_the_span_and_select_their_own_counts`.
2. `filter_with_histogram`: oracle `filter_with_histogram_equals_filter_row_for_row` (600 random filters, ranges before, after, partly overlapping, inverted, none; asserts equal result, equal Desc order, histogram equal to that of the range-free filter; counts empty and non-empty results).
3. `group_counts`: `group_counts_sort_by_count_then_label_and_split_limit_and_missing`, `group_counts_match_a_naive_tally_of_a_filtered_result` (all six keys).
4. Pivots: `pivots_build_literal_filters_from_stored_fields` (literals), `a_row_without_a_usable_time_has_no_time_pivot`, `a_window_that_would_pass_the_i64_limits_is_no_time_not_clamped`, `a_missing_field_gives_no_value`, `a_pivot_filter_selects_the_source_row_and_only_equal_rows`.
5. Gates: `benchmarks/r1b-core.md` (release build announced there). Harness: `r1b_scale` in `crates/core/tests/store_scale.rs` (ignored).
6. Hard rules, no `unwrap`/`expect`/indexing in new code (crate lints). Malformed input: `histogram_survives_an_empty_store_an_empty_result_and_a_foreign_result`, `group_counts_survive_an_empty_store_an_empty_result_and_a_foreign_result`, `filter_with_histogram_on_an_empty_store_is_empty`, `a_range_with_start_after_end_narrows_to_nothing`, `a_span_over_the_whole_i64_range_does_not_overflow`, `narrowing_drops_rows_without_time_and_keeps_extreme_instants`, `filter_with_histogram_stops_when_cancelled`.

New file: `crates/core/tests/histogram_group_pivot.rs` (22 tests, all in this file). `filter.rs` changed only to make `FilterResult` fields `pub(crate)`. `AGENTS.md` layout table lists `histogram`, `group`, `pivot`.

## Break proofs

Each change below was applied alone, `cargo test --test histogram_group_pivot` run, and the change reverted. All 18 broke at least one test, except the one noted.

- histogram: bucket edge `<` to `<=`; narrowing `<= to` to `< to`; `< from` to `<= from`; narrowed `known` set to 0; `time_range` not removed before the scan; bucket count not limited by `span`; clamp to `MAX_BUCKETS` removed; `bucket_range` end without `- 1`; `without_time` forced to 0.
- group: tie-break by label removed; `skip(limit)` to `skip(limit + 1)`; missing value not counted; `NO_LEVEL` not filtered; `ABSENT` not filtered.
- pivot: window 5 minutes to 5 ms; `checked_add` and `checked_sub` each replaced by wrapping; event id missing replaced by 0; `has_instant` check removed.
- Survivor, fixed: the `has_instant` removal first still passed, because the test rows used `i64::MIN`, which overflows `checked_sub` anyway. The test now uses a mid-range time with status Unknown or OutOfRange and fails on the break.

## Measurements

See `benchmarks/r1b-core.md`. Histogram 0.4 to 0.8 ms (met). `group_counts` 8 to 16 ms for every key (met). Peak RSS growth +0 from `histogram` and `filter_with_histogram`, +1 MiB overall (met). **Missed**: `filter_with_histogram` with a time range costs a full scan (about +21 ms against plain `filter` at a 10 percent range); with no range or a range that does not shorten the scan it is +0.3 to 0.4 ms. Decision needed, see the benchmark file.

## Checks

`cargo fmt --all -- --check`, `cargo clippy -p nenrin-core --all-targets -- -D warnings`, `cargo test -p nenrin-core`: pass (run under `ulimit -v`).

## Not done or not verified

- Workspace-wide clippy and tests (app crate untouched, not built here).
- Group counts and histogram on a store whose rows are not roughly time-ordered at 5M (the replicated sample is time-ordered); memory access could be slower there.
- `tests/samples/security_big_sample.evtx` was copied into the worktree (gitignored) to run the benchmark.
