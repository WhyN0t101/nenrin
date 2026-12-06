# Findings ledger

One place for every finding from the independent audits: what it was, what happened to it, and where it is tracked. The full reports are in `docs/audits/`; agent reports are in `docs/reports/`; this table is the summary. Status values: **fixed** (with the commit or round), **scheduled** (assigned to a brief), **open** (logged, not scheduled), **accepted** (deliberate, reason given).

Rule: every audit appends its findings here, and its report is copied into `docs/audits/`, in the same commit that merges the round. Reports live in the repository, never only in a scratchpad.

## Audit 1: M0 (`integrate/m0` at `89147d2`, critical tier)

Report: `docs/audits/audit-1-m0.md`. Verdict: do not merge as is (two blockers).

| Finding | Severity | Status |
|---|---|---|
| CI `lint` failed: Linux system packages missing | high | fixed (`08279ee`) |
| `deny` failed: `0BSD` not in the allowlist | high | fixed (`08279ee`) |
| Evidence guard at ingest level untested | medium | fixed (M0 round 2) |
| Locator test could not tell file chunk number from enumeration index | medium | fixed (M0 round 2) |
| Dead `validate_checksums` setting | low | fixed (M0 round 2) |
| User heuristic shows the group as user for 4728 and 4732; golden snapshot is provisional | medium | scheduled: M2c (ADR-032: actor, except logon events use the logging-on account; golden snapshot stays provisional until then) |
| A record with a FILETIME beyond year 9999 is skipped, not kept as unknown | medium | accepted: documented in `docs/06-decisions.md` amendment; revisit with an own header read |
| All-zero chunks skipped silently | low | fixed (`chunks_empty`, M0 round 2) |
| `build_message` depth and early stop | low | fixed (depth cap, M0 round 2) |
| `catch_unwind` path never triggered by a test | low | open: needs a test-only panic hook |
| Byte-flip fuzz too weak (one small file) | low | open: stronger loop on `security.evtx` |
| `bytes_read` misnamed | low | fixed (`source_bytes`, M0 round 2) |
| `gpui-kit` `assets` feature pulls HTTP and TLS crates (`hyper`, `rustls`, `ring`, `tokio`) | medium | open: test whether the feature can be dropped |
| `--bench` prints nothing on Windows release builds | low | fixed (M2a: `--out FILE`) |
| `--bench` hangs without a visible workspace, no watchdog | low | fixed (M2a: 60 s watchdog, exit code 3) |
| `render_td` regenerates the row per cell | low | open: no measurement, logged |
| CI actions pinned by tag, not SHA | info | open: pin before any release build |
| `push` on `integrate/**` plus `pull_request` double-runs | info | accepted |
| `fetch-samples.sh` accepts `-` hashes; partial downloads; no cache | medium | fixed (`--strict`, temp file); cache open |

## Audit 2: M0 fixes (`9893536`, targeted)

Report: `docs/audits/audit-2-m0-fixes.md`. Verdict: merge as is.

| Finding | Severity | Status |
|---|---|---|
| `chunks_empty` counted slots of a non-EVTX file | low | fixed (M1, `e2623fd`) |
| Truncated file (cut inside a chunk) reported `Complete` | medium | fixed (M1, `e2623fd`) |
| `docs/02-architecture.md` still showed `bytes_read` | low | fixed (`83b97f7`) |
| `fetch-samples.sh` kept an older copy on a hash mismatch | low | fixed (M1, `e2623fd`) |
| Checksum test guards the value, not the wiring | info | accepted |

## Audit 3: M1 (`8043655`, comprehensive tier)

Report: `docs/audits/audit-3-m1.md`. Verdict: merge as is.

