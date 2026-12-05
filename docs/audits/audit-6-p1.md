# Audit 6: P1 performance round

Auditor: independent, read-only. Scope: `ff6dcfd` on `integrate/p1`, diff `main..integrate/p1` (21 code files, +674 / -76), the P1 reports and benchmark files, and the `docs/findings.md` items P1 claims to close. Date: 2026-12-05.

## Summary

**Verdict: no blocker.** P1 may go to `main` once CI is green; the minor findings below can ride in the round's merge commit or the next round.

- Hard rules hold. Evidence stays read-only (no new write path; the loader tests still compare SHA-256, size and mtime). Time stays `i64` ns. No new `unwrap`, `expect` or panicking index in parser or store code: `position_of`, `ascii_contains`, `lowercase_into` and the new `build()` all use `get`, `split_at_checked`, `checked_sub` and `partition_point`. `nenrin-core` has no GPUI dependency. The only new dependency is `rayon 1.12` in `nenrin-core`. The brief's status line records owner approval (2026-12-04), and commit `f6f0b2a` justifies it in its body. No network code was added.
- Checks run by the auditor (debug profile, shared target): `cargo fmt --all -- --check` passes. `cargo clippy --workspace --all-targets -- -D warnings` is clean. `cargo test --workspace` passes: app 49 passed and 3 ignored; core binaries all ok.
- Break-checks: 7 breaks were applied. 6 were caught by a test. 1 survived (A6-01).
- Performance claims are backed by commands and per-reading tables. Raw console output is not committed. Two claims are weaker than stated (A6-04, A6-05).
- Doc comments: the owner's pass duplicated 11 doc lines and left 2 summaries that no longer match the code (A6-02, A6-03).
- TWEAKs: there are 17, as expected. Verdicts: 2 adopt now, 7 adopt later, 8 reject.

## Findings

| ID | Severity | File:line | Issue | Evidence | Fix |
|---|---|---|---|---|---|
| A6-01 | minor | `crates/app/src/table.rs:329` | The test for the LogAlways tooltip checks only the positive case. Every Level cell could carry the tooltip and the suite would still pass. | Break B6 changed `if col_ix == COL_LEVEL && row.log_always` to `if col_ix == COL_LEVEL`. Result: `cargo test -p nenrin-app` gave 49 passed, 0 failed. | Add one assertion: a level 4 row (`test_dataset`) gives `"Information"` with tip `None` in `COL_LEVEL`. The literals come from the owner decision, where only level 0 is LogAlways. |
| A6-02 | minor | `crates/app/src/data.rs:48,59,67,78`; `crates/core/src/store.rs:140,268`; `crates/app/src/table.rs:478`; `crates/app/src/theme.rs:36,39`; `crates/core/src/load.rs:16,26`; `crates/core/src/model.rs:32`; `crates/app/src/data.rs:96` | In `a3b4d34` the doc pass added a summary line above items that already had one. 9 items now show the same line twice. 4 items carry two different summaries: `Progress`, `LoadIssue`, `Severity` and `account`. Rustdoc renders both lines. | `git diff main..integrate/p1`; a scan for adjacent `///` lines (method in "What you could not verify"). | Keep one line per item. Where two summaries differ, keep the newer one. |
| A6-03 | minor | `crates/app/src/table.rs:410` (doc of `render_td`); `crates/core/src/model.rs:33` | Two doc comments describe the code wrongly. (1) The `render_td` doc says "plus a tooltip when truncated", but since `f0e2535` level 0 cells also get the LogAlways tooltip. (2) The `Severity` doc says "the EVTX word is applied in the app", but the app overrides only level 0. Core `Severity::from_evtx_level(Some(0))` still returns `Unknown`, per `docs/reports/p1-app.md`. | Code read: `table.rs:323-335`, `data.rs:114-121`. | Change (1) to "…plus a tooltip when truncated or for level 0 (LogAlways)". Change (2) to "Normalised severity; the app shows EVTX level 0 as Information." |
| A6-04 | minor | `benchmarks/p1-app.md` (Load table) | The 1M load claim "the before/after totals differ by machine load, not by the change" is not supported by its own numbers. The after readings (8,133 to 8,448 ms) are slower, yet they were taken at a lower load (3.2 to 3.7) than the before readings (7,798 to 8,084 ms at 5.8 to 7.1). Core `build()` is 5 to 7 % slower after `1ef2742` (`benchmarks/p1-core.md`, step 5), which is about 10 ms at 1M. That explains part of the gap at most. | Table rows in `benchmarks/p1-app.md`. | Re-run `perf_load_to_dataset` for `c7818ec` and `integrate/p1` back to back at a load under 2. Report the delta or call it unexplained. |
| A6-05 | minor | `docs/briefs/p1-performance-brief.md` (starting table); `docs/reports/p1-app.md` (pending runs) | The brief asks for app first paint, frames and RSS at 1M **and 5M**. The pending window runs cover only the big sample and 1M. The "under 2 s to the first table" target is measured only up to the dataset (479 to 502 ms), not to the first frame. | Reports read. | Add a 5M pending window run, or record a reason for leaving it out. Close the 2 s target only after window run 1. |
| A6-06 | minor | `docs/findings.md:103,109` | The ledger lags. Audit 5 item 8 ("`position_of` scans all rows") and item 14 ("Level 0 shows `Unknown`") still read **open**. P1 fixed both: `43dba1c` + `772cfe6`, and `f0e2535`. | `docs/findings.md`; commits listed. | Mark both fixed in the merge commit, with commits and benchmark rows. |
| A6-07 | note | `benchmarks/p1-core.md` (step 5) | The 5M peak without pre-sizing is 1,487 to 1,515 MiB against a 1,536 MiB gate. It is a whole-process VmHWM taken with THP set to `always`. The core report already says the margin (21 MiB) may flip on another machine. | Benchmark text. | None now. Re-check on the CI or Windows runner before v0.1 release notes quote the gate. |
| A6-08 | note | `crates/core/src/filter.rs` facet path | The facet filter is about 15 % slower at 5M (10.2 to 11.9 ms before, 12.6 to 13.4 ms after) against a "keep" target. The cause was not isolated. It stays far under the 60 ms filter gate. | `docs/reports/p1-core.md` note. | Accept, or bisect when facets are next touched. |
| A6-09 | note | `benchmarks/p1-core.md` (step 4) | The `position_of` timing reads "under 0.05 ms (prints 0.0)". The benchmark's resolution is coarser than the effect. The app flip benchmark (0.15 to 1.55 µs at 1M) gives the real figure. | Benchmark text. | None. Optionally print µs in `store_scale`. |
| A6-10 | note | `docs/reports/p1-app.md` (pending runs) | The pending window commands launch through `hyprctl eval … workspace = "3 silent"`. That is allowed only for the orchestrator, after the owner confirms workspace 3 (`AGENTS.md`, "Running the app window"). Nothing in the commands changes outputs or focus. | Report read. | None. The orchestrator must still get the owner's confirmation first. |

