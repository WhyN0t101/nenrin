# P1 app report

Branch `claude/p1-app-64036e`, base `c7818ec`. Steps 1 to 5 of the brief (Part B) are done; step 5 after merging `integrate/p1`.
Numbers and commands: `benchmarks/p1-app.md`.

## Commits

| Commit | Reason |
|--------|--------|
| `f0e2535` UPDATE: show EVTX level 0 as Information with LogAlways tooltip | Owner decision 2026-12-04. The app reads `RowView::level()`; core is unchanged (`Severity::from_evtx_level(Some(0))` stays `Unknown` there). |
| `12c0643` UPDATE: build the table dataset on the loader thread | `Dataset::new` (copy of the full time order, 6 to 9 ms at 1M rows) ran on the UI thread when the load finished. The loader thread now sends an `Arc<Dataset>`; the shell only swaps it in. The unused `LoadHandle::paths` copy is gone. Also adds the ignored measurement harness. |
| `f1c179b` TEST: repeat opens in the RSS harness to show the retention plateau | Evidence that RSS growth after reopening is bounded allocator retention, not a leak. |
| `123ec9a` DOCS: add P1 app benchmark and report | Steps 1 to 4. |
| UPDATE: find the selected row with Store::position_of on a sort flip | Replaces the full-order copy and linear scan in `Dataset::position_of` with the core binary search; adds the 1M flip test and flip benchmark. |
| this commit | Step 5 numbers and report. |

Release builds: every number in `benchmarks/p1-app.md` comes from
`cargo test -p nenrin-app --release perf_ -- --ignored --nocapture --test-threads=1`.

## Results (details in the benchmark file)

| Item | Before | After |
|------|--------|-------|
| Load to table-ready dataset, big sample | 608 to 645 ms (load 8.1) | 479 to 502 ms (load 4.1); difference is machine load, the loader dominates |
| Load to table-ready dataset, 1M set | 7,798 to 8,084 ms (load 5.8 to 7.1) | 8,133 to 8,448 ms (load 3.2 to 3.7); same reading |
| UI-thread work when a load ends, 1M set | 6.4 to 9.3 ms | none |
| Sort flip, 1M rows, selected row's new position | 0.89 to 1.44 ms | 0.15 to 1.55 µs |
| RSS after open / second open / cancel, 1M set | 330 / 371 / 371 MiB | no app change; plateau about 560 MiB after six opens, glibc retention (below) |

Memory finding (audit 5 finding 13): with `GLIBC_TUNABLES=glibc.malloc.mmap_threshold=131072`
RSS stays at about 305 MiB across six opens and falls to 6 MiB on close, so the app frees
everything. With glibc defaults the dynamic mmap threshold keeps freed arena memory: about
560 MiB plateau at 1M rows. Fixing it needs one `mallopt` call at start (an `unsafe` exception;
the crate forbids `unsafe`) or the tunable in the launcher. **Accepted by the owner (2026-12-04): no `mallopt`; the plateau stays.**

## Tests

New: `table::tests::level_zero_reads_information_with_log_always_in_the_tooltip`
(`crates/app/src/table.rs`). Expected values are literals from the owner decision:
cell text `"Information"`, tooltip contains `"LogAlways"`. Helper
`data::test_dataset_at_level` builds the level 0 event; `test_dataset` now calls it with
level 4, as before.

Break proof: changing the detection in `data::row_text` to `view.level() == Some(99)` made the
test fail (`left: "Unknown"`, `right: "Information"`); reverted. No surviving test.

Changed: `loader::tests::opening_a_file_leaves_its_hash_size_and_mtime_unchanged` and
`two_files_load_into_one_store_with_one_report_each` read `loaded.loaded.store` /
`loaded.loaded.reports` because the handle now returns a `Dataset`; assertions unchanged.

Measurement harness (ignored, no assertion on numbers): `loader::tests::perf::perf_load_to_dataset`,
`loader::tests::perf::perf_rss_open_reopen_cancel`. The second asserts the cancelled load
ends in `LoadError::Cancelled`.

Gates before each commit: `cargo fmt --all`, `cargo clippy -p nenrin-app --all-targets -- -D warnings`
(clean), `cargo test -p nenrin-app` (48 passed, 2 ignored).

New (step 5): `table::tests::selection_follows_the_event_across_a_flip_at_one_million_rows`.
Literals: ascending position 123,456 maps to 999,999 - 123,456 = 876,543 descending and back.
Break proof: passing `SortDir::Asc` instead of `dir` to `Store::position_of` failed it
(`left: Some(123456)`, `right: Some(876543)`); reverted. Measurement:
`table::tests::perf_flip_at_one_million_rows` (ignored). Gates after step 5: 49 passed, 3 ignored, clippy clean.

## Pending window runs (orchestrator, workspace 3, owner present)

Build once: `export CARGO_TARGET_DIR="$HOME/.cache/nenrin-target"; cargo build -p nenrin-app --release`.
Three runs each; note the load average (`cat /proc/loadavg`) before each run.

1. Big sample, first paint, frame interval, RSS with the window, load to first frame:

   ```
   hyprctl eval 'hl.dispatch(hl.dsp.exec_cmd("sh -c \"timeout 90 '$CARGO_TARGET_DIR'/release/nenrin tests/samples/security_big_sample.evtx --bench --out /tmp/nenrin-p1-big.txt\"", { workspace = "3 silent" }))'
   ```

   Read `first_paint_s` (load included: time from start to the first frame of the table),
   `frame_ms_p50/p95/p99` (expect about 16.7 ms), `rss_mib` and `peak_rss_mib` (no-window figure: about
   330 MiB at 1M, so expect well under that here). Screenshot of the loaded table.

2. 1M set (same file 17 times), same keys:

   ```
   hyprctl eval 'hl.dispatch(hl.dsp.exec_cmd("sh -c \"cd '$PWD' && timeout 120 '$CARGO_TARGET_DIR'/release/nenrin $(for i in $(seq 17); do printf \"tests/samples/security_big_sample.evtx \"; done) --bench --out /tmp/nenrin-p1-1m.txt\"", { workspace = "3 silent" }))'
   ```

   Look for: no frame over 33 ms in the frames right after the table appears (the 6 to 9 ms
   dataset step is no longer on the UI thread), `first_paint_s` near 8.5 s plus first frame.

3. Level 0 wording: open `tests/samples/security_big_sample.evtx` normally, check the Level
   column says "Information" for Security events and hovering it shows
   "Information (EVTX level 0, LogAlways)". Screenshot with the tooltip.

4. RSS after reopen with the window: open the 1M set, then open it again with Ctrl+O, then
   start a third open and press Cancel; read `grep VmRSS /proc/$(pgrep -x nenrin)/status`
   after each step. Expect the no-window pattern (about 330, then up to about 560 MiB).

## Skipped or not verified

- No window was opened. Every window number above is pending.
- The core loader time (over 99 % of load) is core work and outside this file list.
- The memory retention is not fixed; accepted by the owner. macOS and Windows allocators
  were not measured.
- Load averages were 3 to 8 during the runs because other agents were building; the
  before and after totals are therefore not comparable to each other beyond "loader
  dominates". The UI-thread figure is exact either way (the step no longer runs there).
- Flip not measured at 5M rows in the app (core benchmark covers the method).
