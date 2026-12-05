# R1 audit 8a brief: histogram, brush, pivots, groups (new scope only)

Status: `integrate/r1` at `5193a5f` holds all R1 and R1b work. Rules in `AGENTS.md` apply. The audit is read-only for code: you change no file under `crates/`, `tests/` or `docs/` except your own report. You open no window and run nothing on Windows. A second auditor (8b) covers everything else in R1; do not duplicate it.

## Goal

Find defects, spec drift, weak tests and gate misses in the R1b change before it goes to `main`. Judge against `docs/briefs/r1b-histogram-grouping-brief.md`, ADR-027, ADR-010 (query state), `docs/design/v0.1-ui.md` and `docs/09-review-and-v0.1-scope.md`. Scope: `crates/core/src/histogram.rs`, `group.rs`, `pivot.rs`, `filter.rs` changes, their tests, `crates/app` strip, brush, pivots, groups tab, the cache and tracker changes, the R1b tokens in `theme.rs`, and the reports `docs/reports/r1b-*.md`, `benchmarks/r1b-*.md`. Diff base: `git log --oneline 7851683..HEAD -- crates docs/reports benchmarks` (brief commit to head) restricted to those files.

## Checklist (cover each, report "nothing found" explicitly)

1. **Brief compliance:** every in-scope item (A1 to A4, B1, B2) is done; nothing out of scope slipped in (multi-row selection, session or process keys, grouped table, new dependency).
2. **Equivalence:** `filter_with_histogram` narrowed result equals `Store::filter` for the same filter, row for row and in order. Write your own property-style check outside the repo or reason from the code; test ranges inside, outside, partly overlapping, empty, start after end, and rows without time.
3. **Unknown and out-of-range time (ADR-027):** no row without a usable time ever lands in a bucket or at an edge; the count in words is exact; `i64::MIN` and `i64::MAX` and spans near the limits do not overflow (look for any `i64` subtraction outside `i128` or checked math).
4. **Histogram correctness:** bucket boundaries, the last bucket's inclusivity, one known instant, all rows the same instant, empty known prefix; counts sum to the known-row count.
5. **Group counts:** equal to a naive tally for all six keys; `limit`, `other`, `without_value` add up to the result size; sort and tie-break; a result from another store is handled without a panic.
6. **Pivots:** exact equality on stored fields only (nothing inferred from the message); the 5-minute window uses checked arithmetic; a row without time gives the typed outcome and the UI says why.
7. **App logic:** brush to range in UTC and local zones including a daylight-saving shift and the fall-back hour (the app report says the second 01:30 cannot be named; judge whether that is acceptable and say so); Escape and clear; the cache key (time-only change reuses the context scan, any other field change rescans); stale results dropped by the tracker generation; the extra scan after load; the possible "clear does not refilter" issue named in `docs/reports/r1b-app.md` (decide whether it is real, with evidence).
8. **Concurrency:** filter, histogram and group computation run off the UI thread; cancel flag honoured; no result from an old dataset applied to a new one after a second open.
9. **Gates (measure, do not trust the reports):** histogram at 5M (target under 1 ms), `filter_with_histogram` against plain `filter` at 5M, `group_counts` for every key at 5M (under 50 ms), peak RSS growth at 5M at most 2 MiB over the R1 core figure (UI 1,368 MiB plus worker 4 MiB). The app agent did not measure its own gates (`benchmarks/r1b-app.md`): measure the app side too if you can without a window; otherwise say what you could not. Release builds are announced; run the heavy tests under `ulimit -v` and `timeout`; never wait with `pgrep -f`.
10. **Tests:** each new logic path has a test that fails without it. Pick the 10 most important new tests (at least 3 in core, 3 in app), break the code under test, confirm they fail, revert. Report any that still pass. Expected values must be literals from the spec, not copied from output.
11. **Tokens and contrast:** the R1b contrast tests use the WCAG thresholds, not values read from code; check both palettes.
12. **Docs:** `AGENTS.md` layout table, `docs/09`, the design doc match the code.
13. **TWEAK:** `grep -rn "TWEAK:" crates/`; report what you find and judge each (adopt now, adopt later, reject) with evidence and reason.

## Method and output

Run fmt, clippy `-D warnings` and `cargo test --workspace` with `export CARGO_TARGET_DIR="$HOME/.cache/nenrin-target"`. Do not fix anything; for each finding give file and line, severity (blocker, major, minor, note), evidence and a suggested fix. Never claim a result you did not see; say what you could not verify and why. Write `docs/audits/audit-8a-r1b.md` and commit it to your own branch (`audit/r1b`), nothing else. Findings table plus a verdict line: "no blocker" or the list of blockers. Reply with three lines plus the path. Do not end your turn while a build or test runs.
