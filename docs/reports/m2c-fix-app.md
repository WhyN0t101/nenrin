# M2c fix round: app report

Branch `claude/m2c-app-838b38`, after merging `integrate/m2c` (f32730b). Items 2 to 7 of `docs/briefs/m2c-fix-brief.md`, one commit each. No window, no `hyprctl`, no dependency, no core file, no `TWEAK:` line. Break proofs ran as `cargo test --no-run` first, then the test under `ulimit -v 4000000; timeout 60` (the linker needs more than 4 GB, so the limit applies to the test run only).

| Item | Commit subject | Test | Break proof (killed) |
|------|----------------|------|----------------------|
| F1 | FIX: clear the filtering state when the form turns invalid | `tracker::tests::invalid_input_after_a_slow_scan_clears_the_dimming`, `a_stale_result_does_not_clear_the_flag_of_a_newer_slow_scan`, `a_slow_mark_for_a_stale_request_is_ignored` | `invalid()` no longer clears: first test fails; stale-check moved after the clear: second test fails. The generation and `slow` flag moved from `shell.rs` into `FilterTracker` (`tracker.rs`) so the sequence is testable. |
| F7 | FIX: reject typed times that overflow after the zone shift | `tz::tests::typed_time_past_the_i64_limit_after_the_zone_shift_is_rejected_not_wrapped` (`2262-04-11 23:00:00` at UTC-5 is `None`; `18:00:00` is `9_223_369_200_000_000_000`) | checked ops replaced by wrapping ops: fails. |
| F8 | FIX: show out of range in the Time cell for an out-of-range instant | `data::tests::row_cells_show_the_store_fields_the_examiner_expects` (changed: row 1, status `OutOfRange`, now expects `out of range`; row 2 stays `unknown time`) | arm returns `unknown time`: fails. |
| F9 | FIX: read the field underline, error border and dim tokens from the palette | `filterbar::tests::a_field_line_uses_the_palette_tokens_and_errors_win` | token replaced by `AMBER`: fails. The three `#[allow(dead_code)]` are gone; `theme.rs` values unchanged. Error border is drawn when a field has an error. |
| N6 | TEST: bound the event id cap test with an internal max | `form::tests::a_huge_range_is_refused_before_it_allocates` (`max = 10`, `1-11`) | cap check replaced by `if false {`: fails by assertion in under a second, no memory growth. |
| F5 | FIX: show an unreadable source file as a failure, not as missing | `rawxml::tests::an_unreadable_file_is_not_reported_as_missing` | `Io` mapped back to the moved state: fails. |

Changed test: only the F8 expectation above (the audit names the wording).

## Not verified

Window behaviour of F1 and F8 and of the error border; both are added to the pending list in `docs/reports/m2c-app.md` (items 7 and 8). `FilterTracker` is tested as a unit; the shell wiring around it (debounce, spawned tasks) is not.

## Bug found in the window run: slow timer of a finished filter

At 1M rows, typing `4624` in Event ID gave the right result but the status bar stayed on "Filtering" with no `filter N ms`. `run_filter` starts the 150 ms slow timer for every scan; a scan faster than that called `finish()` (slow cleared), then the timer fired `mark_slow` for the same still-current generation and set `slow` with no scan left to clear it. My F1 tests did not cover a timer arriving after `finish`.

Fix (`FIX: ignore the slow timer of a finished filter`): `FilterTracker` remembers the last finished generation and `mark_slow` ignores it. Test `tracker::tests::the_slow_timer_of_a_finished_scan_does_not_set_the_flag` (request, finish, mark_slow, `is_slow()` false). Break proof: removing the `finished` check fails that test; reverted. The three F1 tests still pass. Window re-check pending: repeat the 1M `4624` filter, expect `filter N ms` and no "Filtering".

## Bug found in the window run: Raw XML stuck on "Reading..." after a row change

With the Raw XML tab open, clicking another row left the pane on "Reading the record from the source file..." indefinitely. `Shell::select` reset `raw` to `Idle` and bumped `raw_gen`, but only `set_tab` started a load, so nothing read the new row; `Idle` and `Loading` render the same text.

Fix (`FIX: load Raw XML when the selection changes on the open tab`): the table subscription now receives the window (`subscribe_in`), `select` takes it, and `select` calls `load_raw` when `inspector::raw_load_on_select(tab is Raw XML, selected)` holds. The decision is a pure function. Test `inspector::tests::selecting_another_row_with_the_raw_tab_open_starts_a_load`; break proof: the function returns `false`, the test fails; reverted. The shell wiring itself is not unit-tested. `Idle` is not reachable in the Raw XML view any more (the tab opens through `set_tab`, which loads, and a row change loads), so its text is left as is.

## Bug found in the window run: bench measured the synthetic table

`--bench` with files showed the 5,000,000-row synthetic table at start (`show_table = synthetic || bench`), and the bench started on it at the first 50 ms poll, while the loader was still running. `load_to_table_s` (0.164 s at 1M, 0.438 s at 62k) and the 1200 frames were over the synthetic rows. Both numbers were wrong. Fix (`FIX: bench waits for the complete dataset before measuring`): with files no synthetic table is made; the bench starts on the table built from the finished load, using the load-finished instant the shell records; a failed load quits with a message; the report prints `load_s` and `table_to_first_frame_ms`. Pure `bench::Sequence` (events: table created, load finished, frame drawn) with tests `frames_before_the_load_finished_are_not_counted_and_the_report_separates_the_times` (literals 8.0 s, 7930 ms) and `a_synthetic_table_counts_from_its_creation`. Break proofs: counting without the load condition, and `load_s` taken from the table time, each fail the first test; reverted. Window re-run pending (orchestrator).

## chrono replaced by jiff (RUSTSEC-2026-0543)

`cargo-deny` failed on `chrono` (unmaintained, all versions), which only fires because it was a direct dependency of `nenrin-app`. `crates/app` now uses `jiff` 0.2 (`default-features = false`, features `std`, `tz-system`, `tzdb-zoneinfo`, `tzdb-bundle-platform`: system zone on Linux through the zoneinfo files, on Windows through the system call plus the bundled tz data). `tz.rs` `SystemLocal` reads `TimeZone::system().to_offset(Timestamp)`; the `OffsetProvider` trait is unchanged and the DST tests pass unchanged. `git diff Cargo.lock` removes `chrono` from `nenrin-app` and adds `jiff 0.2.46` there; no package is added (jiff 0.2.46 and its tz crates were already locked; chrono stays as GPUI's transitive dependency). New test `tz::tests::the_system_zone_gives_a_whole_minute_offset_within_a_day` (no host-zone literal; also an out-of-range instant reads as UTC); break proof (fallback and offset altered) fails it, reverted. `cargo deny` is not installed here, so `cargo deny check advisories` was not run. The Windows path of jiff was not built or run.
