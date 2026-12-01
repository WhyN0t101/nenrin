# Report: gpui-spike, M2b Part B (header defect, slice U2 real data)

Branch `claude/gpui-spike-0f9d6d`, merged from `integrate/m2b`. Nothing pushed. fmt, clippy `-D warnings`, 47 tests pass (`cargo test -p nenrin-app`).

## Commits
- 9108e41 ADD: open EVTX files and show real events in the table (U2). `loader.rs` (background thread over `nenrin_core::load::load_evtx`, cancel, progress), `data.rs` (store rows to table text, `FilterResult` paging), `table.rs` (Source enum, sort keeps unknown times last, selection follows the event, display-width truncation), `shell.rs` (Open button and Ctrl+O via `cx.prompt_for_paths`, progress and Cancel in the status bar, errors keep the previous state, issues button and panel, `{shown} of {total} · memory · UTC`), `main.rs` (`nenrin FILE...`).
- c2427be FIX: re-render the table after layout changes so the Message header shows.
- c404f54 FIX: say 1 issue, not 1 issues.
- 1858d9f ADD: `--bench` with files starts once the table is loaded.
- 36bf727 DOCS: screenshots and notes (`benchmarks/m2b-real-data.md`).

## Header defect
Cause: the toolkit header draws only columns that fit the table bounds of an earlier frame (`table/state.rs:2285-2330`); a table created at the window's first size keeps a stale range and loses the last header. Evidence: synthetic table created at start, blank; same table created 300 ms later, present; tables created after a load, present; fixed by re-notifying the table for four frames at start and after window resizes (`m2b-header-before/after.png`). A single re-notify did not work. Exact toolkit values not logged (private fields). No automated test: a `test-support` draw test drew all eight headers with and without the fix (it survived the break), so I removed it and the dev-feature; the fix has no test.

## Tests, new and changed, with breaks
| Test | Requirement (source) | Break | Result |
|------|----------------------|-------|--------|
| `data::instants_print_with_seven_fraction_digits` | Plan 3.2: 27-char time, 100 ns ticks; value from the FILETIME arithmetic 1_704_067_200 s + 123_456_700 ns | tick size 100 to 1000 ns | failed |
| `data::instants_before_1970_floor_toward_the_past` | One tick before the epoch is 23:59:59.9999999 (calendar fact) | `rem_euclid` to `%` | failed |
| `data::account_joins_domain_and_user_with_a_backslash` | Plan 3.2 `DOMAIN\user` | swap order | failed |
| `table::wide_characters_count_two_cells...` | Audit 4 finding 10, plan 3.3 | drop the CJK range | failed |
| `table::unknown_times_stay_last_in_both_directions` | Plan 3.6, M2a decision 1 | `set_dir` ignores the direction | failed |
| `table::selection_follows_the_event_across_a_sort_flip` | Audit 4 finding 9 | skip updating `selected` | failed (2 tests) |
| `table::a_row_without_an_instant_reads_unknown_time` | Plan 3.2 | `has_instant` forced true | failed |
| `table::synthetic_selection_follows_a_flip_too` | Audit 4 finding 9 | synthetic position not reversed | failed |
| `loader::opening_a_file_leaves_its_hash_size_and_mtime_unchanged` | Hard rule 1, ADR-028 | append a byte to the input in the loader thread | failed |
| `loader::a_missing_file_ends_in_an_error_not_a_hang_or_panic` | M2b brief: errors shown, no hang | drop the result send | failed |
| `loader::two_files_load_into_one_store_with_one_report_each` | M2a core loader contract | load only the first path | failed |
| `shell::thousands_are_grouped`, `shell::memory_uses_decimal_megabytes_then_gigabytes` | Plan status bar example `4,218,771`, `1.1 GB` | group by 4; GB threshold doubled | failed, failed |
| `shell::one_issue_is_singular` | Audit-visible wording | singular on 2 | failed |
| `main::bare_arguments_are_files_to_open_in_order` | M2b brief: `nenrin FILE...` | drop files | failed |
| Changed: `table::level_column...`, synthetic row tests (event id now `Option`) | unchanged requirements | not re-broken | n/a |

Survivors: none among the tests above. The header draw test was removed because it survived. Note: the evidence break appended a byte to the committed fixture `tests/fixtures/evtx/new-user-security.evtx`; I restored it with `git checkout` and `git status` is clean.

## Window checks done (before the headless output was withdrawn)
Screenshots in `benchmarks/m2b-*.png`: empty state, loading status with Cancel (`19 MB of 31 MB · 38,953 events`), `security.evtx` (2,261 events, header incl. Message), two files (`+1 · 2,278 events`, `1 issue`). All windows closed afterwards.

## Pending window run (owner on workspace 3)
1. `nenrin tests/samples/security.evtx` then keys: `j`/`k`, `g g`, `G`, `Ctrl+C` (8 tab-separated fields), click a row, click the Time header and see the same event keep the bar; unknown-time rows (none in these samples) last.
2. Issues button: click `1 issue`; the panel lists code, source, chunk/record, message; Close returns to the table.
3. `Ctrl+O` and the Open button: the portal dialog appears, several files allowed, Cancel in the dialog changes nothing.
4. Open a non-EVTX or missing path from the command line: status bar shows `Could not open: …`, Dismiss clears it.
5. Cancel during a load of `security_big_sample.evtx`: returns to the previous state without a message.
6. First paint and frame numbers for real data, three runs, command in `benchmarks/m2b-real-data.md` (not measured; the bench-with-files code was built only as far as clippy and tests).
7. Header after a manual window resize: Message header stays.

## Deviations and not done
- Level cells read `Unknown` for Security-log events (EVTX level 0); correct, but visually uniform.
- Finding 8 (`⏎` muted) not done (needs a text-run element). Finding 11 satisfied: data pages through `FilterResult`, `source_index` only serves synthetic rows.
- Memory shows a dash off Linux (documented shortcut); no Windows run.
- Several-files order is the command-line or dialog order; the same file twice loads twice (core behaviour).
- `AGENTS.md` layout row for `crates/app` needs `data.rs` and `loader.rs` (orchestrator).
- Not verified: Windows, all interactive behaviour in the pending list, real-data frame rate, the prompt on Hyprland.
