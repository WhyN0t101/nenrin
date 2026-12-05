# R1 brief: release round (parser worker, export, carry-over, light theme, release workflow)

Status: scope approved by the owner on 2026-12-05 (decision round). `main` is at `73384cf` (M2c done, audit 7 without blocker). Work lands on `integrate/r1`. Rules in `AGENTS.md` apply, including Testing rules, the shared build folder and "Running the app window". Read first: `docs/09-review-and-v0.1-scope.md` (sections 4 and 5, with the 2026-12-05 amendment), ADR-009, ADR-018, ADR-025 (with its amendment), ADR-027, ADR-028, ADR-032, ADR-033 in `docs/06-decisions.md`, NEN-027 in `docs/08-backlog.md`, `docs/audits/audit-7-m2c.md`, `docs/findings.md` ("Audit 6", "Audit 7", window-run notes), `benchmarks/m2c-window.md`.

## Goal

Make the build safe for real evidence and shippable: the UI process never parses untrusted bytes (ADR-009, the release blocker), an analyst can export the filtered set with a manifest, the open audit items are closed, a light theme exists, and a tagged release workflow produces Linux and Windows builds with checksums and separate debug files.

## Owner decisions (fixed, do not reopen)

- Third crate `nenrin-parser` (ADR-025 amendment, already written). Host and IPC codec live in `nenrin-core`; the crate is a thin binary.
- Export C1 and C2 (CSV and JSONL plus manifest) is in this round (docs/09 §4 amendment, already written).
- T3 (`Display` for `IssueCode`) is in; T15 (virtualised issues list) is out.
- One round, one audit (audit 8). Windows run U7 happens on the owner's Windows machine after the merge; the tag comes last.
- No Windows run and no window opened by any agent. Window checks are **pending window run** items.

## Orchestrator-approved dependencies (and nothing else)

Each is justified in one line in the commit body that adds it. Any other dependency: stop and send the orchestrator a one-line request.

| Crate | Where | Why | Condition |
|-------|-------|-----|-----------|
| `rustix` (feature `process`) | `crates/core` or `crates/parser`, Linux only | safe `setrlimit` for the 2 GiB cap | already in `Cargo.lock` (1.1.6); reuse that version, no second copy |
| `windows-sys` (features for Job Objects only) | `crates/parser` or core host, Windows only | Job Object with memory limit and kill-on-close | reuse the 0.61.x already in `Cargo.lock`; list the exact features in the commit body |
| `libc` | not approved | use `rustix` | |

Workspace lint `unsafe_code = "deny"` stays. If the Job Object call needs `unsafe`, confine it to one module with `#![allow(unsafe_code)]` at that module only, one `// SAFETY:` comment per block, and a test. Report every `unsafe` block by file and line. `cargo deny` runs in CI and is not installed locally: say so, do not claim it passed.

## Agents, branches and ownership

| Agent | Branch | Files |
|-------|--------|-------|
| core | `feat/r1-core` | `crates/core/**`, `crates/parser/**`, root `Cargo.toml` and `Cargo.lock` (workspace member and approved deps only), `docs/reports/r1-core.md`, `benchmarks/r1-core.md` |
| app | `feat/r1-app` | `crates/app/**` except `theme.rs`, `docs/reports/r1-app.md`, `benchmarks/r1-app.md` |
| design | `feat/r1-design` | `crates/app/src/theme.rs`, `docs/design/v0.1-ui.md`, `docs/reports/r1-design.md` |
| release | `feat/r1-release` | `.github/workflows/release.yml`, `.github/workflows/perf.yml`, `scripts/**` (new files only), `docs/windows-run-checklist.md`, `docs/reports/r1-release.md` |

Order: core starts first. App starts after Part A items 1 to 4 (worker and host API) and F6 are on `integrate/r1`; until then it works only on items that need no core change. Design and release run in parallel with core. Each agent commits only to its own branch, stages only its own files (`git status` first), never pushes, never tags.

## Part A: core agent

