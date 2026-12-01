# Audit 4: M2a (`integrate/m2a` at `94d8728b9061570d251457c1f7dc8f03ef3bab06`, comprehensive tier)

Auditor: Audit Agent 4, read-only. SHA verified with `git rev-parse integrate/m2a`. Baseline `main` = `cca4f22` (merge base). Window runs, `hyprctl`, app builds and ignored benchmarks were not done (load limits). This report is the only file created in the repository; nothing is committed.

## 1. Verdict

**Merge as is** (core and app), with the findings below logged. No blocker. The one defect the app agent reported (blank Message header) is real and unexplained; it is a visible UI defect, not a data or evidence-safety defect, and `main` can take it if the owner accepts it for a synthetic-rows slice. Fix it before U2 shows real data.

Per-commit exceptions: none. `1b458de` has a 66-character subject (ok). No co-author trailers, no `MERGE` types, no dependency added anywhere (`Cargo.toml`, `Cargo.lock`, `deny.toml`, `.github`, `scripts` unchanged).

## 2. Per-commit result and revert evidence

Method: `git archive 94d8728` into a throwaway copy, one mutation per run, `cargo test --offline --no-fail-fast -p nenrin-core`, `tests/samples` symlinked in (without samples the sample-based tests skip and pass; see F-12). Baseline: all pass (42 lib, 6 + 15 + 7 + 7 integration, 1 ignored in `store_scale`).

| Commit | Mutation | Result |
|---|---|---|
| `9140b78` F1 | `rows()` descending reverses the whole list again | **fails**: `page_accessor_clamps_and_respects_direction`, `store_matches_the_naive_scan_for_randomised_filters`, `unknown_timestamps_come_last_and_are_excluded_by_a_range` |
| `400dc59` F2 | drop the `partial_tail` subtraction in `finish` | **fails**: `partial_tail_is_not_counted_as_an_empty_slot` |
| `400dc59` F2 | `declared > whole` (no partial term) | **fails**: `truncated_file_ignores_the_partial_tail_when_it_accounts_for_the_missing_chunk` |
| `41b5560` F3 | query side back to `to_lowercase` | **fails**: `text_search_has_no_final_sigma_context_rule` |
| `41b5560` F3 | message side back to `to_lowercase` | **survives** (F-2) |
| `1b458de` F4 rows / arena / strings | remove each limit check | **each fails** (`row_limit_…`, `arena_limit_…`, `interner_overflow_…`) |
| `1b458de` F9 | `reserve_exact` instead of `try_reserve_exact` (columns, arena) | **both fail**: `absurd_capacity_is_an_error_not_an_abort` |
| `1b458de` F5 | `checked_add` in `message()` | not testable (see section 4) |
| `2ae0126` F6 | `has_instant` = `self == Ok` | **fails**: `assumed_and_ambiguous_timezones_sort_among_known_rows` |
| `3c69fa2` loader | remove `guard.verify()` | **fails**: `a_file_that_changes_during_the_load_fails_the_whole_load`, `guard_error_surfaces_from_ingest_when_evidence_changes_midway` |
| `3c69fa2` loader | wrong `bytes_read` after a file | **fails**: `two_files_load_into_one_store_with_their_own_source_ix` |
| `3c69fa2` loader | remove the cancel check in `tick` only | **survives** (F-3) |
| `3c69fa2` loader | remove the final cancel check only | **survives** (F-3) |
| `3c69fa2` loader | remove both | **fails** both cancel tests |
| `3c69fa2` loader | progress `issues` forced to 0 | **survives** (F-4) |

The U0/U1 commits (`0e07977`, `b3b0abb`, `16bcacc`) were not revert-tested: the app crate is not built in this audit. The report's claim for `16bcacc` (fails at 112 px) is **unverified** by me.

## 3. Findings

`[severity] path:line | Area | Evidence | Why it matters | Triage | Proposed change | Owner`

