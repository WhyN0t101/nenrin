# M2c app report

Branch `claude/m2c-app-838b38` (includes a merge of `integrate/m2c` with the core items 2, 3 and the user filter). Part B items 1 to 7. fmt, clippy `-D warnings` and `cargo test --workspace` pass (89 app tests). No window was opened; no `hyprctl`. No `TWEAK:` line touched. `crates/core/**` and `theme.rs` untouched.

## Commits

| Commit | Why |
|--------|-----|
| `021123d` ADD: zone-aware time and filter form models | `tz.rs` (offset provider, wall-time parse, DST-aware) and `form.rs` (typed values to core `Filter`, empty-result wording). Adds `chrono` (`clock` only) to `nenrin-app`, orchestrator-approved: DST-aware local offset, std has none. `Cargo.lock` gains only the `chrono` line under `nenrin-app`; no new crate (chrono 0.4.45 was already locked via gpui). |
| `2f80b49` FIX: cancel the load when its handle is dropped | Item 5, T13. |
| `89f5215` ADD: inspector model and zone-aware dataset | `inspector.rs` (Fields, Provenance, Raw XML states), `Dataset` shares the store and swaps result or zone. |
| `a1076c8` CHORE: merge integrate/m2c | Core APIs: `FilterResult::get`, `raw_xml`, `verify_source_file`, `Filter.users`, `*_counts`, `Loaded.fingerprints`. Stubs replaced; `Dataset::id_at` uses `get` (T16, no `rows` use left in the app). |
| `659ba70` ADD: filter bar, inspector with Raw XML, Local zone, rejected non-EVTX open | Items 1 to 4: `filterbar.rs`, `pane.rs`, `rawxml.rs`, shell orchestration, loader rejection. |
| `fbf4b86` ADD: bench load-to-table timing and DST-safe local parsing | Item 6; local-to-UTC fix found by the break proof (earlier instant in a repeated hour failed east of UTC). |
| `5c8740b` DOCS: layout table and M2c app measurements | `AGENTS.md` table, `benchmarks/m2c-app.md`. |

## Item by item

1. **Filter bar** done: text (150 ms debounce), From/To in the displayed zone with red-line message, Level, Event ID list and ranges, Channel, Provider, Computer, User, Clear all, empty state with per-filter buttons, amber underline plus count (`Channel (2)`). Tests: `form::*` (9), `tz::*`. Filters run on a background task; a newer request makes older results stale and they are dropped on arrival (the scan itself is not interruptible, core has no cancel token). Slow filter (over 150 ms) dims the table to 60 % and shows "Filtering" in the status bar; the status bar shows the last filter time.
2. **Inspector** done: Fields, Provenance, Raw XML with "Source file not found / changed since ingest", Choose file, Verify hash (size then SHA-256 before any read). Unknown or out-of-range time shows the raw FILETIME and words ("Out of range: before 1677-09-21"). Tests: `inspector::*`, `rawxml::*` (real fixture round trip, missing file, wrong file).
3. **Local zone** done: Ctrl+Shift+T and a title-bar button; column header names the zone; stored `i64` ns untouched. Tests: `tz::*` (Eastern and Berlin 2024 transitions with literal expected instants), `data::the_time_cell_is_shifted...`.
4. **Non-EVTX open** done: a load with an empty store and a failed report is `Finished::Rejected`; view, filter and selection stay, the status bar says why. Tests: `loader::a_file_that_is_not_evtx_is_rejected...`, `one_good_file_among_junk_still_loads`.
5. **Drop for LoadHandle** and `get` done. Test `loader::dropping_the_handle_cancels_the_running_load`.
6. **`--bench`** prints `load_s` (process start to the complete dataset) and `table_to_first_frame_ms` plus the existing frame count. The first version of this item was wrong: it printed `load_to_table_s` taken on the synthetic table that `--bench` created at start, so its 0.164 s (1M) and 0.438 s (62k) readings and the frames behind them did not measure the loaded data. Corrected by `FIX: bench waits for the complete dataset before measuring`; see `benchmarks/m2c-app.md`. A6-04 re-run: see `benchmarks/m2c-app.md` (unexplained; run-to-run noise 10 to 12 % exceeds the P1 delta). Release build announced there.
7. **Draw tests**: none added. The app has no draw-test harness (the M2b report removed its `test-support` draw test because it survived a break). View code is thin; logic is in `form`, `tz`, `inspector`, `rawxml`, `data`, `table` and covered there.