1. **Worker and IPC codec.** New workspace member `crates/parser` (binary `nenrin-parser`, depends only on `nenrin-core`). In core: an `ipc` module (length-prefixed binary framing over stdin and stdout, versioned header, hard cap on frame size, typed errors, no panic on a lying length or a truncated frame) used by both ends. Do not use JSON for per-record traffic unless a measurement shows it meets the load gate below; hand-written encoding of the existing record types with `std` is the default. Request types: `ParseSource { path }` streaming records, issues and progress back; `RawXml { path, locator }`; `Cancel`. The worker opens inputs read-only.
2. **Host.** A core `host` module that spawns one worker per source, applies the limits, feeds `load` and `raw_xml` through it, and maps worker death to one partial source with a counted issue (`IssueCode` new variant for worker crash, worker memory-limit kill, worker protocol error, worker not found). Quarantine-on-crash: the failed source is marked and never retried automatically. The worker binary is found next to the running executable (`current_exe()` parent), name `nenrin-parser` plus the platform extension; an override through a parameter for tests.
3. **Limits.** 2 GiB cap per worker: `setrlimit` (address space or data, choose and justify by measurement) on Linux through `rustix`; Job Object with `JOB_OBJECT_LIMIT_PROCESS_MEMORY` and `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` on Windows. Dropping the host or the load handle kills running workers (extends T13). A worker that outlives the host must be impossible on both platforms; prove it with a test on Linux and a `#[cfg(windows)]` test.
4. **`ParserMode`.** `load` takes `ParserMode::{Worker, InProcess}`. `InProcess` exists only so core tests can compare worker output against in-process output (oracle: identical rows, locators, issue counts for every fixture in `tests/fixtures/evtx/`). The app MUST pass `Worker` everywhere; the audit greps for this. `raw_xml` re-parses untrusted bytes, so it MUST also go through the worker (ADR-009: the UI process never parses untrusted bytes).
5. **Windows Job Object experiment (first, before IPC polish).** A `#[cfg(windows)]` integration test: spawn the worker on `sample_with_a_bad_chunk_magic.evtx`, stream one chunk, kill the worker mid-parse, assert one partial source, a counted issue and a live host. The same scenario runs on Linux. The Windows half is proven only by CI: list it as **pending CI run**, never as passed.
6. **Load gate.** Measure before (in-process, current `main`) and after (worker) on `security_big_sample.evtx` (62k) and the replicated 1M set, three readings each with load average, same release build. Gates: 62k load under 2 s to the complete dataset; at 1M the worker path slows load by no more than 25 percent against the in-process baseline; peak RSS of UI process plus worker stays inside the 1.5 GiB gate at 5M. If a gate fails, report the number and the cause; do not ship a silent regression. Release builds are announced in the report.
7. **Audit 7 carry-over, core side.**
   - F6: hash and read of a chosen file in one step on one open handle (`verify_source_file` plus the XML read), with a test that fails when the file changes between the two steps.
   - F3: add the sibling group-change ids and computer-account ids to the ADR-032 table. Take the id list and the field names from the Microsoft event definitions and name the source and how you checked it in the report; one test per added id with literal expectations.
   - N1: read audit 7 N1, make the one-line ADR-032 note for 4648 (decide from the audit text; if the note changes behaviour, stop and ask).
   - T3: `Display` for `IssueCode`, in plain words, including the new worker variants. Test with literal strings.
   - F2 (core half): the filter scan takes a cooperative cancel flag and stops promptly when it is set. Test: a cancelled scan returns early on a large synthetic set within a bound you state.
8. **Export, `core::export` (after F6 lands).**
   - Input: store, `FilterResult`, `Filter`, sort direction, display zone, source fingerprints. Output: CSV or JSONL plus a sidecar `<name>.manifest.json`.
   - Rows follow the current sort order. Columns: UTC timestamp (RFC 3339, nanoseconds), time status (ok, unknown, out of range), raw timestamp text when status is not ok, level, event id, channel, provider, computer, user, message, source file, record id. Never clamp or invent a time (ADR-027).
   - CSV safety per ADR-018: cells starting with `=`, `+`, `-`, `@`, TAB or CR get a leading `'`; control characters stripped; UTF-8 with `\n`; RFC 4180 quoting. JSONL keeps the raw value. Hand-write the CSV writer with `std`; `serde_json` (already a dependency) for JSONL and the manifest.
   - Manifest: tool version, parser (worker) version, every source path, size, mtime and SHA-256 from the load fingerprints, the filter as a list of named fields and values, sort direction, display zone, row count, output SHA-256, export time in UTC.
   - Safety: refuse an output path equal to any input path or to the manifest path; write to a temporary file in the same folder and rename atomically; never overwrite an existing file without an explicit parameter; stream rows (no whole-set allocation); progress and cancel; a cancelled or failed export leaves no partial file.
   - Tests: formula-injection cells for each prefix character, embedded quotes, newlines and control characters, an unknown-time row, an out-of-range-time row, a Unicode message, empty result, refuse-equal-path, cancel leaves no file, manifest row count equals data rows, manifest output hash equals the hash of the written file computed independently in the test. Expected values are literals from the spec, not from running the code.
9. Hard rules: no `unwrap`, `expect` or panicking index in parser, store, IPC, host and export code. Every IPC and export input path has a malformed-input test (truncated frame, oversize length, unknown request, version mismatch, worker that exits at once, worker that writes garbage, missing worker binary).

## Part B: app agent

Start after the gate in the table above. Files: `crates/app/**` except `theme.rs`.

