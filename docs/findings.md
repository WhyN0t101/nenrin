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
| 8 `position_of` scans all rows on a sort flip | low | open: measure at 5M |
| 9 Commit subject of `c2427be` is 73 characters | low | accepted |
| 10 Real-data table shows the group as `user` (known-wrong attribution, ADR-032) | low | scheduled: M2c |
| 11 Test gaps: 65,535 sources, `issue_label(2)`, `issue_total` | low | `issue_label` and `issue_total` fixed (`e589baf`); the 65,535-source test is scheduled: next core round |
| 12 Ledger lagged; benchmark note cites numbers with no artifact | info | fixed (this commit; numbers marked) |
| 13 Opening during a load briefly builds two stores | info | accepted (owner, 2026-12-04): RSS after reopen plateaus about 560 MiB at 1M rows from glibc retention, not a leak (305 MiB with `glibc.malloc.mmap_threshold`); no `unsafe` `mallopt`; see `docs/reports/p1-app.md` |
| 14 Level 0 shows `Unknown` | info | open: owner decision on the word |

## Lean pass and test audit (`0d0cd73`)

Reports: `docs/reports/lean-pass.md`, `docs/reports/test-audit.md`. No separate audit; the orchestrator ran fmt, clippy, 124 tests, a window check on the owner's screen and CI on both platforms.

| Finding | Status |
|---|---|
| Unused Chromium time conversion, unused `EventFlags` bits, a duplicate constant, duplicated row-to-text code | fixed (removed) |
| 5 trivial, 2 duplicate and weak tests | fixed: 10 deleted, 13 rewritten to spec literals with a break proof each |
| Panic-guard test cannot be proven without a non-test hook | open |
| `gpui-kit` `assets` feature pulls `tokio`, `hyper`, `rustls`, `ring` (target-gated) | accepted: the app uses the toolkit icons it provides; revisit if icons are bundled |
| Release binary size | fixed (ADR-033) |

## Standing items (not tied to one audit)

- Parse speed is 34 MiB/s against a 50 MiB/s target; scheduled: P1.
- Text search is the slow filter path (about 82 ms at 1M, 444 ms at 5M); scheduled: P1.
- Level 0 (all Security events) shows `Unknown`; owner decision pending (recommendation: "Information", as Event Viewer shows).
- A shared build folder across worktrees once served a stale test binary (2026-12-01); always rebuild after merges before trusting a failure.
- The first run after each GPUI build is slow (p95 47 ms, cause unknown).
- Windows is covered only by CI; no manual Windows run yet.
- Windows runner details in `docs/05-ci-windows.md` are unverified.
