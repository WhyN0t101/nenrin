# M2b brief: real data in the window (slice U2), the header defect, and core test gaps

Status: approved for work. `main` holds M0, M1 and M2a (audit 4: merge as is). The UI plan `docs/design/v0.1-ui.md` is approved (D1 to D12). Rules in `AGENTS.md` apply, **including the new "Testing rules"** and "Running the app window". Scope contract: `docs/09-review-and-v0.1-scope.md`. Open items: `docs/findings.md` (audit 4).

## Goal

Two independent pieces run in parallel. (A) The core agent closes the audit-4 test gaps and brings the existing tests in line with the testing rules. (B) The app agent fixes the blank Message header, then builds slice U2: open real `.evtx` files, load them in the background through the core loader, and show the real events in the table. Nothing else is in scope: no filter bar (that is M2c, slice U3), no inspector, no Raw XML, no Local time zone.

## Decisions (made by the owner)

1. Design D1 to D12 approved as recommended (2026-12-01).
2. Testing rules added to `AGENTS.md` (2026-12-01).
3. **File dialog:** use the toolkit's native prompt (`cx.prompt_for_paths`) first; add `rfd` only if that is missing or does not work, and ask the orchestrator before adding it.
4. **UTC only in M2b.** The Local toggle needs a time zone database and moves to M2c with a decision on `jiff`.
5. Defaults the owner can overturn: no new dependency in this round.

## Ground rules

- Testing rules in `AGENTS.md` apply to every test you write or touch. In your report include a table of new and changed tests with, for each: the requirement it checks (with its source), and the break you made and what failed. Name every test that survived its break.
- Commit only to your own branch, never push, subject at most 72 characters, types only from `AGENTS.md`, no co-author trailers, a dependency commit says why in its body. No `sudo`, no `pacman`.
- Never claim a result you did not see. List what you could not verify.
- Save your report in the repository (`docs/reports/m2b-core.md` or `docs/reports/m2b-app.md`), commit it, and reply with 3 lines plus its path.

## Part A: core test gaps and rule conformance (agent `core-m2a`)

Files owned: `crates/core/**`, `tests/fixtures/**`, `tests/samples.lock`, `scripts/**`, `NOTICE`. `export CARGO_TARGET_DIR="$HOME/.cache/nenrin-target-core"`; do not build `nenrin-app`; no window runs. First run `git merge integrate/m2b`.

In order, one logical change per commit:

1. **Audit 4 findings 2 to 5** (read `docs/audits/audit-4-m2a.md`):
   - Message-side Unicode test: a message ending a word in `Σ` (`ΟΔΟΣ`) found by the query `οδοσ`; it must fail if the message side goes back to `str::to_lowercase`.
   - Cancel: a test that cancels from the progress callback while loading file 1, with file 2 a path that would fail; expect `Cancelled`, not file 2's error. It must fail if either cancel check is removed alone.
   - Progress `issues`: on `sample_with_a_bad_chunk_magic.evtx` the last progress value equals the number of issues in the reports.
   - Loader edges: empty path list (empty store, no progress call), 65,536 sources (`TooManySources` before any I/O), the same path twice (decide and document: today it loads twice with two `source_ix`; keep that unless you find a reason).
2. **Finding 6 (doc):** reword the `Instant` doc so it agrees with `TsStatus::has_instant` for `AssumedTz` and `AmbiguousTz`.
3. **Conformance pass over the existing core tests.** Delete trivial tests (for example `version_is_set`). For each `insta` snapshot and each hard-coded count in the hostile tests, state in the report where the expected value comes from (spec, file header arithmetic, an independent calculation) or mark it "derived from code output, unverified". Do not rewrite passing meaningful tests. For the snapshot with the known wrong user attribution (event 4728 and 4732), either correct the expectation to the spec (the account is the member or subject, not the group) and fix the code, or mark the snapshot explicitly provisional in a comment and the ledger; recommend which in the report.
4. **Break check on a sample of 10 existing tests** of your choice across `time`, `hash`, `store`, `filter`: break the code, confirm failure, revert; report survivors.

Allowed new dependencies: none.

## Part B: header defect and slice U2 (agent `gpui-spike`)

Files owned: `crates/app/**` (including `assets/`) and `benchmarks/**`. `export CARGO_TARGET_DIR="$HOME/.cache/nenrin-target-app"`. First run `git merge integrate/m2b`. Window runs follow `AGENTS.md` (headless output, workspace 3, screenshots with `grim`).

In order:

1. **Message header defect.** Reproduce it, then fix the cause (audit 4 section 6 has a best explanation: the header's visible column range in `gpui-component` `table/state.rs:2285-2330`). Add a debug print of the values it names, find the real cause, fix it without editing the toolkit, and record the cause in the report. Test: a check that fails while a header is missing, as far as a non-window test can; the screenshot pair is the evidence.
2. **U2 real data**, from section 10 of the plan:
   - `nenrin FILE...` opens the files at start; `Ctrl+O` and the Open button open the toolkit prompt (several files allowed).
   - Load in the background with `nenrin_core::load::load_evtx` (cancel flag, progress callback); show progress in the status bar with Cancel; on error show a clear message and keep the previous state.
   - The table pages through core `FilterResult` (`rows(dir, range)`), never the synthetic `source_index`. Time sort asc and desc with unknown and out-of-range timestamps last in both directions. Selection follows the selected event across a sort flip (audit 4 finding 9). Truncation uses display width, not char count (finding 10).
   - Status bar: `{shown} of {total} · memory {RSS} · UTC`; an issues button showing the count and listing the issue codes and locators in a simple panel (no inspector yet).
   - `Verify hash` is not needed yet.
3. **Evidence safety.** The app never writes any file named by the user (except `--out`). Add a test that opening a file leaves its SHA-256, size and mtime unchanged (use the core guard result).
4. **Window checks** on the headless output with `nenrin tests/samples/security.evtx` and a two-file run: screenshots (empty, loading if capturable, loaded table, issues panel), first paint and frame numbers for the real data, three runs, with the load average. Save PNGs under `benchmarks/` and a short `benchmarks/m2b-real-data.md`.

Allowed new dependencies: none. If the toolkit prompt cannot return paths, stop and report before touching `Cargo.toml`.

## Targets

- Open `security.evtx` (26 chunks) and see its events in the table in under 2 s; the status bar shows the real counts; scrolling stays on the display's refresh interval (headless numbers are slow, say so).
- Core: all tests pass; every new test fails when its code is broken.

## Rollback

Each part is its own branch. A failed U2 does not affect Part A.

## Order of work

A and B run in parallel in worktrees. Then merge both into `integrate/m2b`, run gates, comprehensive audit (core test conformance and UI), fast-forward `main` after green CI. M2c (U3 filter bar, Local time zone, inspector) follows.

## Done when

Part A: items 1 to 4 done or deferred with a reason; breaks proven; survivors reported. Part B: the header shows, real files open and show, evidence unchanged test passes, screenshots recorded.