Items P1 claims to close: audit 5 item 13 (RSS after reopen) is correctly **accepted** with evidence: the tunable run returns to 6 MiB on close. Audit 5 items 8 and 14 are fixed in code but still open in the ledger (A6-06).

Correctness notes, no finding:

- `position_of` relies on two facts. First, the known prefix of `FilterResult::ids` is sorted by `(ts_utc_ns, row)`. Second, the rest is in row order. Both follow from `build()`, which uses the key `(!known, ts, row)`, and from `filter()`, which keeps candidate order. Out-of-range ids return `None` through `ts_status.get(id)?`.
- The ASCII fast path is correct for a non-ASCII needle whose lowercase is ASCII, such as the Kelvin sign, because the ASCII check runs on the lowercased needle. The case of an ASCII message with a non-ASCII needle correctly returns false. The edge-case test covers both.
- The `rayon` text scan runs `par_chunks(4096)` and then concatenates in index order, so display order is preserved (break B7).

## Test break-checks

Every break was a one-line `sed` edit. `git diff --stat` confirmed each one. Each was reverted with `git checkout -- <file>`, and `git status` was clean after each.

| # | Test | Break | Result |
|---|---|---|---|
| B1 | `store_filter::position_of_matches_the_index_in_the_display_list` | `filter.rs` `position_of`: `SortDir::Desc => Some(at)` | **failed** (`left: Some(608)`, `right: Some(1772)`) |
| B2 | `store_filter::text_search_agrees_with_the_naive_scan_on_edge_cases` | `ascii_contains`: `memchr2_iter(a, upper, hay)` changed to `memchr_iter(a, hay)`, which drops the uppercase anchor | **failed** (`[0, 2, 3]` vs `[0, 1, 2, 3]`) |
| B3 | `table::level_zero_reads_information_with_log_always_in_the_tooltip` | `data.rs`: `view.level() == Some(1)` | **failed** (`"Unknown"` vs `"Information"`) |
| B4 | `table::selection_follows_the_event_across_a_flip_at_one_million_rows` | `Dataset::position_of` passes `SortDir::Asc` | **failed**; the older `selection_follows_the_event_across_a_sort_flip` failed too |
| B5 | `store_filter::text_search_agrees_with_the_naive_scan_on_edge_cases` | `ascii_contains` window ignores the anchor offset (`Some(p)`) | **failed** (`[]` vs `[0, 1, 2, 3]`) |
| B6 | (any app test) | `cell`: LogAlways tooltip on every Level cell (`&& row.log_always` dropped) | **survived**: 49 passed. See A6-01. |
| B7 | `store_filter::parallel_scan_matches_the_naive_scan_on_a_large_store` | chunk results concatenated in reverse order | **failed** |