| Finding | Severity | Status |
|---|---|---|
| F1 descending order puts unknown timestamps first | medium | fixed (M2a `9140b78`; owner chose unknown last in both directions) |
| F2 `partial_tail` subtraction in `chunks_empty` untested | medium | fixed (M2a `400dc59`) |
| F3 Unicode text search misses (Greek final sigma, `ß`) | low | fixed (M2a `41b5560`); message-side revert survives, see audit 4 finding 2 |
| F4 `TooManyRows` and `ArenaFull` untested | low | fixed (M2a `1b458de`) |
| F5 unchecked `start + len` in row accessors | low | fixed, untestable on 64-bit (M2a `1b458de`) |
| F6 "sorts last" keys on `status != Ok` | low | fixed (M2a `2ae0126`) |
| F7 `event_code == u32::MAX` stored absent plus a flag | low | accepted: unreachable for EVTX, flagged |
| F8 whitespace-only text filter narrows results | low | scheduled: M2b (UI trims, slice U3) |
| F9 `with_capacity` aborts on absurd sizes | low | fixed (M2a `1b458de`) |
| F10 three wrong citation lines in the design plan | low | open: design agent, with the next design edit |
| F11 dark control border below 3:1 on `raised`, hover, selected surfaces | low | open: design agent |
| F12 benchmark wording on RSS and sort key size | low | fixed (`4539f7f`) |
| F13 `docs/02-architecture.md` section 4 limits differ from the code | low | fixed (`4539f7f`, "v0.1 as built" note) |
| F14 commit hygiene (74-character subject, missing dependency justification, `MERGE` type) | nit | accepted: rules restated in the M2a brief |

## Audit 4: M2a (`94d8728`, comprehensive tier)

Report: `docs/audits/audit-4-m2a.md`. Verdict: merge as is. Agent reports: `docs/reports/m2a-core.md`, `docs/reports/m2a-app.md`. App behaviour was not run by the auditor; the orchestrator ran the release app on the headless output and checked two screenshots.

| Finding | Severity | Status |
|---|---|---|
| 1 Message column header not drawn (blank in the screenshots) | medium | fixed in M2b (`c2427be`, re-render for four frames after start and resize); window-verified on a headless output only, no automated guard (a draw test survived its break and was removed); owner-screen check pending; see audit 5 §5 |
| 2 Message-side per-char lowercase revert survives (sigma test never ends a word in Σ) | low | fixed (M2b `11204da`) |
| 3 Cancel checks in the loader are each removable alone | low | fixed (M2b `11204da`, one test per check) |
| 4 Progress `issues` count unguarded | low | fixed (M2b `11204da`) |
| 5 Loader: empty list, 65,536 sources and duplicate paths untested (duplicates load twice) | low | fixed (M2b `11204da`); duplicates load twice, documented; the 65,535-source boundary is still untested (audit 5 finding 11a) |
| 6 `Instant` doc contradicts `has_instant` for `AssumedTz` | low | fixed (M2b `0fd5b51`) |
| 7 Loader progress counts the partial tail early; not linear | low | accepted |
| 8 `⏎` glyph is not muted | low | open: needs a text run, U2 |
| 9 Selection index moves to another event when the sort flips | low | fixed (M2b `9108e41`) |
| 10 `is_truncated` counts chars, wide glyphs differ | low | fixed (M2b `9108e41`; range tables, not full Unicode width data) |
| 11 `source_index` reverses all rows; U2 must page through core `FilterResult` (unknown last) | info | fixed (M2b `9108e41`) |
| 12 Sample tests pass silently when samples are missing locally | info | accepted: CI fails them |
| 13 `cargo test -p nenrin-app --lib` has no lib target | info | accepted: use `--bin nenrin` |
| 14 `--out PATH` writes any path; `expect` on window creation | info | accepted |
| 15 Ledger lagged | info | fixed (this commit) |
| 16 Dark control line below 3:1 on raised, hover, selected (same as audit 3 F11) | low | open: design agent |
| Release binary is 234 MB (plan target under 60 MB; `debug = 1` in the release profile) | medium | fixed (ADR-033): 45.4 MB shipped, debug info in `nenrin.dwp` |

## Audit 5: M2b (`3ac7896`, comprehensive tier)

