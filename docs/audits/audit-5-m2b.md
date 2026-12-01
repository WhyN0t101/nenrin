# Audit 5: M2b (`integrate/m2b` at `3ac7896cad3c9adb4d7065876d56492559eb289c`, comprehensive tier)

Auditor: Audit Agent 5, read-only. SHA verified with `git rev-parse integrate/m2b` (equal to the pin). Baseline `main` = `ea66f5e` (merge base). This file is the only repository file created; nothing is committed. No window, no `hyprctl`, no app run, no release build, no ignored benchmark. Break tests ran in a `git archive 3ac7896` copy (scratchpad `audit5/w`, samples symlinked in). `git status` of the repository stayed clean.

Classification used: **measured** (I ran it), **documented mechanism** (read in source or spec), **folklore**, **unverified**.

## 1. Verdict

**Merge after small fixes.** No blocker for evidence safety: nothing in the app opens a user-named file for writing (except the pre-existing `--out`, finding 7), the loader goes through the core guard, and the time arithmetic is correct (section 4). Three fixes are cheap and should go in before `main`: finding 1 (the store-to-text conversion has no test; four breaks of it pass), finding 2 (`std::env::args()` panics on a non-UTF-8 file name, measured), finding 4 (a loader-thread panic is reported as a silent "cancelled").

Per-commit exceptions:

| Commit | Exception |
|---|---|
| `9108e41` ADD open EVTX files (U2) | findings 1, 2, 3, 4, 6, 8, 11 |
| `c2427be` FIX re-render the table | subject is 73 characters (limit 72); fix has no automated guard (finding 5) |
| `36bf727` DOCS screenshots | wording claims not backed by an artifact (finding 12) |
| `11204da`, `0fd5b51`, `69a0ed2`, `fe3e6de`, `c404f54`, `1858d9f`, `e995c9c`, `3ac7896`, `2246b45` | none |
| merges `91d38d0`, `bfb8c7c`, `4effdd7` | subject type `Merge` is not in the allowed list (accepted before, audit 3 F14) |

Gates I ran: `cargo fmt --all -- --check` ok; `cargo clippy -p nenrin-core --all-targets -- -D warnings` ok; `cargo test -p nenrin-core` 82 tests pass (40 + 6 + 15 + 13 + 8; 2 ignored), equal to the core report; `cargo test -p nenrin-app --bins` 47 pass, equal to the app report. App clippy not run.

## 2. Testing-rules conformance

Method: one mutation per run, only that mutation applied, `cargo test --no-fail-fast`, file restored and touched. 46 mutations in total (core 15, app 31 incl. variants). "Expected value" classes: **spec** (plan, ADR, brief, calendar fact), **independent** (my own calculation), **code** (taken from running the code).