Review of the new and changed P1 tests against the testing rules:

- `text_search_agrees_with_the_naive_scan_on_edge_cases`: the oracle is `lower(m).contains(lower(q))` in the test file. It is independent of the matcher under test. Pass.
- `parallel_scan_matches_the_naive_scan_on_a_large_store`: the oracle is `naive_ids`, which is independent. Pass.
- `position_of_matches_the_index_in_the_display_list`: the oracle is `FilterResult::ids(dir)` plus `position`. That is production code, but a different path from the binary search, and `ids` is itself covered by the naive oracle. Acceptable.
- `level_zero_reads_information_with_log_always_in_the_tooltip`: its literals come from the owner decision. Pass, but the negative case is missing (A6-01).
- `selection_follows_the_event_across_a_flip_at_one_million_rows`: its literals are derived in a comment (999,999 - 123,456 = 876,543). Pass.
- Changed loader tests: the field paths changed and the assertions did not. Pass.
- `perf_*` and the new `store_scale` rows are ignored measurement harnesses with no assertion on numbers. Acceptable.

## Performance evidence check

| Claim | Command in report | Per-reading data | Load recorded | Verdict |
|---|---|---|---|---|
| Text search 5M: 1,079 to 1,181 ms before, 36.3 to 39.0 ms after | yes (`store_scale`) | 3 runs, ranges | yes (2.8 to 4.6) | backed. The effect is 30×, far above load noise. |
| Hit counts identical (12,108 / 59,296) | yes | yes | n/a | backed. The oracle tests and B2, B5 and B7 also cover it. |
| `position_of` under 0.05 ms at 5M | yes | prints 0.0 | yes | backed but coarse (A6-09) |
| Old flip 6.2 to 7.3 ms plus 20 MB at 5M | yes | yes | yes | backed for time. The 20 MB is arithmetic (5M × 4 B), not measured. |
| 5M peak without pre-sizing 1,487 to 1,515 MiB | yes (`NO_RESERVE=1`) | yes | yes (about 1.5) | backed. Thin margin (A6-07). |
| Parse 63 to 65 MiB/s, so step 3 is skipped | yes (`evtx_throughput`) | yes | yes (3.2) | backed. CPU time is reported, which is robust to load. |
| Facet 15 % slower | yes | yes | yes | backed and disclosed (A6-08) |
| App load to dataset (big sample, 1M) | yes (`perf_load_to_dataset`) | yes | yes | numbers backed. The "difference is load" reading is not (A6-04). |
| UI-thread work at load end: 6.4 to 9.3 ms, now none | before: yes; after: by construction | yes | yes | backed by code read: `loader.rs` builds `Dataset::new` on the worker thread |
| App flip 1M: 0.89 to 1.44 ms before, 0.15 to 1.55 µs after | yes (`perf_flip`) | yes | yes (0.56, 2.82) | backed |
| RSS plateau about 560 MiB, 6 MiB with the tunable | yes (`perf_rss_open_reopen_cancel`) | yes, 2 default runs | yes | backed. Owner-accepted. |
| Window numbers (first paint, frames, RSS with window) | pending runs listed | none | n/a | **not measured**. Pending on workspace 3 (A6-05). |

No release build or benchmark was run by the auditor (constraint), so no number was reproduced.

## TWEAK verdicts

`grep -rn "TWEAK:" crates/` gives 17 lines. The line numbers are at `ff6dcfd`. Every TWEAK line was left in place, unchanged.