1. `[medium] crates/app/src/table.rs:288 (render_th) / gpui-component-0.12.0 table/state.rs:2285-2330 | UI | Message header blank in the orchestrator's screenshot and in `benchmarks/m2a-descender-after.png` (header over the Message column is empty while the body cell is drawn) | A table with an unlabelled column; also shows that header and body virtualise differently | Fix before U2 | See section 6 for the analysis; log bounds in a debug run, or draw the header outside `render_th`'s virtualised range | App agent`
2. `[low] crates/core/src/filter.rs:98-105 | Test gap | Reverting the message side of the per-char lowercase passes all tests: the only sigma test uses `ΑΣΤΡΟ`, where sigma is not final, so `str::to_lowercase` and per-char agree | F3 is half guarded | Fix now (cheap) | Add a case where the message ends a word in `Σ` (`ΟΔΟΣ`) and the query is `οδοσ` | Core agent`
3. `[low] crates/core/src/load.rs:117, :148 | Test gap | Each of the two cancel checks (in `tick`, and after the last file) can be removed alone with all tests green; only removing both fails. The core report says "ignoring the cancel flag fails both cancel tests", true only for both | No test proves that a cancel stops the load early (latency) rather than at the end | Log | Test: cancel from the progress callback of file 1 with file 2 a path that would fail; expect `Cancelled`, not the file-2 error | Core agent`
4. `[low] crates/core/src/load.rs:111 | Test gap | `issues` in `Progress` forced to 0: all tests pass | Progress issue count unguarded | Log | Assert `last.issues` equals the sum of report counts on `sample_with_a_bad_chunk_magic.evtx` | Core agent`
5. `[low] crates/core/tests/load.rs | Test gap | No test for an empty path list (returns an empty store, no progress), 65536 sources (`TooManySources`, checked before any I/O so it is cheap), or the same path twice | Documented behaviour untested | Log | Add the three tests; for duplicates decide and document (today: loaded twice, same `source_id`, two `source_ix`, events doubled) | Core agent`
6. `[low] crates/core/src/time.rs:49 | Docs | `Instant` doc says `ts_utc_ns` is `UNKNOWN_NS` unless status is `Ok`; `has_instant` (line 41) says `AssumedTz` and `AmbiguousTz` carry a usable instant | Contradictory contract for a future non-EVTX source; an `AssumedTz` row built per the first doc would sort first (`i64::MIN`) | Log (no v0.1 producer) | Reword the `Instant` doc | Core agent`
7. `[low] crates/core/src/evtx_source.rs:196 | Progress | `tick()` counts `chunks_ok + chunks_skipped`; `check_truncation` already added the partial tail to `chunks_skipped` before the first tick, so a file with a partial tail reports one chunk too many from the start; `chunks_empty` slots are never counted, so `bytes_done` may stay below the file size until the loader's per-file total | `bytes_read` is monotonic and ends exact, but is not linear; only matters for a progress bar | Accept; note in the doc comment | Core agent`
8. `[low] crates/app/src/table.rs:80 | UI | Plan 3.3 says the `⏎` glyph is shown in muted text; `single_line` returns plain text in the cell colour. Not in the agent's deviation list | Unreported deviation, cosmetic | Log (needs a text run, U2) | Report it as a deviation | App agent`
9. `[low] crates/app/src/table.rs:249 (perform_sort) | UI | `selected` holds a display index; flipping the sort keeps the index, so the highlight moves to another event | With the inspector (U4) the selection would show a different event than the one selected | Log for U2 | Keep the selected source row and map it back through `source_index` | App agent`
10. `[low] crates/app/src/table.rs:64 | UI | `is_truncated` counts `chars`; a wide (CJK) or combining character is not 7.8 px, so the exact-arithmetic claim holds only for narrow glyphs | Wrong tooltip decision on real data | Log for U2 | Use display width, or measure on a miss | App agent`
11. `[info] crates/app/src/table.rs:56 | Plan | `source_index` reverses all rows; the plan (3.6) requires unknown timestamps last in both directions. Synthetic rows have none | U2 must page through core `FilterResult`, not reuse this | Log | Note in the U2 brief | Orchestrator`
12. `[info] crates/core/tests/common/mod.rs:15 | Tests | Sample-based tests (F2) return silently with a pass when `tests/samples` is missing; CI turns that into a failure. A local run without samples proves nothing | A reader may believe F2 is guarded locally | Accept | Print a counted SKIP summary | Core agent`
13. `[info] docs/briefs/m2a-window-brief.md | Brief | `cargo test -p nenrin-app --lib` cannot run: the crate has no library target (`error: no library targets found`) | App unit tests were not run by me | Log | Use `--bin nenrin` or `--tests` | Orchestrator`
14. `[info] crates/app/src/bench.rs:162, main.rs:95 | Robustness | `--out PATH` writes any path the user names (not evidence, but no guard); `expect("failed to open window")` aborts if window creation fails (message only) | Acceptable for a bench flag and a startup failure | Accept | none | -`
15. `[info] docs/findings.md | Ledger | F1 to F6 and F9 still read "scheduled: M2a"; the round's merge commit has not updated them. Evidence supports "fixed" for F1, F2, F3, F4, F6, F9 (reverts above), and F5 as "fixed, untestable" | Ledger lags | Fix in the merge commit | Set statuses; F3 note the message-side test gap (finding 2) | Orchestrator`
16. `[low] crates/app/src/theme.rs:255 | Tests | Control-line test covers base and chrome only. Recomputed dark control line `#7a6a53`: 2.90 on raised, 2.96 on hover, 2.32 on selected (below 3). This is audit-3 F11, still open and not exercised by the new test | Known, open | Log (F11) | Choose a lighter control line or limit where it is drawn | Design agent`