| Test | Expected value from | Break made | Result |
|---|---|---|---|
| `load::cancel_during_file_one_stops_before_file_two_is_opened` | brief item 1, audit 4 f3 (spec) | removed `cancel` from the `tick` check | fails (only this test) |
| `load::cancel_raised_by_the_last_progress_call_still_cancels` | audit 4 f3 (spec) | removed the post-loop cancel check | fails (only this test) |
| `load::progress_issue_count_matches_the_reports` | audit 4 f4 (spec); count equals the report sum | (a) `issues: 0`; (b) no `totals.issues +=` after a file; (c) live part `base.issues` only | fails all three |
| `load::source_ix_is_u16_so_65536_sources_fail_before_any_io` | `u16` range (spec) | limit `> 100_000` | fails |
| same | | limit `>= 65_535` (rejects the largest allowed list) | **survives** (finding 11a) |
| `load::the_same_path_twice_loads_twice_with_two_source_ix` | decision recorded in the test | (a) `source_ix: 0` always; (b) skip duplicate paths | **fails both**. The core agent's "not proven by a break" is out of date: a dedupe or a constant `source_ix` fails it. It also fails `two_files_load...` under (a) |
| `load::empty_path_list_gives_an_empty_store_and_no_progress` | brief item 1 | extra `progress(totals)` before the loop | fails |
| `store_filter::final_sigma_in_the_message_matches_a_plain_sigma_query` | brief M2a item 3, `ΟΔΟΣ` / `οδοσ` (spec) | message side `message.to_lowercase()` | fails |
| removed `lib::version_is_set`, `model::flags_insert_and_contains` | | see below | no requirement lost |
| `data::instants_print_with_seven_fraction_digits` | FILETIME arithmetic (independent; python in section 4) | `NANOS_PER_TICK` 100 to 1000 | fails (with the next test) |
| `data::instants_before_1970_floor_toward_the_past` | calendar fact | `rem_euclid` to `%`; `div_euclid` to `/`; tick 1000 | fails all three |
| `data::account_joins_domain_and_user_with_a_backslash` | plan 3.2 `DOMAIN\user` | swap order | fails |
| `table::unknown_times_stay_last_in_both_directions` | plan 3.6, M2a decision 1 (spec; sorted order written by hand) | `key_at` ignores `dir`; `id_at` reverses the whole list | fails both |
| `table::selection_follows_the_event_across_a_sort_flip` | audit 4 f9 | `select` stores no key; no `reselect`; `selected` kept; `position_of` always Asc | fails all four (`synthetic_selection...` also fails on two of them) |
| `table::wide_characters_count_two_cells_and_combining_marks_none` | plan 3.3, audit 4 f10 | drop CJK range; drop combining range | fails both |
| `table::a_row_without_an_instant_reads_unknown_time` | plan 3.2 | (a) `UNKNOWN_TIME` changed to `"1601-01-01"`; (b) `!= Unknown` instead of `has_instant()` | **survives both** (finding 1): expected value is `crate::data::UNKNOWN_TIME`, i.e. the code's own constant, and `OutOfRange` is not tested |
| `loader::opening_a_file_leaves_its_hash_size_and_mtime_unchanged` | hard rule 1, ADR-028 | (a) append a byte before the load; (b) set mtime before the load; (c) append a byte after the load (the core guard cannot see it); (d) set mtime after the load | fails all four. (c) and (d) prove that the test's own before/after comparison works, not only the core guard |
| `loader::a_missing_file_ends_in_an_error_not_a_hang_or_panic` | brief item 2 | agent's break (drop the send) not repeated; `Disconnected` arm changed to `None` | the `Disconnected` arm (thread died) **survives**: untested (finding 4) |
| `loader::two_files_load_into_one_store_with_one_report_each` | core loader contract | load only the first path; never update progress | fails both |
| `shell::thousands_are_grouped`, `memory_uses_decimal_...` | plan status bar example | group by 4; GB threshold doubled; MB as 1,048,576 | fails (3 of 3) |
| `shell::one_issue_is_singular` | wording | `count <= 2` for the singular | **survives**: only 1 and 1200 are asserted (finding 11b) |
| `main::bare_arguments_are_files_to_open_in_order` | brief item 2 | drop the file | fails |
| Untested code, probed to see | | `Dataset::issue_total` multiplied by 0 | **survives** (no test, finding 11c) |
| Untested code, probed to see | | `row_text`: user/domain swapped; event id dropped; time formatted as epoch | **all survive** (finding 1) |
| Flag getters (removed test) | | `contains` always true; `insert` no-op; `insert` overwrites; bit collision | each fails 2 to 3 other tests (`golden_new_user_security`, `reserved_event_code...`, fixtures test). The requirement lives in tests that remain |

**Survivors: 9 mutations in 6 places** (65,535 boundary; `UNKNOWN_TIME` constant; `OutOfRange` display; `Disconnected` arm; `issue_label(2)`; `issue_total`; and three `row_text` field mutations). The app agent's claim "no test survived" holds only for the mutations the agent chose; it is false for the code the new tests do not reach (`row_text`, `issue_total`, the dead-thread arm) and for the `issue_label` boundary (my `<= 2` mutant passes; the agent's "singular on 2" mutant must have been a different one).

Deleted tests: `version_is_set` asserted a non-empty constant (`VERSION` is only used by `bench.rs` for a report line): no requirement. `flags_insert_and_contains` asserted a bit-flag getter: the flag behaviour is still guarded (table above). Confirmed: **no requirement lost**.