## Break proofs (flip, run, restore)

All killed: tz repeated-hour `min` to `max` (also after the fix), tz gap branch, `to_wall_ns` sign, form range cap, form open-ended range, loader rejection check, table keep-or-drop selection, inspector out-of-range side, rawxml Missing to Changed, bench table-ready origin, data zone shift, Drop cancel. Two **survived at first** and led to changes: the repeated-hour test passed only because the `min` branch was unreachable (fixed `utc_from_local`, added Berlin test); the zone shift in `data.rs` had no test (added `the_time_cell_is_shifted...`).

## Skipped, with reasons

- Inspector resize (300 to 640 px), collapse below 1100 px, Esc and `/` key map, in-pane Raw XML search, XML tag colouring, `DatePicker` calendar, `Spinner` widget (text "Filtering" instead), per-value copy on hover (Copy button is always visible). Not in the brief list; design details for a later round.
- Fields tab shows the two flags core defines (Recovered, Partial parse); the other four in the design do not exist in `EventFlags`.
- User filter matches the interned user name without the domain, as core does; the pick list shows names without domain.
- Zone toggle keeps typed From/To text and reads it in the new zone (the placeholder names the zone); it re-runs the filter.
- A6-04 two-commit comparison (needs two release builds).
- docs/09 section 5 not edited (not in my file list).

## Not verified

Anything that needs a window: layout, Combobox behaviour with long lists (virtualisation unverified, design section 12), whether selecting in a combobox emits `Change` once, `clear_selection` events, stale-result handling in practice, the empty-result overlay position, focus and key bindings (F10, Ctrl+Shift+T), file dialog in Choose file. `Zone` on a host without a readable zone data falls back to offset 0.

## Pending window runs (all on workspace 3, owner present)

Build first: `export CARGO_TARGET_DIR="$HOME/.cache/nenrin-target"; cargo build --release -p nenrin-app`, binary `$CARGO_TARGET_DIR/release/nenrin`, absolute paths for samples.

1. Filter at 1M: `nenrin --out /tmp/f.txt <17 x /abs/tests/samples/security_big_sample.evtx>`; type `4624` in Event ID, then a word in the text search, pick a Channel; look for status bar `filter N ms` (target under 60 ms for simple ones), no freeze while typing, dimming only on slow filters, empty state and its buttons with `9999999`.
2. Inspector and Raw XML: open `/abs/tests/fixtures/evtx/new-user-security.evtx`, click a row, check Fields, Provenance (full SHA-256, mtime), Raw XML (note `Rendered from chunk C, record R`); copy the file elsewhere, delete the original path, reopen the Raw XML tab (moved state), Choose file with the copy (accepted), with another evtx (refused in words).
3. Window close during load (T13): open the 1M set, close the window within 2 s; the process must exit within a second (`pgrep nenrin` empty).
4. `--bench` first frame: `nenrin --bench --out /tmp/b62.txt /abs/tests/samples/security_big_sample.evtx` and the 17-file 1M set; read `load_s` (expect about 8 s at 1M, as `perf_load_to_dataset`), `table_to_first_frame_ms`, `frames`, `first_paint_s`.
5. Local time: Ctrl+Shift+T on a loaded file; the header reads `Time (Local)`, times shift by the host offset, the inspector shows Local with the offset.
6. Non-EVTX open: Ctrl+O a text file; the table and selection stay, the status bar says `is not a readable EVTX file`.
7. Filter dimming clears after an invalid entry (audit 7 F1): load a file, enter a slow filter (text at 1M), then type a bad Event ID (`x`) before it ends; the table must return to full opacity and the status bar must not say "Filtering".
8. Out-of-range row cell (audit 7 F8): a row whose time is out of range shows `out of range` in the Time column, and the inspector shows the raw FILETIME with the side (before 1677 or after 2262).
9. Raw XML across rows (fix round): select row A, open Raw XML, click row B: B's XML appears. Then move the source file away and click row C: the "Source file not found" state appears.
10. After the slow-timer fix: repeat the 1M `4624` filter; the status bar shows `filter N ms` and no "Filtering".