## 4. Measured claims verified

- Dark and light palettes versus plan section 6.2: parsed plan and `theme.rs` with python3; **0 mismatches** in both palettes (17 tokens each).
- Contrast: recomputed all text, marker and ring ratios for both themes with the plan's formula; all 108 values equal the plan table to two decimals (spot checks: dark text on base 14.42, muted on selected 4.71, light accent on base 6.50, amber on-amber 9.03, dark control line on base 3.37). The app test uses the same WCAG formula (`theme.rs:198-218`) and thresholds (4.5 text and markers on all six surfaces; 3 for ring and control line).
- Font files: `sha256sum` of all six TTFs equals `MANIFEST.toml`. Licence texts `OFL-Inter.txt` and `OFL-JetBrainsMono.txt` are present. Tags (v2.304, v4.1) and copyright lines match `NOTICE`. The archive SHA-256 values cannot be checked without downloading (not done).
- `StoreLimits::default()` = `{ABSENT, u32::MAX, ABSENT}`; the added `< max` filters are redundant at defaults, so default behaviour equals the old limits (**measured by reading, and by 77 passing tests**).
- F5: `start` comes from a `u32` offset and `len` from a `u32`, so `start + len` is below 2^33 and cannot overflow a 64-bit `usize`. The agent's claim is **correct for 64-bit** (documented mechanism); on a 32-bit target it could overflow, which the code now handles. Accept.
- `ingest_path` is now `ingest_path_with(.., |_| true)`; callers (`ingest_to_vec`, tests) unchanged and all pass. Cost per chunk: one `issue_counts.values().sum()` (a few entries). No throughput re-measurement (agent also says none): **unverified**, no number, logged only.
- Not measured by me: frame times, RSS, first paint (`benchmarks/m2a-table.md` says p50 37 to 38 ms on the headless output and flags the frame target as not measured; I agree with that reading).