`records_ok = 301` on `sample_with_a_bad_chunk_magic.evtx` (measured, python over chunk headers): header id ranges sum to 467 (upper bound, wrapped log); a strict record walk gives 270 (lower bound; it stops at the first bad record in chunks 0, 7 and 9); scanning each chunk for the record magic `**\0\0` with a plausible size, an id inside the chunk's header range and an offset below the free-space offset gives 14 + 44 + 129 + 114 = **301**. So the number is bounded 270..467 and equals an independent heuristic count. It is not a proof of the parser's exact figure (the scan does not know which one record is the "1 skipped"), so label it "independently consistent, not exact". Samples with exact checks: `security.evtx` 2261 (header ranges and walk), `Application_no_crc32.evtx` 17, `security_big_sample.evtx` 62,031 walked (header ranges 62,032: the one difference matches the one issue).

Other checks on test quality (changed or added): no trivial default or getter tests added. Weak but kept: `table::the_first_column_is_time_and_the_widths_follow_the_plan` (constants; from M2a, not changed this round) and `truncation_counts_characters_not_bytes` (superseded by the wide-character test); log, low. Sample-based core tests still pass silently without samples (audit 4 f12, accepted).

## 3. Findings

`[severity] path:line | Area | Evidence | Why it matters | Triage | Proposed change | Owner`