| # | File:line | Original text | Verdict | Reasoning and evidence | Change and proving test (adopt now) |
|---|---|---|---|---|---|
| T1 | `crates/core/src/evtx_source.rs:232` | "downcast the panic payload and include it in the issue message so a parser panic is diagnosable." | adopt later | This is useful for examiners, and the issue message is the only record in the GUI. The path cannot be tested today: ledger item "`catch_unwind` path never triggered by a test" is open and needs a test-only panic hook. Without that test the change would break the "every fix gets a test" rule. | Do it in the same change that adds the panic hook. Test: an injected panic `"boom"` gives a `ChunkPanic` message containing `boom`. |
| T2 | `crates/core/src/load.rs:134` | "after a store error the tick cancels the ingest, so the evidence guard is not verified on this path; verify before returning if integrity matters here." | reject | The description is accurate: `ingest_path_with` returns `Cancelled` before `guard.verify()` (`evtx_source.rs:108-111`). But on this path the load returns `Err` and no data is shown or kept. ADR-028 compares the evidence for data that was ingested. The file was opened read-only either way. The user's Cancel takes the same path, so the change would add a full re-hash to a failure path for no result. | — |
| T3 | `crates/core/src/model.rs:112` | "implement `Display` for `IssueCode` so the issues panel can print stable words instead of relying on `{:?}`." | adopt later | `shell.rs:287` prints `format!("{:?}", issue.code)`. Debug output of a fieldless enum is the variant name, so today it is stable but tied to Rust identifiers. That matters once issue codes are exported or shown in reports, which v0.1 does not do yet. Schedule it with the issues-panel or export work. | — |
| T4 | `crates/core/src/time.rs:95` | "an `Ok` instant that is not a whole 100 ns tick is floored silently; return `None` or document the alignment if sub-tick instants ever reach the store." | reject | `instant_to_filetime` has no non-test caller (`grep -rn instant_to_filetime crates/`: only the proptest in `time.rs:171-173`). Every EVTX instant comes from `filetime_to_instant`, so it is tick-aligned (ADR-027; v0.1 is EVTX only). Revisit only if a non-FILETIME source appears. | — |
| T5 | `crates/core/src/filter.rs:63` | "this allocates a Vec per call; a direct `get(dir, pos)` would remove the one-element allocation in `Dataset::id_at`." | adopt later | The description is accurate: `id_at` runs once per visible row per frame (`table.rs:238`), about 40 one-element allocations per frame. The P1 rule says "a gain that cannot be measured is reported as a negative result and not committed", and this one is below measurement at 60 Hz. Do it with T16 when the filter bar lands, as `FilterResult::get(dir, pos) -> Option<u32>` with `rows()` built on it. | — |
| T6 | `crates/core/src/filter.rs:216` | "handle event codes and levels through the same empty-set early return so all constrained fields share one rule." | reject | The premise does not apply. Channels, providers and hosts are interned, so a constrained field can compile to an empty set (unknown names), and only that case needs the early return. Event codes and levels are raw values, and `codes`/`levels` are `Some` only when non-empty (`filter.rs:218-220`), so they can never be "constrained and empty". The rule is already the same for all fields. | — |
| T7 | `crates/core/src/store.rs:68` | "the map key and the vector currently hold two allocations per distinct string; an `Rc<str>` or index-based interner would halve that." | reject | The cost is per distinct string, not per row. Providers, channels, hosts, users and domains number in the thousands at most, capped by `max_strings`, so this is kilobytes against a 1.4 GiB store. Not measurable (P1 rule). `Rc<str>` would also make `Store` `!Send`, which breaks moving it from the loader thread (`loader.rs`, `Arc<Dataset>`). | — |
| T8 | `crates/core/src/store.rs:347` | "pre-check all five interners before mutating any of them, so a failed push leaves the interners untouched as well as the columns." | reject | No caller can observe the partial state. The only production caller, `load_evtx`, parks the first `StoreError`, stops the ingest and returns `Err`, which drops the builder (`load.rs:116-137`). Revisit if pushes ever become recoverable. | — |
| T9 | `crates/app/src/severity.rs:56` | "expose the 10 px shape and 6 px gap as constants so the column-width test cannot drift." | **adopt now** | The description is accurate: the width test hard-codes `16.0 +` (`table.rs:627`) for the `px(10.)` shape plus the `.gap(px(6.))` in `marker`. Changing either one silently invalidates the test. AGENTS.md allows sizes to be imported from code as inputs. | Add `pub const MARKER_SHAPE_PX: f32 = 10.0; pub const MARKER_GAP_PX: f32 = 6.0;` in `severity.rs`, used in `marker`. In `table.rs:627`, replace `16.0` with `MARKER_SHAPE_PX + MARKER_GAP_PX`. Proof: set the gap to 40 and confirm the Level width test fails, then revert. |
| T10 | `crates/app/src/bench.rs:128` | "this panics on an empty slice; return `Option` or add `debug_assert!(!sorted.is_empty())` to make the precondition explicit." | reject | The precondition is already enforced by the only caller. `report()` is called only from `tick` when `record` returns true, which needs `frame_ms.len() >= FRAMES` with `FRAMES = 1200` (`bench.rs:20,99,123`). The watchdog path calls `emit` with a message and never calls `report`. The doc already states "non-empty". | — |
| T11 | `crates/app/src/main.rs:82` | "on Unix, compare `(dev, ino)` to close the symlink race between canonicalise and open." | **adopt now** (reworded) | The stated reason is wrong: `(dev, ino)` is also checked before the write (`emit` writes `--out` later), so it does not close the race either. But the change fixes a real gap that the TWEAK does not name. `canonicalize` does not detect a **hard link** to an input file, so `--out` could overwrite evidence through a second name. That breaks hard rule 1, through a developer flag only. The change is std-only (`std::os::unix::fs::MetadataExt`) with no new dependency. | On Unix, `same_file` first compares `metadata().dev()/ino()` when both paths exist, then falls back to the current check. Test: create a temp file plus `std::fs::hard_link`, and assert `check_out_path` returns `Err("--out names an input file…")`. Break-check: remove the inode branch; the test must fail. |
| T12 | `crates/app/src/theme.rs:95` | "build this with `serde_json` if the app ever gains it, so names and values are escaped and the structure is checked." | reject | Every interpolated value is a compile-time constant: palette names and `u32` colours formatted as `#rrggbb`. Nothing needs escaping. `nenrin-app` has no `serde_json` dependency, and adding one needs approval (hard rule 7) for no behaviour change. The theme install already parses the JSON at start, so a malformed string fails visibly. | — |
| T13 | `crates/app/src/loader.rs:80` | "keep the `JoinHandle` so the shell can join a finished loader or cancel it when the window closes; today the thread is detached." | adopt later | The description is accurate: if the shell is dropped mid-load, the worker parses to the end and then fails to send. Reopen already cancels the old load (`shell.rs:91-93`). A simpler fix than a `JoinHandle` is `impl Drop for LoadHandle { fn drop(&mut self) { self.cancel() } }`. Whether closing the window ends the process on Linux needs a window run, so this is not adopted now. | — |
| T14 | `crates/app/src/shell.rs:97` | "a generation token would retire the previous poll loop immediately instead of letting it observe the new handle." | reject | Harmless as written. An old loop that sees the new handle polls it, and `poll_load` is idempotent: the first loop to get the result sets `loading = None`, and the other returns `true` on its next tick (`shell.rs:116-118`). The cost is at most one extra 100 ms timer per superseded open until the new load ends. | — |
| T15 | `crates/app/src/shell.rs:275` | "this rebuilds every issue row each frame; a virtualized list would keep large issue sets cheap." | adopt later | The description is accurate, but it is bounded: at most `ISSUES_SHOWN = 1000` rows, and only while the panel is open. No frame data with the panel open exists (window run needed). Schedule it with the issues panel UI work and measure it with `--bench` on a file with 1000 or more issues. | — |
| T16 | `crates/app/src/data.rs:62` | "`FilterResult::rows` allocates a Vec for the one-element range; a direct accessor would remove this per-cell allocation." | adopt later | Same change as T5. It is per row, not per cell: `row_cached` resolves once per row (`table.rs:289-300`). | — |
| T17 | `crates/app/src/table.rs:466` | "remove this workaround once gpui-component recalculates the visible leaf-column range on first layout." | adopt later | It depends on an upstream fix, and the toolkit is pinned to `gpui-kit = "=0.12.0"` (hard rule 6). Audit 5 item 5 (no automated guard) is still open. Re-test on the next approved toolkit bump. | — |

Totals: adopt now 2 (T9, T11). Adopt later 7 (T1, T3, T5, T13, T15, T16, T17). Reject 8 (T2, T4, T6, T7, T8, T10, T12, T14).

## What you could not verify

- **No release build or benchmark** was run (constraint), so no performance number was reproduced. The verdicts above rest on the reports' commands, readings and load averages, plus a code read.
- **No window was opened.** The level 0 wording on screen, first paint, frame intervals, RSS with a window, and the T13 and T15 behaviour all need the pending runs on workspace 3.
- Windows and macOS were not checked. CI is the gate.
- The duplicate-doc scan for A6-02 was a script over adjacent `///` lines. A duplicate separated by an attribute or a blank `///` line would be missed.
- The fix for adopt-now T11 was not prototyped. The claim that `canonicalize` misses hard links comes from POSIX semantics (a hard link is a second directory entry, not a symlink) and was not tested here.
- The cause of the facet slowdown (A6-08) and of the 1M load delta (A6-04) was not investigated: both need release measurements.