1. **Worker in the app.** Every load and every Raw XML request uses `ParserMode::Worker`. A crashed or limit-killed source appears as a partial source with its issue in words (T3 text); the window stays alive and the rest of the data stays usable. The status bar shows the partial state.
2. **Dataset keeps its view.** `Dataset` retains the active `Filter` and sort direction so export and manifest reproduce the visible set exactly.
3. **Export UI.** Ctrl+E opens an export action: choose CSV or JSONL and an output path using GPUI's own save-path prompt (no new dependency; if it is missing, stop and ask). Background write with progress and cancel, errors in words, result line with row count and the output SHA-256. The manifest states the display zone currently shown.
4. **F2 (app half).** A newer filter sets the cancel flag of the older scan and the older result never replaces the newer one. Tracker test.
5. **N3.** Toggling the zone does not rescan when no time-range filter is set. Test on the tracker or form layer.
6. **Window minors from `benchmarks/m2c-window.md`.** Provenance size line shows "(0 MB)" for small files: show exact bytes below 1 MB. The locator label "record N" is confusing next to `<EventRecordID>`: label it so the two cannot be mixed up, and show the XML `EventRecordID` where known. "Verify hash" on a missing file drops the expected path, size and SHA-256 from the pane: keep them. Each fix has a test that fails without it.
7. **Theme toggle.** Wire the light theme from the design agent: Ctrl+Shift+L toggles, default dark, no persistence (assumption of the orchestrator; state it in the report).
8. **A6-04 and A6-07.** Re-run `perf_load_to_dataset` back to back at load average under 2 and record whether the 1M delta is explained (A6-04). Record the 5M peak with the worker path (A6-07); the CI and Windows half is the release agent's `perf.yml`.
9. Draw tests for new views where the harness allows. List every window check as **pending window run** with command and what to look for: worker kill during a load (kill the worker by hand, window stays alive), export at 62k and 1M (open the file, check the manifest), light theme on every view, filter cancel under a slow scan, the three window minors.

## Part C: design agent

1. Finish the light palette `LIGHT` in `theme.rs` (U6): text contrast at least 4.5:1, control lines at least 3:1 against `raised`, hover and selected surfaces, severity never by color alone. Unit tests compute the ratios from the palette values against the WCAG figures, not from values read from the code.
2. Update `docs/design/v0.1-ui.md` section 6 with the light values, and record the toggle (Ctrl+Shift+L, default dark, no persistence). Tokens another file needs go into `theme.rs`; tell the orchestrator.

## Part D: release agent

1. **`.github/workflows/release.yml`.** Trigger: tag `v*` and `workflow_dispatch` (dispatch is a dry run: builds and uploads artifacts, creates no release). Jobs: Linux x86_64 and Windows x86_64 release builds of `nenrin` and `nenrin-parser` with `--locked`; archives (tar.gz and zip) holding both binaries, `README`, license note; `SHA256SUMS`; the debug files separately (`.dwp` on Linux, `.pdb` on Windows, ADR-033); a **draft** GitHub release created with the runner's `gh` CLI, never published. Permissions are read-only except `contents: write` in the one job that creates the draft. No third-party release action; pin actions as `ci.yml` does. No signing in this round (docs/09 item 8).
2. **`.github/workflows/perf.yml`**, `workflow_dispatch` only: runs the 5M `store_scale` test on Linux and Windows and prints the peak RSS (A6-07 on CI and Windows).
3. **`docs/windows-run-checklist.md`** for the owner's Windows run (U7): download the dry-run artifact, launch, open `security_big_sample.evtx`, filter, inspector and Raw XML, kill `nenrin-parser` from Task Manager mid-load, export, light theme, close during load (no stray worker left), what to record and where to report. Plain steps, one expected result each.
4. Lint workflows with `actionlint` if installed; if not, say it was not run. You cannot run them: the orchestrator pushes `integrate/r1` and dispatches them. List that as **pending CI run**.

## Out of scope

Issues panel (T15), histogram, grouping, deep XML search, CLI, `.nrn` case file, signing and installers, SBOM, any change to the GPUI pin, any dependency not in the table, any change to an ADR other than the ones named here (stop and ask), the `TWEAK:` lines (not added, edited or removed by agents).

## Rules for this round

- Behaviour that is not listed stays as it is. Oracle, golden, hostile and window-run-fixed tests pass unchanged; any changed test has a break proof in the report.
- Every new logic path has a test that fails without it; before reporting done, break the code under test, see the test fail, revert. Report tests that still pass after a break.
- Run new or untested tests under a memory cap and a timeout (`ulimit -v`, `timeout`); a worker-limit test must not be able to exhaust the machine. Never wait with `pgrep -f` in a loop; wait on a pid or a done-file.
- Stop and ask the orchestrator before: adding a dependency outside the table, changing a file you do not own, changing an ADR not named here, deleting a test, running anything on Windows or opening a window.
- Do not end your turn while a build, test or benchmark runs.
- After each numbered item, one line: what was completed and the test that covers it.
- Reports go to the paths above and are committed to your branch; reply with three lines plus the path.

## Done when

fmt, clippy `-D warnings` and tests pass on the merged `integrate/r1`; the worker oracle test shows identical output to in-process for every fixture; load gates measured and met or the miss explained; export tests and break proofs in the reports; AGENTS.md layout table lists `crates/parser`, `ipc`, `host`, `export`; docs/09 section 5 updated; CI green on the exact commit; audit 8 judges every `TWEAK:` and finds no blocker; the Windows Job Object test is green on the Windows CI job; the owner's Windows run (U7) follows the checklist before the tag.