1. `[medium] crates/app/src/data.rs:94 (row_text) | Test gap, forensic | Mutations of `row_text` (time formatted as epoch, user/domain swapped, event id dropped, `UNKNOWN_TIME` text changed, `OutOfRange` shown as a date) all pass the 47 tests. Helpers `format_instant` and `account` are tested, the function that wires store fields to cells is not. `a_row_without_an_instant_reads_unknown_time` compares with the code's own constant and does not cover `OutOfRange` | This function decides what the examiner reads in every row; a wrong field would show a wrong time with a green build. Also breaks the rule "expected results may not be imported from code" | Fix now | Test with `test_dataset`: an `Ok` row at a known ns shows the literal `2024-01-01 00:00:00.1234567`; `OutOfRange` and `Unknown` rows show the literal `unknown time`; user and domain give `CORP\jdoe`; event id appears. Replace the imported constant by the literal | App agent`
2. `[medium] crates/app/src/main.rs:57 | Evidence handling | `std::env::args()` panics on a non-UTF-8 argument. Measured with a small program: `called Result::unwrap() on an Err value: "a\xFF.evtx"`, exit 101. A name with spaces works. The file dialog path (`PathBuf`) is not affected | A forensic file name need not be UTF-8 (Linux; unpaired surrogates on Windows). The app dies with a panic message instead of opening it | Fix now | `std::env::args_os()`; parse flags by comparing `OsStr`, keep files as `PathBuf`; test with a non-UTF-8 `OsString` on unix | App agent`
3. `[medium] crates/app/src/shell.rs:121 (poll_load) | UX, honesty | A non-EVTX file (or a file where every chunk fails) is `Ok(Loaded)` with a `Failed` report (core test `a_file_that_is_not_evtx_is_a_failed_report_not_a_load_error`). The app replaces the current table by an empty one (`0 of 0`, one issue). The brief says an error keeps the previous state | A mistaken open destroys the examiner's view; the only hint is a one-issue button | Log (fix with U3) | If the store is empty and a report is `Failed`, show the `Could not open` message and keep the previous dataset | App agent`
4. `[low] crates/app/src/loader.rs:38 | Robustness | A panic in the loader thread drops the sender; `try_finish` returns `Err(LoadError::Cancelled)`; the UI treats that as a user cancel and shows nothing (and a Windows release build has no console for the panic text). The arm has no test (mutation to `None` passes) | A crash during load looks like a cancel; the user may think the file is empty or the load was cancelled by them. Hang is avoided (good) | Fix now (small) | App-level `LoadOutcome::Died`, message `the loader stopped unexpectedly`; test by spawning with a closure that panics | App agent`
5. `[low] crates/app/src/table.rs:44, :561 | Header fix | `refresh_header` re-notifies for 4 frames after start and after each window-bounds change; see section 5 | A frame-count constant tuned on one machine; no automated guard | Log; window check | See section 5 | App agent`
6. `[low] crates/app/src/data.rs:96 | Plan deviation | Plan 3.2: unknown or out-of-range time shows `unknown time` in muted text with the raw value in the tooltip. The app shows plain text and the Time column never gets a tooltip, so the raw `ts_raw` of an `OutOfRange` row is not visible anywhere. Not in the app agent's deviation list | Information loss for the rows that need it most; fine until the inspector (U4) shows `ts_raw` | Log (U4) | Mark the deviation; show raw value in the inspector | App agent`
7. `[low] crates/app/src/bench.rs:163 | Evidence handling | `std::fs::write(path, text)` on `--out PATH`; positional files and `--bench` now mix: `nenrin x.evtx --bench --out x.evtx` would overwrite the evidence. Same code as audit 4 f14 (accepted before positional files existed). Measured by reading only | Hard rule 1 says never open an input for writing | Log (cheap) | Refuse `--out` when it names an input path or an existing `.evtx` | App agent`
8. `[low] crates/app/src/data.rs:42 (position_of) | Efficiency | Linear scan over `rows(dir, 0..count)`, which allocates a `Vec<u32>` of all rows on every sort flip (5M rows: 20 MB and a scan). Not measured | Latency spike and transient memory on flip for large logs | Log | Ask the store for the position of one row id, or scan the id column | Core/app`
9. `[low] git c2427be | Commit hygiene | Subject is 73 characters (limit 72). Merge subjects use `Merge` (accepted before) | Rule | Accept | none | -`
10. `[low] crates/core/src/evtx_source.rs (user_fields) via benchmarks/m2b-loaded-top.png | Forensics | Row 4731 shows `Builtin\Backup Operators` in the User column: a group shown as the user (audit 1, ADR-032, scheduled M2c). The real-data UI now shows the known-wrong attribution without a marker | The examiner reads a wrong account; the golden snapshot is provisional in a comment | Log (M2c, as scheduled); until then say so in the status or README | Core agent`
11. `[low] tests | Test gaps | (a) 65,535 sources allowed is not tested (mutant `>= 65_535` survives); (b) `issue_label(2)` not asserted; (c) `Dataset::issue_total` not tested (it feeds the status bar issue count) | Small boundaries | Log | One assertion each | App/core`
12. `[info] docs/findings.md, benchmarks/m2b-real-data.md | Docs | The ledger was not updated by this round (all audit 4 rows still say "scheduled"); the benchmark note lists `security_big_sample.evtx` 62,031 events, 108 MB, and "both showed 1 issue" but no PNG shows them (62,031 is independently correct, section 2; the RSS and issue count are **unverified**); the issues panel screenshot required by brief item 4 does not exist (listed as pending) | Honest reporting | Fix in the merge commit | Update ledger (section 6); mark those numbers "seen in the session, no artifact" | Orchestrator`
13. `[info] crates/app/src/shell.rs:79 | Behaviour | Opening during a load cancels the old load and starts a second poll loop; the old thread runs until its next chunk, so two stores can be built at once for a moment; a replaced dataset is dropped when the new `Timeline` replaces the old one. No memory figure was taken after a reload | Peak memory on repeated opens | Log | Measure RSS after open, open again; unverified | App agent`
14. `[info] crates/app/src/shell.rs:353 | UX | Level 0 (LogAlways, all Security events here) shows `Unknown`; whether the Windows Event Viewer shows such events as `Information` was not checked here (**unverified**) | Possible reader confusion | Log | Decide the word for level 0 with the owner | Design`

Not found (checked): panics in non-test app code (`unwrap`/`expect` only in tests, `expect("failed to open window")` pre-existing, accepted); indexing `SPECS[col_ix]`, `self.columns[col_ix]` are bounded by `columns_count`; `data.paths.len() - 1` guarded by the match arm; no arithmetic overflow found (`kib * 1024`, `row_ix * 8 + col_ix`, `u64 as usize` on 64-bit; the cast is lossy only on a 32-bit target, where `Dataset` limits already apply); no `unsafe`; no `File::create`, `OpenOptions`, `remove_file`, `rename` or `set_permissions` anywhere in `crates/app/src` (grep); the only `fs::write` is `bench.rs:163`; `/proc/self/status` is read-only.

## 4. Forensic and evidence-safety results

**Time arithmetic (measured, python3 -I).** I ported `civil_from_days`, `format_utc` and `format_instant` exactly (Rust `div_euclid`/`rem_euclid` = Python `//`/`%`) and compared with a reference built from `datetime` plus exact integer ticks; the FILETIME to ns step is `core::time::filetime_to_instant`.

