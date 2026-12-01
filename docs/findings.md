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
| User heuristic shows the group as user for 4728 and 4732; golden snapshot is provisional | medium | open: per-event-id attribution not scheduled |
| A record with a FILETIME beyond year 9999 is skipped, not kept as unknown | medium | accepted: documented in `docs/06-decisions.md` amendment; revisit with an own header read |
| All-zero chunks skipped silently | low | fixed (`chunks_empty`, M0 round 2) |
| `build_message` depth and early stop | low | fixed (depth cap, M0 round 2) |
| `catch_unwind` path never triggered by a test | low | open: needs a test-only panic hook |
| Byte-flip fuzz too weak (one small file) | low | open: stronger loop on `security.evtx` |
| `bytes_read` misnamed | low | fixed (`source_bytes`, M0 round 2) |
| `gpui-kit` `assets` feature pulls HTTP and TLS crates (`hyper`, `rustls`, `ring`, `tokio`) | medium | open: test whether the feature can be dropped |
| `--bench` prints nothing on Windows release builds | low | scheduled: M2a Part B, item 2 |
| `--bench` hangs without a visible workspace, no watchdog | low | scheduled: M2a Part B, item 2 |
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
| F1 descending order puts unknown timestamps first | medium | scheduled: M2a Part A, item 1 (owner chose unknown last in both directions) |
| F2 `partial_tail` subtraction in `chunks_empty` untested | medium | scheduled: M2a Part A, item 2 |
| F3 Unicode text search misses (Greek final sigma, `ß`) | low | scheduled: M2a Part A, item 3 |
| F4 `TooManyRows` and `ArenaFull` untested | low | scheduled: M2a Part A, item 4 |
| F5 unchecked `start + len` in row accessors | low | scheduled: M2a Part A, item 4 |
| F6 "sorts last" keys on `status != Ok` | low | scheduled: M2a Part A, item 5 |
| F7 `event_code == u32::MAX` stored absent plus a flag | low | accepted: unreachable for EVTX, flagged |
| F8 whitespace-only text filter narrows results | low | scheduled: M2b (UI trims, slice U3) |
| F9 `with_capacity` aborts on absurd sizes | low | scheduled: M2a Part A, item 4 |
| F10 three wrong citation lines in the design plan | low | open: design agent, with the next design edit |
| F11 dark control border below 3:1 on `raised`, hover, selected surfaces | low | open: design agent |
| F12 benchmark wording on RSS and sort key size | low | fixed (`4539f7f`) |
| F13 `docs/02-architecture.md` section 4 limits differ from the code | low | fixed (`4539f7f`, "v0.1 as built" note) |
| F14 commit hygiene (74-character subject, missing dependency justification, `MERGE` type) | nit | accepted: rules restated in the M2a brief |

## Standing items (not tied to one audit)

- Parse speed is 34 MiB/s against a 50 MiB/s target; `rayon` waits for a measured need.
- Text search is the slow filter path (about 82 ms at 1M, 444 ms at 5M); optimise later.
- The first run after each GPUI build is slow (p95 47 ms, cause unknown).
- Windows is covered only by CI; no manual Windows run yet.
- Windows runner details in `docs/05-ci-windows.md` are unverified.