Report: `docs/audits/audit-5-m2b.md`. Verdict: merge after small fixes (done). Agent reports: `docs/reports/m2b-core.md`, `docs/reports/m2b-app.md`. 46 break tests were run on a copy; no evidence-safety blocker; the time arithmetic was checked with python.

| Finding | Severity | Status |
|---|---|---|
| 1 `row_text` (store fields to cells) untested; five breaks passed | medium | fixed (`e589baf`) |
| 2 `std::env::args()` panics on a non-UTF-8 file name | medium | fixed (`4d2268d`, `args_os`) |
| 3 A non-EVTX file replaces the table with an empty one instead of keeping the previous state | medium | scheduled: M2c (with the filter bar) |
| 4 A loader-thread panic looked like a cancel | low | fixed (`6f0c6f8`) |
| 5 Header fix has no automated guard; "four frames" found by trial | low | open: window check on the owner's screen; better trigger is measuring the table bounds |
| 6 Unknown time not muted, raw value not shown | low | scheduled: M2c (inspector shows `ts_raw`) |
| 7 `--out` could overwrite an input file | low | fixed (`4d2268d`) |
| 8 `position_of` scans all rows on a sort flip | low | fixed (P1: `43dba1c`, `772cfe6`; binary search, under 0.05 ms at 5M, flip 0.15 to 1.55 µs at 1M) |
| 9 Commit subject of `c2427be` is 73 characters | low | accepted |
| 10 Real-data table shows the group as `user` (known-wrong attribution, ADR-032) | low | scheduled: M2c |
| 11 Test gaps: 65,535 sources, `issue_label(2)`, `issue_total` | low | `issue_label` and `issue_total` fixed (`e589baf`); the 65,535-source test is scheduled: next core round |
| 12 Ledger lagged; benchmark note cites numbers with no artifact | info | fixed (this commit; numbers marked) |
| 13 Opening during a load briefly builds two stores | info | accepted (owner, 2026-12-04): RSS after reopen plateaus about 560 MiB at 1M rows from glibc retention, not a leak (305 MiB with `glibc.malloc.mmap_threshold`); no `unsafe` `mallopt`; see `docs/reports/p1-app.md` |
| 14 Level 0 shows `Unknown` | info | fixed (P1: `f0e2535`; owner chose "Information" with a LogAlways tooltip) |

## Lean pass and test audit (`0d0cd73`)

Reports: `docs/reports/lean-pass.md`, `docs/reports/test-audit.md`. No separate audit; the orchestrator ran fmt, clippy, 124 tests, a window check on the owner's screen and CI on both platforms.

| Finding | Status |
|---|---|
| Unused Chromium time conversion, unused `EventFlags` bits, a duplicate constant, duplicated row-to-text code | fixed (removed) |
| 5 trivial, 2 duplicate and weak tests | fixed: 10 deleted, 13 rewritten to spec literals with a break proof each |
| Panic-guard test cannot be proven without a non-test hook | open |
| `gpui-kit` `assets` feature pulls `tokio`, `hyper`, `rustls`, `ring` (target-gated) | accepted: the app uses the toolkit icons it provides; revisit if icons are bundled |
| Release binary size | fixed (ADR-033) |

## Audit 6: P1 (`ff6dcfd`, comprehensive tier, first TWEAK review)

Report: `docs/audits/audit-6-p1.md`. Verdict: no blocker. Fixes: `docs/reports/p1-audit-fixes.md`, merged in `2ee42ee`.

