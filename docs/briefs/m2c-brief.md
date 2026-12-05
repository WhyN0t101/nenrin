# M2c brief: filter bar, user attribution, inspector

Status: scope approved by the owner on 2026-12-05 (decision round). `main` is at `70969ae` (P1 done, audit 6 without blocker). Work lands on `integrate/m2c`. Rules in `AGENTS.md` apply, including Testing rules, the shared build folder and "Running the app window". Read first: `docs/09-review-and-v0.1-scope.md` (section 5), `docs/design/v0.1-ui.md` (sections 3.6, 4, 5, 6), ADR-027, ADR-028 and ADR-032 in `docs/06-decisions.md`, and `docs/findings.md` ("Audit 6", "TWEAK record").

## Goal

Make the table usable for analysis: filter it, see who acted, open one event in an inspector with its Raw XML, and show times in UTC or local time. Opening a non-EVTX file must not destroy the current view.

## In scope

Base: filter bar (U3), user attribution (ADR-032), inspector with Fields, Provenance and Raw XML (U4, U5), non-EVTX open keeps the previous state, Local time zone toggle.
Extras chosen by the owner: `FilterResult::get` (T5, T16), `Drop for LoadHandle` (T13), panic payload and guard hook (T1), the 65,535-source test (audit 5 item 11a), `--bench` first-frame timing (P1-W1) with the A6-04 re-run, dark control line contrast (F11, audit 4 item 16).

## Out of scope

Issues panel work (T3, T15), A6-07 re-check (waits for the Windows run), light theme (U6), Windows run (U7), release workflow, export, any new dependency, any change to the GPUI pin. The one thing to ask before doing is a dependency: stop and send the orchestrator a one-line request.

## Part A: core agent

Files: `crates/core/**`, `crates/core/tests/**`, `docs/reports/m2c-core.md`, `benchmarks/m2c-core.md`. Do not touch `crates/app/**`.

1. **ADR-032 user field.** A per-event-id table in `evtx_source.rs`: Subject for most ids, Target for 4624, 4625, 4634, 4647, 4648; group changes 4728, 4732, 4756 put the actor in `user` and the added member in the message. Ids outside the table keep the old heuristic. One test per listed id, with the field names taken from the Windows event definition and written as literals; update the provisional `new_user_security` snapshot only after checking its contents against those definitions, and say how in the report.
2. **`FilterResult::get(dir, pos) -> Option<RowId>`** with no per-row allocation (T5, T16). Keep the old accessors only while the app still uses them; the app agent removes its use of `rows`. Test: equals the old accessor for both directions and for out-of-range positions.
3. **Raw XML source.** A function that, given a source path and a `Locator`, returns the record XML (re-parse the chunk, read-only open, typed errors). A missing file, a changed size or mtime, a bad chunk and an unknown record id each return a distinct error variant, never a panic. Malformed-input tests with small fixtures from `tests/fixtures/evtx/`. A second function verifies a chosen file against the recorded size and SHA-256 before it is read for XML (design 5.4).
4. **T1:** include the downcast panic payload in the issue message; add a test hook that forces a panic inside one record so the guard has a test that fails without it.
5. **65,535-source test** at the loader boundary (audit 5 item 11a), using cheap synthetic input; expect the documented limit and a typed error beyond it.
6. Stay inside the hard rules: no `unwrap`, no panicking index in parser or store code.

## Part B: app agent

Files: `crates/app/**` except `theme.rs`, `benchmarks/m2c-app.md`, `docs/reports/m2c-app.md`. Start after Part A items 2 and 3 are on `integrate/m2c`; until then build against a local stub and do not edit core files.

1. **Filter bar** per design section 4: message text (debounced 150 ms), time range in the displayed zone, level, event id list, channel, provider, computer, user, Clear all, the empty-result state with per-filter buttons. Filters run off the UI thread and a newer filter cancels an older one. Use the existing `Filter` of the core; if it lacks a field the design needs, send the orchestrator a one-line request.
2. **Inspector** per design section 5: Fields, Provenance, Raw XML with the "source file moved" state. Unknown or out-of-range time shows `ts_raw` and the status in words (audit 5 item 6). Raw XML loads on demand off the UI thread.
3. **Local time zone** toggle: display only; stored values stay UTC `i64` ns (ADR-027). Use the standard library plus what the workspace already has; if a tz database is needed, stop and ask.
4. **Non-EVTX open keeps the previous state** (audit 5 item 3): the previous dataset, filter and selection stay; the issue is shown in words.
5. **`Drop for LoadHandle`** cancels the loader (T13). Replace `FilterResult::rows` uses with `get` (T16).
6. **`--bench` first frame** (P1-W1): wait for the first table frame, report load-to-table time and frame count. Re-run `perf_load_to_dataset` back to back at load under 2 and record whether the 1M delta is explained (A6-04). Release builds are announced in the report.
7. Draw tests for the new views where the existing draw-test harness allows; no window opened by the agent. List every window check as **pending window run** with its command and what to look for. Needed runs: filter at 1M, inspector open and Raw XML, window close during load (T13), `--bench` first frame at 62k and 1M.

## Part C: design agent

Files: `crates/app/src/theme.rs`, `docs/design/v0.1-ui.md`, `docs/reports/m2c-design.md`. Do not touch other app files; for a token another file needs, add it to `theme.rs` and tell the orchestrator.

1. Raise the dark control line to at least 3:1 against `raised`, hover and selected surfaces (F11, audit 4 item 16). Add a unit test that computes the contrast ratio from the palette values and fails below 3:1; the expected threshold is the WCAG 3:1 figure, not a value read from the code.
2. Add the tokens the filter bar and inspector need (filled-field underline, error border, dimmed table). Update design section 6 with the chosen values.

## Rules for this round

- Behaviour that is not listed stays as it is; oracle, golden and hostile tests pass unchanged, and any changed test has a break proof in the report.
- No `TWEAK:` lines are added, edited or removed.
- Commits only to your own branch (`feat/m2c-core`, `feat/m2c-app`, `feat/m2c-design`), your files only, `git status` first. Never push.
- Stop and ask the orchestrator before: adding a dependency, changing a file you do not own, changing an ADR, or deleting a test.
- Do not end your turn while a build or benchmark runs.
- After each numbered item, one line: what was completed and the test that covers it.

## Done when

fmt, clippy `-D warnings` and tests pass; every new logic path has a test with a break proof; hostile-input paths (Raw XML source, bad file, bad chunk) have malformed-input tests; reports list commits with reasons, tests added, what was skipped and every pending window run; the layout table in `AGENTS.md` and `docs/09` section 5 are updated; a comprehensive audit judges every `TWEAK:` and finds no blocker; CI is green on the exact commit. No Windows `.exe` is built or tested for M2c (owner, 2026-12-05: Windows waits for v0.1).