| Case | FILETIME | Result |
|---|---|---|
| zero | 0 | `Unknown` (status) shown `unknown time` |
| year 1601 | 1 | `OutOfRange` shown `unknown time` (not a 1601 date) |
| 1 tick before the epoch | 116444735999999999 | `1969-12-31 23:59:59.9999999` |
| epoch | 116444736000000000 | `1970-01-01 00:00:00.0000000` |
| pre-1970 | 110276208000000000 | `1950-06-15 12:00:00.0000000` |
| leap day, last tick | 125963423999999999 | `2000-02-29 23:59:59.9999999` |
| app test value | 133485408001234567 | `2024-01-01 00:00:00.1234567` |
| 2038 | 137919572480000000 | `2038-01-19 03:14:08.0000000` |
| non-leap century | 157520160000000000 | `2100-03-01 00:00:00.0000000` |
| smallest valid | 24211015631452242 | `1677-09-21 00:12:43.1452242` |
| largest valid | 208678456368547758 | `2262-04-11 23:47:16.8547758` |
| largest valid + 1, smallest valid - 1, `u64::MAX` | | `OutOfRange` shown `unknown time` |

All printed values are 27 characters (year 1677 to 2262 has four digits, ticks are `{:07}`); 200,000 random in-range nanosecond values: 0 mismatches and 0 width errors. `i64::MIN` formatted would read `1677-09-21 00:12:43.1452241`, but it is the sentinel and never reaches the formatter because `row_text` checks `has_instant()` first (`Unknown` and `OutOfRange` have no instant). The app test literals (`2024-01-01 ...1234567`, `1969-12-31 ...9999999`) equal this independent calculation. No time zone is applied anywhere: the header says `Time (UTC)`, `format_utc` is pure integer calendar arithmetic, no `chrono`, no local-time call (ADR-023, ADR-027). The wiring itself is not tested (finding 1).

**Account display.** `account` gives `CORP\jdoe`, `jdoe`, `CORP`, empty: matches plan 3.2. The wiring to the store fields is untested (finding 1). The content shown is the core's provisional attribution (finding 10).

**Evidence safety.** The loader thread calls `nenrin_core::load::load_evtx`, which uses `ingest_path_with` and one `EvidenceGuard` per file (core tests `a_file_that_changes_during_the_load_fails_the_whole_load` and `guard_error_surfaces...` pass in my run). The app's own test compares SHA-256, size and mtime before and after and fails when the file is changed before, during or after the load (four breaks). Files are opened with `File::open` (read-only) in `hash.rs` and by the parser; I found no write path to a user-named file except the `--out` note (finding 7).

**Edge inputs** (from code and the existing core tests, none run in a window): non-EVTX file: `Ok(Loaded)` with a `Failed` report and an issue, table replaced by an empty one (finding 3); directory: metadata succeeds, ingest fails with `LoadError::Source`, status bar shows `Could not open: <path>: <error>` and the previous state stays (core test with a directory exists); missing path: `LoadError::Io`, same display (app test); path with spaces: parsed as one file (measured with a small program); non-UTF-8 argument: panic (finding 2); non-UTF-8 name from the dialog: `PathBuf` is fine, only `to_string_lossy` for display; symlink: `metadata` and `File::open` follow it, the guard fingerprints the target; not tested. A very long error text is drawn in a single-line status bar div with no truncation (layout effect unverified). Issues panel: shows at most 1000 stored issues, the header gives the exact count and the listed count; each message is core text bounded in practice (parser error chains), drawn without truncation in a wrapping div; not run.

**Cancel and repeats.** Cancel sets the flag; the core stops at the next chunk with `Cancelled`; the app shows no message and keeps the previous state (code). Two loads in a row: the old one is cancelled, its result dropped (receiver gone); peak memory not measured (finding 13). Thread panic: no hang, but reported as cancel (finding 4).

## 5. Header-fix judgement

Source read: `table/state.rs:2285-2330` (`calculate_visible_leaf_col_range`), `:2291` (returns all columns when `bounds.width == 0`), `:3321-3323` (`bounds` set in `on_prepaint` with no `cx.notify()`), `:2598` (`fixed_head_cols_bounds` set in prepaint of the fixed header cells), `:2347` (`render_table_header` uses the stored values).