| Finding | Severity | Status |
|---|---|---|
| A6-01 LogAlways tooltip test had no negative case | minor | fixed (`4612c10`) |
| A6-02 Doc pass duplicated summary lines on 13 items | minor | fixed (`5b72084`) |
| A6-03 `render_td` and `Severity` docs wrong | minor | fixed (`6d5c6f7`) |
| A6-04 1M load delta "is machine load" not supported by the numbers | minor | open: re-run `perf_load_to_dataset` back to back at load under 2, or call it unexplained |
| A6-05 No 5M window run; "under 2 s to first table" measured only to the dataset | minor | partly fixed: window runs in `benchmarks/p1-window.md` (60 Hz at 62k, 1M, 5M during load); load to first table frame blocked by P1-W1 |
| P1-W1 `--bench` does not wait for the load, so `first_paint_s` is the empty window and 5M frames are mid-load | minor | open: bench should start after the first table frame and report load-to-table time; next app round |
| A6-06 Ledger lagged on audit 5 items 8 and 14 | minor | fixed (this commit) |
| A6-07 5M peak 1,487 to 1,515 MiB against a 1,536 MiB gate, thin margin | note | open: re-check on CI or Windows before v0.1 release notes |
| A6-08 Facet filter about 15 % slower at 5M (12.6 to 13.4 ms) | note | accepted: far under the 60 ms gate; bisect when facets are next touched |
| A6-09 `position_of` benchmark resolution coarser than the effect | note | accepted |
| A6-10 Pending window commands need the owner's workspace 3 confirmation | note | accepted: standing rule |

### TWEAK record

Owner proposals judged by audit 6 (`AGENTS.md`, "TWEAK annotations"). All 17 lines were removed in this commit; line numbers are at `ff6dcfd`. Full reasoning is in the audit report.

| # | File:line | Original text | Verdict | Outcome |
|---|---|---|---|---|
| T1 | `crates/core/src/evtx_source.rs:232` | downcast the panic payload and include it in the issue message so a parser panic is diagnosable. | adopt later | scheduled with the panic-guard test hook (audit 1 item) |
| T2 | `crates/core/src/load.rs:134` | after a store error the tick cancels the ingest, so the evidence guard is not verified on this path; verify before returning if integrity matters here. | reject | load returns `Err`, no data kept; ADR-028 covers ingested data |
| T3 | `crates/core/src/model.rs:112` | implement `Display` for `IssueCode` so the issues panel can print stable words instead of relying on `{:?}`. | adopt later | scheduled with issues-panel or export work |
| T4 | `crates/core/src/time.rs:95` | an `Ok` instant that is not a whole 100 ns tick is floored silently; return `None` or document the alignment if sub-tick instants ever reach the store. | reject | no non-test caller; EVTX instants are tick-aligned (ADR-027) |
| T5 | `crates/core/src/filter.rs:63` | this allocates a Vec per call; a direct `get(dir, pos)` would remove the one-element allocation in `Dataset::id_at`. | adopt later | scheduled: M2c filter bar, with T16 |
| T6 | `crates/core/src/filter.rs:216` | handle event codes and levels through the same empty-set early return so all constrained fields share one rule. | reject | codes and levels cannot be constrained and empty |
| T7 | `crates/core/src/store.rs:68` | the map key and the vector currently hold two allocations per distinct string; an `Rc<str>` or index-based interner would halve that. | reject | kilobytes only; `Rc<str>` makes `Store` `!Send` |
| T8 | `crates/core/src/store.rs:347` | pre-check all five interners before mutating any of them, so a failed push leaves the interners untouched as well as the columns. | reject | no caller can observe the partial state |
| T9 | `crates/app/src/severity.rs:56` | expose the 10 px shape and 6 px gap as constants so the column-width test cannot drift. | adopt now | fixed (`3962d4b`) |
| T10 | `crates/app/src/bench.rs:128` | this panics on an empty slice; return `Option` or add `debug_assert!(!sorted.is_empty())` to make the precondition explicit. | reject | only caller guarantees 1,200 frames |
| T11 | `crates/app/src/main.rs:82` | on Unix, compare `(dev, ino)` to close the symlink race between canonicalise and open. | adopt now (reworded) | fixed (`fe8c791`): closes the hard-link gap to an input file |
| T12 | `crates/app/src/theme.rs:95` | build this with `serde_json` if the app ever gains it, so names and values are escaped and the structure is checked. | reject | all values are compile-time constants; new dependency for no change |
| T13 | `crates/app/src/loader.rs:80` | keep the `JoinHandle` so the shell can join a finished loader or cancel it when the window closes; today the thread is detached. | adopt later | scheduled: M2c, as `Drop for LoadHandle` cancelling; needs a window run |
| T14 | `crates/app/src/shell.rs:97` | a generation token would retire the previous poll loop immediately instead of letting it observe the new handle. | reject | `poll_load` is idempotent; cost one timer |
| T15 | `crates/app/src/shell.rs:275` | this rebuilds every issue row each frame; a virtualized list would keep large issue sets cheap. | adopt later | scheduled with issues-panel work; measure with `--bench` |
| T16 | `crates/app/src/data.rs:62` | `FilterResult::rows` allocates a Vec for the one-element range; a direct accessor would remove this per-cell allocation. | adopt later | scheduled: M2c filter bar, with T5 |
| T17 | `crates/app/src/table.rs:466` | remove this workaround once gpui-component recalculates the visible leaf-column range on first layout. | adopt later | re-test on the next approved toolkit bump |

