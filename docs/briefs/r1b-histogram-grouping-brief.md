# R1b brief: histogram with brush, inspector pivots, grouping

Status: scope added to the release round by the owner on 2026-12-05 (after `docs/09` §4 amendment for export). Starts after the R1 app agent is merged on `integrate/r1`. Work lands on `integrate/r1` in the same round; audit 8 is split in two (see the end). Rules in `AGENTS.md` and the "Rules for this round" of `docs/briefs/r1-release-brief.md` apply unchanged. Read first: `docs/09-review-and-v0.1-scope.md` §4 (and its 2026-12-05 amendment), ADR-006, ADR-010, ADR-027, `docs/design/v0.1-ui.md`, `docs/findings.md` (A6-07, the 21 to 49 MiB margin), `crates/core/src/filter.rs`, `crates/core/src/store.rs`, `crates/app/src/tracker.rs`, `crates/app/src/filterbar.rs`, `crates/app/src/inspector.rs`.

## Goal

Let the analyst see where events cluster in time, narrow to a burst by dragging on a strip, pivot from one event to related events by exact field equality, and see counts per value of one column with a click-to-filter. All of it reads existing in-memory columns: no new per-row storage, no second permutation, no new dependency.

## Fixed decisions

- Scope names: A1 core histogram, A2 histogram strip, A3 brush, A4 inspector pivots, B1 core group counts, B2 groups panel with click-to-filter. Not in scope: multi-row selection, grouped or reordered table, session and process keys (LogonId, PID, PPID; B3 needs an ADR and a fresh 5M RSS measure), deep XML search, DSL.
- Pivots use exact equality on stored fields only. Anything that would need parsing the message (LogonId, PID) is not offered: that would be silent inference.
- Rows without a usable time (status unknown or out of range, ADR-027) are never placed in a bucket and never stacked at an edge. The strip shows their count in words next to it.
- Gate: peak RSS at 5M must not grow by more than 2 MiB against the R1 core measurement (UI 1,368 MiB plus worker 4 MiB). Measure before and after; a miss is a blocker, report it, do not hide it.

## Part A: core agent (`feat/r1b-core`)

Files: `crates/core/**`, `docs/reports/r1b-core.md`, `benchmarks/r1b-core.md`. Do not touch `crates/app/**`.

1. **Histogram (A1).** `Store::histogram(&FilterResult, buckets) -> Histogram { start_ns, end_ns, counts, without_time }` over the known-time prefix of the result. Compute bucket boundaries with `i128` so a span near the `i64` limits cannot overflow; one known instant gives one bucket; an empty known prefix gives no buckets and `without_time` only. Count each bucket by binary search on the time-ordered result (no row scan), so cost is about the bucket count, not the row count. Bucket count is a parameter (the app uses 1024) with a hard upper bound.
2. **Context result.** The strip must keep showing the whole distribution while a brush narrows the table. Add `Store::filter_with_histogram(&Filter, buckets, &AtomicBool) -> Option<(FilterResult, Histogram)>`: scan with `time_range` removed, build the histogram from that result, then narrow the result to `filter.time_range` by binary search on the known prefix. The narrowed result MUST equal `Store::filter` with the same filter, row for row, including the order and the rule for rows without time. Oracle test over the existing store test data for ranges inside, outside, partly overlapping and empty. Cancel works as in `filter_cancellable`.
3. **Group counts (B1).** `Store::group_counts(&FilterResult, GroupKey, limit) -> GroupCounts { groups: Vec<(label, count)>, other: u64 }`, `GroupKey` = Level, EventId, Channel, Provider, Computer, User. One pass over the result ids; transient memory proportional to the number of distinct values only. Sorted by count descending, ties by label. Rows with no value for the column are reported as a separate `without_value` count, not dropped silently. `limit` caps the returned groups; the rest go to `other`.
4. **Pivot filters (A4, core side).** A small pure function that builds a `Filter` from one row and one pivot (same computer, same user, same provider and event id, time window of 5 minutes either side of the row time, as `i64` nanoseconds with checked arithmetic; a row without a usable time returns a typed "no time" outcome, never a guessed range). Expected filters in tests are literals.
5. **Gates and measurements.** Three readings each, load average recorded, release build announced: histogram at 5M (target under 1 ms), `filter_with_histogram` at 5M against plain `filter` (target: no more than the plain filter plus 2 ms), `group_counts` at 5M for every key on a full result (target under 50 ms), peak RSS at 5M before and after (gate above).
6. Hard rules: no `unwrap`, `expect` or panicking index; malformed-input tests for an empty store, an empty result, a result from another store, a time range with start after end, and out-of-range times near `i64::MIN` and `i64::MAX`.