- The agent's mechanism ("the header draws only the columns that fit bounds from an earlier frame") is a **documented mechanism**: the header range is computed in render from values written in the previous prepaint, and nothing re-renders after the prepaint writes them. That a stale or small width at the first frame drops the last column is consistent with the code.
- "Four frames" is **not explained** by that mechanism: one frame of lag needs one extra render, and the agent saw that one notify did not work. So the stale values converge over several frames (compositor resize, fixed-column prepaint) and the constant 4 was found by trial. It is a timing hack in the sense that it depends on how many frames the layout needs; the resize hook (`observe_window_bounds`) makes it event-driven for window changes, which is the right trigger. It can still fail when the table width changes without a window-bounds event (inspector opening in U4, a sidebar), or when the layout needs more than four frames on a slow machine. The window runs that proved it were on a headless output; the owner's screen is **unverified** (pending item 7).
- Better alternatives: (a) **documented mechanism, unverified here**: measure the table's own bounds in an `on_prepaint` of a wrapper element and `notify` the table only when the measured width changed, so the re-render count follows the layout instead of a constant; (b) **documented mechanism**: report upstream (or carry a patch) that `state.bounds` should notify when it changes; (c) log the real values with a patched copy of the toolkit to turn the explanation from "consistent" into **measured**.
- No automated test. Under the rules, a fix needs a test that fails without it. The agent made a draw test, found it passed with the fix removed, and removed it, which is the honest outcome of the break rule. I accept this for the round **if** the ledger says "fixed, window-verified on a headless output only, no automated guard" and pending item 7 is run on the owner's screen. A cheap guard would be to have `--bench` count the drawn header labels, which needs a window run (not an automated test).

## 6. Deploy and docs

`git diff main..3ac7896 -- Cargo.toml Cargo.lock .github deny.toml scripts crates/*/Cargo.toml NOTICE`: **empty**. No dependency, no workflow, no licence change; the toolkit prompt (`cx.prompt_for_paths`) was used, no `rfd`. `AGENTS.md` layout row now lists `data.rs` and `loader.rs` (checked against the module files; correct). `NOTICE` needs nothing. Windows: not run; the app reads `/proc/self/status` only under `cfg(target_os = "linux")`, the memory cell shows a dash elsewhere (documented shortcut).