## Standing items (not tied to one audit)

- Parse speed: fixed in P1 measurement, 63 to 65 MiB/s single thread against the 50 MiB/s target (`benchmarks/p1-core.md`).
- Text search: fixed in P1, 36 to 39 ms at 5M (was 1,079 to 1,181 ms).
- Level 0: fixed in P1, shows "Information" with a LogAlways tooltip.
- A shared build folder across worktrees once served a stale test binary (2026-12-01); always rebuild after merges before trusting a failure.
- The first run after each GPUI build is slow (p95 47 ms, cause unknown).
- Windows is covered only by CI; no manual Windows run yet.
- Windows runner details in `docs/05-ci-windows.md` are unverified.

## Audit 7: M2c (`5db40de`)

Report: `docs/audits/audit-7-m2c.md`. Verdict: no blocker (0 major, 11 minor, 6 notes). Fix round: `docs/reports/m2c-fix-core.md`, `docs/reports/m2c-fix-app.md`; briefs `docs/briefs/m2c-fix-brief.md`. No `TWEAK:` lines existed at the audit.

| Finding | Severity | Status |
|---|---|---|
| F1 filtering state stays on after an invalid form | minor | fixed (M2c fix round, `tracker.rs`); window check pending |
| F2 a newer filter drops the old result but the old scan runs on | minor | open: next round |
| F3 sibling group and computer-account event ids fall back to Target-then-Subject | minor | open: next round (ADR-032 table) |
| F4 no truncated-file test for `raw_xml` | minor | fixed (M2c fix round) |
| F5 unreadable source file shown as "not found" | minor | fixed (M2c fix round) |
| F6 hash and read of a chosen file are two steps | minor | open: next round |
| F7 typed time can overflow after the zone shift | minor | fixed (M2c fix round) |
| F8 out-of-range time shows "unknown time" in the cell | minor | fixed (M2c fix round); window check pending; closes audit 5 item 6 for the cell |
| F9 palette tokens unused | minor | fixed (M2c fix round) |
| F10 `AGENTS.md` core row lacked `raw_xml` | minor | fixed (merge commit) |
| F11 `docs/09` M2c status | minor | fixed (merge commit) |
| N1 4648 Subject versus Target | note | open: one line in ADR-032, next round |
| N2 zone shift saturates near 2262 | note | open: accepted display limit |
| N3 zone toggle rescans with no time filter | note | open: next round |
| N4 `chrono` approval record | note | closed: justification in commit `021123d` body, approval recorded in the app report |
| N6 huge-range test fails by memory exhaustion | note | fixed (M2c fix round, `max` parameter) |

Closed by M2c: audit 5 items 3 and 11a; T1, T5, T13, T16; F11 (audit 3) and audit 4 item 16; audit 5 item 6 (inspector and cell). Still open: A6-04, A6-07, P1-W1 numbers (window run).

