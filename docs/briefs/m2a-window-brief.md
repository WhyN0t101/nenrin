# M2a brief: window shell and table polish, plus core follow-ups

Status: approved for work. `main` holds M0 and M1. The UI plan `docs/design/v0.1-ui.md` is **approved with every recommended choice (D1 to D12)**; follow it, and report any deviation instead of changing it silently. Rules in `AGENTS.md` apply, including "Running the app window". Scope contract: `docs/09-review-and-v0.1-scope.md`.

## Goal

Two independent pieces run in parallel. (A) The core agent closes the M1 audit follow-ups and adds an app-facing loader. (B) The app agent builds UI slices U0 (shell and theme) and U1 (table polish) from section 10 of the plan, still on synthetic rows. Nothing else is in scope: no file dialog, no real data in the window, no filters UI, no inspector.

## Decisions (made by the owner)

1. **Unknown and out-of-range timestamps sort last in both directions** (2026-12-01).
2. **Design D1 to D12 approved as recommended** (2026-12-01).
3. **Fonts (D3):** JetBrains Mono for data and Inter for the interface, bundled. The app agent may download them from the official upstream GitHub releases (JetBrains/JetBrainsMono and rsms/inter, release archives), read the licence file inside each archive before the first bundling commit, and bundle only the weights used (Regular, Medium, Bold). If a licence is not OFL-1.1 or another permissive licence, stop and report. Record the release tag, the archive SHA-256 and the licence in `crates/app/assets/fonts/MANIFEST.toml`; keep the licence texts beside the fonts.
4. **Windows open on Hyprland workspace 3** (see `AGENTS.md`).
5. **Defaults the owner can overturn:** no new dependency beyond the lists below; `rayon` waits for a measured need.

## Window runs

A window only gets frames while its workspace is visible. The owner may be on another workspace. Before any window run, check `hyprctl monitors | grep -i HEADLESS`. If a headless output exists, workspace 3 is bound to it: launch as in `AGENTS.md`, and take screenshots with `grim -o <HEADLESS-name> file.png` (read the PNG to look at it). If there is none, do not run any window: write the code, run every non-window check (fmt, clippy, unit tests, `cargo check`), and list each window check under "pending window run" in your report with the exact command, so the orchestrator can run it later. Always wrap a run in `timeout`, and never leave a window open.

## Ground rules

- Test first for logic. Each fix has a test that fails when it is reverted; prove it once locally and say so in the report.
- No `sudo`, no `pacman`. No new dependency beyond the lists below without asking.
- Commits go to your own branch only. Never push. No co-author trailers. Commit subjects at most 72 characters, types from `AGENTS.md` only (no `MERGE`). A commit that adds a dependency says why in the body.
- Never claim a result you did not see. List what you could not verify.

## Part A: core follow-ups and loader (agent `core-evtx`)

Files owned: `crates/core/**`, `tests/fixtures/**`, `tests/samples.lock`, `scripts/**`, `NOTICE`. `export CARGO_TARGET_DIR="$HOME/.cache/nenrin-target-core"`; do not build `nenrin-app`; no window runs.

In order, one logical change per commit:

1. **Descending order (F1).** Both directions list known timestamps first, in the chosen direction, then unknown and out-of-range rows in row order. Update `FilterResult` paging (`rows`, `ids`), the oracle's expectation, and the tests that assert the old behaviour.
2. **F2 tests.** The `partial_tail` subtraction in `chunks_empty` (cut `security.evtx` at `HEADER + 30*CHUNK + 29_824`: `chunks_ok=26`, `chunks_skipped=1`, `chunks_empty=4`) and the `declared > whole + partial` condition of `TruncatedFile`.
3. **F3 text search.** Lowercase per `char` (`char::to_lowercase`, no context rule) for both message and query, so Greek final sigma matches; document that this is simple Unicode lowercase, not full case folding. Add the failing case as a test (`ΑΣ` against `ΑΣΤΡΟ`).
4. **F4, F5, F9 store limits.** Make the row and arena limits parameters of the builder (default: today's values) so `TooManyRows` and `ArenaFull` are tested with tiny limits; rename the interner overflow error; use `checked_add` in the row accessors; make `with_capacity` return a `StoreError` (use `try_reserve_exact`) instead of aborting.
5. **F6 time rule.** The "sorts last and is excluded from ranges" rule keys on `status` being `Unknown` or `OutOfRange`, not on `status != Ok`; test with a row whose status is `AssumedTz`.
6. **App-facing loader.** A `load` module: open one or more `.evtx` paths, ingest each with its own `EvidenceGuard` and `source_ix`, build one `Store`, and return it with the per-source `SourceReport`s and a flat issue list. Inputs: a cancel flag (`&AtomicBool`) checked between batches and a progress callback (`&(dyn Fn(Progress) + Sync)` with bytes read, bytes total, events, issues). A cancelled load returns a typed `Cancelled` result, not a partial store. Make `Store`, `Filter` and the report types `Send + Sync` and assert it in a compile-time test. Test on the committed fixtures (two files, one cancelled, one with a changed file).

Allowed new dependencies: none. Ask first.

## Part B: window shell and table (agent `gpui-spike`)

Files owned: `crates/app/**` (including `crates/app/assets/**`) and `benchmarks/**`. Do not edit `crates/core/**`; send the orchestrator a one-line request. `export CARGO_TARGET_DIR="$HOME/.cache/nenrin-target-app"`.

Follow slices U0 and U1 of section 10 of `docs/design/v0.1-ui.md`, exactly:

1. **U0 shell and theme.** Both palettes as theme data (dark default, light second) from the plan's section 6; bundled fonts (decision 3); `TitleBar` plus `WindowBorder`; the empty state with the logo (`docs/logo.svg`, copy it into `crates/app/assets/`); the status bar frame; app id `nenrin`; a theme switch. The window opens on workspace 3 showing the empty state.
2. **U1 table polish.** Row height 24 px, 13 px text, explicit 18 px line height, zero vertical padding; the real columns and widths of section 3.2; the severity marker (shape plus text); selection with the amber bar; the keyboard map (scoped so it does not fire inside text inputs); tooltips; Time sort. Still on the synthetic rows. `--bench` must still pass and exit by itself; add a 60 s watchdog that calls `cx.quit()` if no frame arrives (finding from audit 1), and write its output to stderr or a file so it survives `windows_subsystem = "windows"`.
3. **Check the descender fix.** Take a screenshot of the table before and after and compare, or say it is pending a window run. Record it in `benchmarks/m2a-table.md` with the font size and row height used.
4. **Record** frame-time numbers (p50, p95, p99), peak RSS and first paint for the polished table in the same file, three runs, with the machine load.

Allowed new dependencies: none beyond `gpui-kit` (pinned). Font files and SVG are assets, not dependencies. Ask before adding any crate.

## Targets

- Table: first paint under 2 s; frame interval within 1.5x the refresh interval with no dropped frames; peak RSS under 1.5 GB (to be measured again).
- Core: all tests pass; oracle still zero differences; no panic on any sample or cut.

## Rollback

Each part lives on its own branch. A failed U1 does not affect Part A.

## Order of work

A and B run in parallel in separate worktrees. Then merge both into `integrate/m2a`, run the gates, a targeted audit of changed logic (core) and a fidelity check of the UI against the plan, then fast-forward `main` after green CI. M2b (U2 real data, U3 filter bar) follows.

## Done when

Part A: every item done or deferred with a reason, reverts proven. Part B: U0 and U1 done, window checks either run or listed as pending with exact commands, deviations from the plan listed.