Screenshots (viewed with Read): `m2b-empty.png` empty state, dark, logo, `Open file…`, status `No file open · memory 84 MB · UTC` (the owner's top bar is visible, so the capture is a full-screen grab); `m2b-loading-status.png` `Loading 19 MB of 31 MB · 38,953 events · 0 issues` with `Cancel`; `m2b-loaded-top.png` title `security.evtx · 2,261 events`, all eight headers incl. Message, rows `2016-07-08 18:12:51.6816408` (27 characters), `— Unknown` shapes, event ids right-aligned, `Builtin\Backup Op…` in User (finding 10); `m2b-two-files-top.png` title `security.evtx +1 · 2,278 events`; `m2b-two-files-status.png` `2,278 of 2,278 · memory 103 MB · UTC` and `1 issue`; `m2b-header-before.png` ends at User (no Message), `m2b-header-after.png` shows Message. The 2,278 = 2,261 + 17 sum matches my independent counts. No PNG shows the issues panel, a sorted table or the big sample.

`benchmarks/m2b-real-data.md`: claims nothing as a timing result (the bench is explicitly "not measured, pending"); the "counts seen" line contains figures with no artifact (finding 12); "four frames" and the cause paragraph are as in section 5.

**Recommended ledger changes** (`docs/findings.md`, audit 4 table; also add an audit 5 section):

| Row | Now | Recommended |
|---|---|---|
| Audit 4 1, header | scheduled: M2b | fixed (M2b `c2427be`): cause is the toolkit header range computed from earlier-frame bounds; fix re-renders 4 frames at start and on resize; seen on a headless output only, no automated guard; re-check on the owner's screen (pending run item 7) |
| 2 sigma, message side | scheduled | fixed (`11204da`, break-proven by audit 5) |
| 3 cancel checks | scheduled | fixed (`11204da`; each check removable alone now fails a test, audit 5) |
| 4 progress issues | scheduled | fixed (`11204da`; three breaks fail) |
| 5 loader edges | scheduled | fixed (`11204da`) except the 65,535 boundary (audit 5 finding 11a, open); duplicates documented: load twice, break-proven |
| 6 `Instant` doc | open | fixed (`0fd5b51`, doc only) |
| 8 `⏎` muted | open | open: not done in M2b; reschedule M2c |
| 9 selection on sort flip | scheduled | fixed (`9108e41`, four breaks fail); window behaviour pending |
| 10 `is_truncated` width | scheduled | fixed (`9108e41`) with a documented shortcut: range table, not full Unicode width |
| 11 `source_index` / paging | scheduled | fixed (`9108e41`: data pages through `FilterResult`); `position_of` allocates (audit 5 finding 8) |
| 14 `--out` any path | accepted | accepted, but see audit 5 finding 7 (positional input files make it reachable) |
| Audit 1 user heuristic | scheduled: M2c | unchanged; add "visible in the M2b UI, audit 5 finding 10" |
| Audit 3 F8 whitespace filter | scheduled: M2b | reschedule to M2c (U3 is not in M2b) |
| New | | audit 5 findings 1 to 14 with the triage above |

## 7. Quality (ranked) and coverage

1. Untested store-to-text conversion (finding 1) and the dead-thread arm (finding 4).
2. `shell.rs` is 500 lines; `status_bar` (about 110 lines) and `issues_panel` (about 60) are the long functions; UI code is untested by design (no window runs), so the issue list, error line and sort wiring have only helper tests.
3. `Source` matches in `table.rs` repeat three times (`len`, `key_at`, `position_of`, `row`); acceptable for two variants; the synthetic variant stays only for `--synthetic` and `--bench`.
4. `9108e41` is large (loader, data, table, shell, main in one commit); accepted as one slice.
5. No dead code found; `source_index` is still used by the synthetic source; `test_dataset` is `cfg(test)`.
6. Commit hygiene: allowed types except the three `Merge` subjects; one subject of 73 characters; no trailers; no dependency change; bodies not required.

Coverage (read in full): `AGENTS.md`, M2b brief, `docs/findings.md`, audit 4, both M2b reports, `benchmarks/m2b-real-data.md`, all eight PNGs, design plan sections 3.2 to 3.6 and 10, ADR-032 (ADR-027 and ADR-028 via their use in the code and the audit 4 summary, not re-read in full), `data.rs`, `loader.rs`, `table.rs`, `shell.rs`, `main.rs` diff, `bench.rs` diff and `emit`, `rows.rs` diff and `format_utc`, `core/src/load.rs`, `time.rs`, `core/tests/load.rs` and `store_filter.rs` additions, `hash.rs` (`fingerprint_file`), toolkit `state.rs` 2275-2375, 2590-2602, 3300-3325. Skimmed or not read: `theme.rs`, `assets.rs`, `severity.rs` (unchanged), `evtx_source.rs` beyond the issue and message paths, ADR-027 and ADR-028 full text.

## 8. Not verified, commands, versions

Not verified: any window behaviour (sort click, keys, Ctrl+O and the dialog, issues panel, long messages, header on the owner's screen, resize), Windows, RSS after reloads, performance of `position_of`, app clippy, whether Event Viewer shows level 0 as Information, whether a symlink input behaves as read, exact toolkit values behind the header defect.

Commands (all read-only on the repository): `git rev-parse`, `git log`, `git diff`, `git archive 3ac7896 | tar -x` into `scratchpad/audit5/w`, `python3 -I` mutation harness (`brk.py`), `cargo test --offline [--no-fail-fast] -p nenrin-core` (target `~/.cache/nenrin-target-core`), `cargo test -p nenrin-app --bins --offline` (target `~/.cache/nenrin-target-app`, debug profile, `pgrep rustc` empty before), `cargo fmt --check`, `cargo clippy -p nenrin-core`, python3 -I checks (FILETIME, EVTX chunk walks), a tiny `rustc` program for `env::args` (in the scratchpad). Tools: cargo and rustc 1.100.1 (pinned), Python 3.14.8, `gpui-component 0.12.0` source from the cargo registry. Machine load stayed low (load average 1 to 3).