Window runs of M2c (`benchmarks/m2c-window.md`): three defects found and fixed (`0dfc87a`, `cb55df2`, `3efb396`); F1 and F8 verified in the window. New minor items for the next round: Provenance size line shows "(0 MB)" for small files; the locator label "record N" can be mistaken for `<EventRecordID>`; "Verify hash" on a missing file drops the expected path, size and SHA-256 from the pane. The P1 bench numbers (`benchmarks/p1-window.md`) for load and frames were taken with the synthetic-table bench and are not valid for real data; the corrected 1M load is 8.05 s and 62k is 0.60 s.


## Audit 8: R1 and R1b (`fec8015`, two auditors, no proven blocker)

Reports: `docs/audits/audit-8a-r1b.md` (histogram, brush, pivots, groups) and `docs/audits/audit-8b-r1.md` (worker, export, carry-over, release). Fix round: briefs `docs/briefs/r1-fix-brief.md`; reports `docs/reports/r1-fix-core.md`, `r1-fix-app.md`, `r1-fix-release.md`. Statuses below are from those reports and the merge on `integrate/r1`; none is verified in a window or on Windows yet.

| Finding | Severity | Status |
|---|---|---|
| 8a F1 second full scan after load (+19 MiB) | conditional blocker | fixed (`Dataset::first`, one scan); 5M sum 1,412 MiB, three release readings |
| 8a F2 Clear and Clear all did not refilter | major | fixed (one replace path); window check pending |
| 8a F3 stale group count after reopen; F4 zone toggle during a scan | minor | fixed |
| 8a F5 repeated clock-change hour | minor | brush: limit stated in words; time pivot: to be disabled in a repeated local hour (owner decision 2026-12-06), follow-up open |
| 8a F6 brush end test gap; F11 strip edge cases | minor | fixed |
| 8a F7 R1b promotion not recorded; F8 dead_code allows | minor | fixed (`5e18a07`) |
| 8a F9 `filter_with_histogram` +21 ms with a time range | note | accepted: the app caches the context scan, so brushing never rescans |
| 8a F10 order of rows without an instant | note | fixed (core fix round) |
| 8a F12 `group_counts` at 100k distinct values, shuffled time: 92 to 99 ms against the 50 ms gate | note | accepted as a known limit (owner 2026-12-06); optimise next round |
| 8b W1 `Worker::drop` hang | major | fixed, test with a flooding fake worker |
| 8b W2 untrusted count bound | minor | fixed |
| 8b W3 Raw XML worker path untested | minor | fixed (test) |
| 8b W4 Hello version check untested | minor | fixed (test) |
| 8b W5 overwrite race at rename | minor | fixed |
| 8b W6 manifest lacked per-source status | minor | fixed (`9a4a1b9`) |
| 8b W7 no wall-clock bound on the worker | minor | fixed (silence limit); no-new-privileges approved as follow-up (needs rustix `thread` feature) |
| 8b W8 Windows Job Object never run | minor | open: Windows CI runs the test; owner's manual Windows run deferred (checklist extended) |
| 8b W9 fallback hash ignored cancel | minor | fixed |
| 8b W10 release checksum job | minor | fixed (`scripts/release-sums.sh`); needs a dry-run dispatch |
| 8b W11 stale README, docs/09, ADR-025 text | minor | fixed (`5e18a07`) |
| 8b W12 distribution group ids | minor | fixed; ADR-032 amended |
| 8b N1 abort classification and cap test | note | fixed (cap test pinned, inferred cause worded as inferred) |
| 8b N2 unparsable `--memory-limit` | note | fixed (worker refuses to run uncapped) |
| 8b N3 worker string length | note | fixed (host clamps) |
| 8b N4 bidi controls in CSV | note | fixed; ADR-018 amended |
| 8b N5 5M margin | note | measured 1,412 MiB (fix round); `perf.yml` reading on CI and Windows pending |
| 8b N6 actions pinned by tag | note | fixed (all three workflows pinned by SHA with the tag in a comment) |