## Part B: app agent (`feat/r1b-app`)

Starts after Part A items 1 to 4 are on `integrate/r1`. Files: `crates/app/**` except `theme.rs`, `docs/reports/r1b-app.md`, `benchmarks/r1b-app.md`.

1. **Histogram strip (A2).** A strip above the table drawn from `Histogram`: bar height from the counts, the time axis in the displayed zone (UTC or local), a text line "N events without a usable time" when `without_time` is not zero. Computed off the UI thread together with the filter through `filter_with_histogram`, using the existing `FilterTracker` generation so a stale result never replaces a newer one. Empty-result and no-data states in words.
2. **Brush (A3).** Dragging on the strip sets the filter time range (the same field the filter bar uses, shown in the displayed zone); a click on a bar selects its bucket range; a clear control and Escape clear it. The strip keeps showing the whole distribution with the brushed range marked. Keyboard path: the time-range fields of the filter bar stay the accessible way to set the same range.
3. **Inspector pivots (A4).** In the inspector, actions for same computer, same user, same provider and event id, and plus or minus 5 minutes. Each sets the matching filter through the core function. A row without a usable time disables the time pivot and says why in words. Never pivot on anything that is not a stored field.
4. **Groups panel (B2).** A panel listing counts for one chosen column (Level, Event ID, Channel, Provider, Computer, User) for the current result, via `group_counts` off the UI thread; clicking a group adds that value to the matching filter row; "other" and "without value" shown as lines. Respect the filter generation as in item 1.
5. Tokens for the strip, brush, and panel come from the design agent's additions in `theme.rs`; if a token is missing, send the orchestrator a one-line request.
6. Draw tests where the harness allows; unit tests for brush-to-range conversion in both zones (including the daylight-saving shift) with literal expected values, and for a stale histogram being dropped. List every window check as **pending window run** with command and what to look for: strip at 62k and 1M, brush then clear, brush plus text filter, pivot from an event, groups panel click-to-filter, light and dark.

## Part C: design agent (`feat/r1b-design`), small

Files: `crates/app/src/theme.rs`, `docs/design/v0.1-ui.md`, `docs/reports/r1b-design.md`. Add tokens and values for both palettes: strip bars, brushed range, unknown-time text, group-panel bar and row hover. Contrast unit tests from the palette values against the WCAG figures (bars and brush edge at least 3:1 against the surface, text at least 4.5:1). Add the strip, brush, pivots and groups panel to the design doc.

## Done when

fmt, clippy `-D warnings` and tests pass on the merged `integrate/r1`; the oracle test for `filter_with_histogram` passes with a break proof; every gate measured and met or the miss explained; memory gate met; layout table in `AGENTS.md` updated; reports committed with commits, tests, break proofs, skipped items, pending window runs; no new dependency.

## Audit 8 (two auditors, read-only, run after the merge)

- **Audit 8a, new scope only:** histogram, `filter_with_histogram` equivalence to `filter`, `group_counts`, pivots, strip, brush, groups panel, the memory gate, unknown-time handling (no row ever stacked at an edge), time arithmetic at the `i64` limits, stale-result handling.
- **Audit 8b, everything else in R1:** worker and IPC (hostile frames, kill and cap behaviour, no stray worker, Raw XML only through the worker, `InProcess` never used by the app), export (ADR-018 safety, atomic write, refusal rules, manifest truth), F2, F3, F6, N1, N3, T3, window minors, light theme, release and perf workflows (permissions, pinned actions, no auto-publish), `unsafe` inventory, every `TWEAK:` judged.
Both break-prove with memory caps and timeouts, never wait with `pgrep -f`, and write their reports under `docs/audits/`. After the audits: CI dispatch of `release.yml` (dry run) and `perf.yml`, CI on the exact merge commit including the Windows worker test, then the owner's window run on workspace 3 and the Windows run (U7).