Judgements for Part 1:
- New variants `TooManyStrings` and `OutOfMemory`: sensible; `TooManyRows` now has a generic message. `TooManyStrings` was previously mis-reported as `TooManyRows`; fixed.
- `has_instant`: for EVTX only `Ok`, `OutOfRange`, `Unknown` occur (ADR-027), so behaviour is unchanged; the `AssumedTz` rule matches ADR-027's "reopen if" case. ADR-003 ("out-of-range sorted last, never clamped") holds.
- Loader: non-EVTX file gives `Failed` report plus issues, no error (tested); empty list gives an empty store (untested); duplicates loaded twice (untested); more than 65535 gives `TooManySources` before I/O (boundary at `u16::try_from(len)` is right: 65535 allowed); a missing path at start gives `Io`; a file that vanishes mid-load fails at `EvidenceGuard::verify` as `Source`, no partial store; `source_ix` = index in `paths`.
- `Send + Sync` assertions: present for the listed types; they assert the type bound only, which is what the app needs.
- Panic paths in non-test core code: none found (no `unwrap`, `expect` or unchecked indexing; `row as u32` at `store.rs:357` is bounded by the `TooManyRows` check).
- `bytes_read`: header plus chunks fetched times 64 KiB, capped at file size; not a file offset; ends exact via the per-file total. Documented; fine.

## 5. Deploy-relevant

- `Cargo.toml`, `Cargo.lock`, `deny.toml`, `.github`, `scripts`: **no diff**. No new crate. `OFL-1.1` is already in the `deny.toml` allow list. Fonts are assets, not crates.
- Audit-1 item still open: `gpui-kit` `assets` feature remains enabled in `crates/app/Cargo.toml`, and `hyper`, `rustls`, `ring`, `tokio` entries remain in the lock (4 matching package names). The app code makes no HTTP call (grep for `http`: none). Rule 5 (no network) is met by behaviour, not by the dependency graph.
- Windows: not run (CI only). The app writes no file except `--out`; it reads `/proc/self/status` (Linux only, `.ok()?` so it degrades). No `unsafe` in app code.
- `NOTICE` and the `AGENTS.md` layout table match the code (modules present: `assets`, `bench`, `main`, `rows`, `severity`, `shell`, `table`, `theme`; `load` in core). `assets/` holds fonts, logos, severity SVGs.

## 6. UI fidelity against the plan (U0, U1)

Done and matching: palettes (0 diff), theme keys for both modes, bundled fonts, title bar plus theme switch, empty state with logo, status bar frame, app id `nenrin`, 24 px rows, 13 px text, 18 px line height, zero vertical padding, eight columns of plan 3.2 (Level 120, see below), amber selection bar, Time sort, tooltip rules (500 ms, 2000 chars, none on Time), frozen Time column, `j`/`k`/`g g`/`G`/`Ctrl+C` scoped to the `"DataTable"` key context, `--bench` with 60 s watchdog (exit code 3, `--out` file).

Agent deviations: Level 120 px (acceptable, measured by a screenshot and a test); 12 px Medium header (acceptable, only three weights bundled); one-row cache instead of a page cache (acceptable until U2); `--synthetic` flag and disabled Open button (acceptable); keys for later slices absent (correct); text theme button (acceptable); `WindowBorder` provided by `open_window`'s `Root` (documented mechanism, `root.rs`); launch syntax fix (documented in `AGENTS.md` commit `cca4f22`). Not reported by the agent: finding 8 (`⏎` not muted), finding 9 (selection after sort).

Keyboard scoping: bindings use context `"DataTable"`, the same constant the toolkit uses (`data_table.rs:17`); a future text input has its own context, so they will not fire there. `CopyRow` is handled on the wrapper `div`, which receives the action by bubbling from the focused table. **Unverified at runtime** (no window run by me; the agent lists key tests as pending).

Images: `m2a-descender-before.png` shows the old light theme, old columns (Host, User, Event ID) and descenders cut at the row bottom (`p` in `svc-backup`, `j` in `jdoe` have their tails shaved). `m2a-descender-after.png` shows the dark theme, mono font, `svc-backup` and `jdoe` with whole descenders, ellipsis on `NT AUTHORITY\SYST…`, and the header cell above the Message column **empty** while the `User` header is drawn. The "after" image therefore supports the descender fix and also shows the defect.