A6-04 stays unexplained (`benchmarks/r1-app.md`). A6-07: 5M sum with the worker 1,412 MiB in the fix round; CI and Windows readings pending. Audit 7 items F2, F3, F6, N1, N3 and T3 are closed by R1 (audit 8b item 14).

## Window run 2026-12-06 (workspace 3, `integrate/r1`)

| Finding | Status |
|---------|--------|
| Groups Level label "Unknown" where the table says "Information" (level 0) | fixed (`9b4a55e`, one `severity::of_level` path) |
| Zone toggle moved the typed From/To range by the offset | fixed (`2cceb1c`, instants kept; a repeated-hour text stays as typed and rescans) |
| Killed worker: app stays alive, one partial source, issue "the parser process stopped unexpectedly; the source is partial (the process ended: signal: 9 (SIGKILL))" | passed |
| Close during a 2-file load leaves no `nenrin-parser` | passed (8-file load not tested) |
| Silent exits seen during the run | not a bug: the owner closed the windows |

Not verified in a window (owner decision 2026-12-06: skipped): the two fixes above, same-user pivot on an empty-user event, window minors (Provenance size, locator label, Verify hash on a missing file), a 1M-row set, Local time on the jiff build.

## MiniMax review round 2 (2026-12-06, read-only reports checked by the orchestrator)

Reports: `docs/reports/minimax-r2-ipc.md`, `minimax-r2-deadcode.md`, `minimax-r2-testgaps.md`, `minimax-r2-links.md`, `minimax-r2-claims.md`. None of these is fixed in v0.1.0; each is a candidate for the next round.

| Finding | Severity | Status |
|---------|----------|--------|
| ipc 13: `decode_report` takes up to about 2 million issues from one 16 MiB `Done` frame; the host never applies `MAX_STORED_ISSUES` (1,000), so a hostile worker costs about 100 MiB on the host (size estimated from the field layout, not measured) | minor | open; confirmed by reading `ipc.rs:666-676` and `host/mod.rs:455-465` |
| ipc 17: `clamp` uses `String::truncate`, which keeps the capacity, so a 16 MiB message stays a 16 MiB buffer for the life of the case | minor | open; confirmed in `host/mod.rs:494-498` |
| ipc 16: up to 64 batches of 256 decoded responses can sit in the channel, each response up to 16 MiB; the real ceiling depends on pipe speed and was not measured | minor | open, unmeasured |
| ipc 25: no total time or size budget per worker run; the silence timeout resets on every message | minor | open |
| ipc 31: a descendant of a killed worker could hold the pipe open and leak the reader thread | minor | open, unsure: not tested |
| No panic and no unchecked index or arithmetic on worker bytes in `ipc.rs` or `host/` (26 allocation and loop sites cleared) | note | confirmed by reading |
| `RowView::ts_precision` has no caller in the workspace | note | open: use it in the inspector or delete it |
| `verify_source_file` and `VerifyError` are called only by tests; the app verifies through `raw_xml_verified` | note | open |
| `RawXmlError::ChangedWhileReading` is never constructed but is decoded from the wire and handled in the app; not dead | note | no action |
| Test gap: `default_worker_path` (no test runs with `worker_path` unset), `raw_xml_with` in-process arms (the app always uses the worker) | minor | open. The report's rows for `apply_self`, `Job::new` and `Job::assign` were wrong: worker tests cover them (`crates/parser/tests/worker.rs`, memory cap and no-new-privs; Windows CI ran the Job Object test) |
| Docs: two false claims in `docs/windows-run-checklist.md` (sample URL, worker-failed wording) | minor | fixed (`ead0eb3`) |
| Docs: 27 broken paths of 471; 14 are plans in `docs/04-testing.md`, `docs/05-ci-windows.md` and `docs/design/v0.1-ui.md` that were never built or renamed, 7 are the `docs/09` shorthand, the rest are outputs of the Windows run | note | no action; they describe the long-term design |