**Message header defect: analysis.** Header `render_th(ix)` is called only for columns in `calculate_visible_leaf_col_range` (`gpui-component-0.12.0/src/table/state.rs:2285-2330`, used at `:2356` and filtered at the leaf-row `.children(...)` loop). Documented mechanism (code comments, `:2283`): on the first frame `self.bounds.size.width == 0` returns all columns (`:2291`), afterwards the range is cut to `scroll_x + (bounds.width - fixed_width) + 200 px`. That matches the agent's observation that `render_th(7)` runs in early frames and is absent later. By the arithmetic, with the Time column fixed (228 px) and scrollable widths 120, 72, 200, 140, 140, 160, 560, column 7 is dropped only when `bounds.width - fixed_width + 200 < 832` (the cumulative right edge of User), that is when `available_width < 632`. At a 1280 px window it should be 1052, so Message should be kept. The body uses a different measure (`horizontal_scroll_handle.bounds().size.width`, `:2643`), and the header uses `self.bounds` (set at `:3322`) minus `fixed_head_cols_bounds` (set at `:2598`). My best explanation is that `fixed_head_cols_bounds` or `self.bounds` holds a value that makes `available_width` smaller than the real viewport in the settled layout (for example the fixed bounds including more than the Time column, or `bounds` being narrower than the window), so the header range ends one column early while the body range does not. **Unverified**: I did not run the window or log the values; the exact numbers need a debug print of `bounds`, `fixed_head_cols_bounds` and the returned range. A cheap check: widen the window or resize the Time column and see whether the header returns. Not a core issue.

## 7. Quality (ranked)

1. Test gaps (findings 2 to 5): three mutations survive in code the round added; the cancel and progress paths are guarded only in combination.
2. Header defect left in the tree with a "cause not found" note and no `#[ignore]`d reproduction.
3. `table.rs` is 476 lines with a long `render_td`; `cell()` uses magic column numbers `3 => provider` (`table.rs:213-216`) beside named constants for 0 to 2; speculative: bold weights bundled but only Regular and Medium used (not verified by grep of the UI code, low).
4. Duplication: `rows::row(..)` called in `cell_label` and in `copy_row` bypassing the delegate cache (fine until U2).
5. Commit hygiene good: subjects at most 66 characters, valid types, no trailers, one change each; `380dd3c` adds assets (no dependency).

Coverage list (read in full unless marked): AGENTS.md, M2a brief, findings.md, both M2a reports, `evtx_source.rs` diff and `walk_chunks`/`check_truncation`/`finish`, `filter.rs` diff, `store.rs` diff (partial), `time.rs`, `load.rs`, `tests/load.rs`, hostile tests for F2, `theme.rs`, `table.rs`, `bench.rs` (watchdog, record, percentile), `main.rs` (window options), `assets.rs` (head), toolkit `table/state.rs` (header path), MANIFEST.toml, NOTICE, AGENTS.md diff, both PNGs, plan 3.3 to 3.7 and 6.2 to 6.3. **Not read or only skimmed:** `severity.rs`, `rows.rs`, `shell.rs` (partly via CodeGraph), `store.rs` new unit tests, `benchmarks/m2a-table.md` beyond the defect and frame sections, `docs/audits/audit-3-m1.md`, plan sections 1, 2, 4, 5, 7 to 9.

## 8. Not verified, commands, versions

Not verified: app unit tests (no lib target; I did not build the bin to respect load limits), all window behaviour, keyboard handling, tooltips, theme switch, light theme appearance, Windows, archive hashes of the fonts, loader multi-chunk behaviour and timing, whether `16bcacc`'s test fails when reverted, the cause of the header defect.

Commands: `git rev-parse`, `git log`, `git diff main..94d8728 [-- paths]`, `git archive 94d8728 | tar -x` into the scratchpad, a python3 `-I` mutation script, `cargo test --offline [--no-fail-fast] -p nenrin-core` with `CARGO_TARGET_DIR=$HOME/.cache/nenrin-target-core`, `cargo test -p nenrin-app --lib` (failed: no lib target), `sha256sum`, python3 contrast and palette script, `pgrep` (no rustc running at the time). Tools: toolchain 1.100.1 pinned by `rust-toolchain.toml`, python3 system version, `gpui-component 0.12.0` source from the cargo registry.
