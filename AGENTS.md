# Nenrin agent rules

Nenrin is a forensic timeline viewer in Rust. v0.1 reads EVTX only. Read
`docs/09-review-and-v0.1-scope.md` first: it overrides the other numbered docs where they
disagree. Decisions are in `docs/06-decisions.md` (ADR-001 to ADR-031).

## Stack and layout

| Path | Job |
|------|-----|
| `crates/core` | `nenrin-core`: modules `time`, `hash`, `model`, `evtx_source`, `store` (columns, interners, time order), `filter`, `load` (several files into one store, cancel and progress). **Never depends on GPUI.** |
| `crates/app` | `nenrin-app` (binary `nenrin`): GPUI front end: `shell.rs` (title bar, empty state, status bar), `theme.rs` (both palettes), `table.rs`, `severity.rs`, `assets.rs`, `rows.rs` (synthetic rows), `bench.rs` (`--bench`); `assets/` holds fonts, logos, severity shapes |
| `benchmarks/` | measured results, one file per gate (`m0-table.md`) |
| `tests/fixtures/evtx/` | small committed EVTX files and `MANIFEST.toml` |
| `tests/samples/` | fetched samples, gitignored; `tests/samples.lock` pins them |
| `scripts/` | `fetch-samples.sh` |
| `docs/` | architecture, plan, decisions; start at `docs/00-overview.md` |
| `docs/findings.md`, `docs/audits/` | audit findings ledger and reports; append new findings in the round's merge commit |
| `docs/briefs/` | one brief per phase |
| `docs/logo.svg` | project logo, used by the README |

Update this table in the same commit as any module change.

## Commands

- Build the workspace: `cargo build --workspace`
- Test: `cargo test --workspace` (one crate: `cargo test -p nenrin-core`; one test: `cargo test -p nenrin-core <name>`)
- Format: `cargo fmt --all` (check: `cargo fmt --all -- --check`)
- Lint: `cargo clippy --workspace --all-targets -- -D warnings`
- Fetch samples: `scripts/fetch-samples.sh`
- The toolchain is pinned to 1.100.1 by `rust-toolchain.toml`.
- Build output goes to `$CARGO_TARGET_DIR` (`~/.cache/nenrin-target`); run
  `export CARGO_TARGET_DIR="$HOME/.cache/nenrin-target"` in any new shell. Never create a `target/` inside the repo.

## Running the app window

The owner works on Hyprland (0.56, Lua config) on workspace 2 of the real screen `eDP-1`. A window only receives frames while its workspace is the active one on its monitor, so test windows run on a **headless output**, `HEADLESS-2`, with **workspace 3** active on it. Windows there never appear on the owner's screen and take no focus.

- Check it exists and workspace 3 is active: `hyprctl monitors | grep -iA12 HEADLESS`. If it is missing, do not run any window; list the check as "pending window run" in your report.
- Launch (the old `[workspace 3 silent]` rule syntax is rejected on this version), and write output to a file because the launcher detaches:

```bash
hyprctl eval 'hl.dispatch(hl.dsp.exec_cmd("sh -c \"timeout 60 '$CARGO_TARGET_DIR'/release/nenrin --bench > /tmp/nenrin-run.txt 2>&1\"", { workspace = "3 silent" }))'
```

- Screenshot: `grim -o HEADLESS-2 file.png`, then look at it with the Read tool.
- Always wrap a run in `timeout`. Afterwards `hyprctl clients | grep -i nenrin` must be empty: never leave a window open.
- Never run `hyprctl` commands that move focus, create or remove outputs, or change workspaces; they disturb the owner's session. Only the orchestrator manages the headless output.

## Hard rules

1. Evidence is read-only. Never open an input file for writing. Record SHA-256, size and mtime before parsing and compare after (ADR-028).
2. Timestamps are `i64` nanoseconds UTC. No `f64` for time. EVTX instants are UTC with source offset 0 (ADR-027). Out-of-range values are flagged, never clamped.
3. No panic on hostile input. Parser code uses typed errors; per-record and per-chunk failures become counted issues.
4. `nenrin-core` has no GPUI dependency (ADR-002).
5. No network access, telemetry or auto-update.
6. GPUI is pinned exactly (`gpui-kit = "=0.12.0"`). Do not change that pin or add a GPUI-family crate without asking the orchestrator.
7. No new dependency without a one-line justification in the commit body and the orchestrator's approval. Prefer the standard library.
8. No secrets in code or commits. No sample files over 100 KB in git.

## Code standards

- Do what was asked; no unrequested refactors or features. Match the surrounding code.
- Small focused functions, early returns, descriptive names. Comments say why, not what.
- `thiserror` in libraries, `anyhow` only in `nenrin-app`.
- No `unwrap`, `expect` or indexing that can panic in parser and store code.
- Every new logic path and every fix gets a test that fails without it. Tests are deterministic.

## Testing rules

- Tests verify the requirement, not the implementation. Derive expected values from the spec, the ADRs, the brief or the issue, as literals in the test; never from running the code. A snapshot (`insta`) or golden file is code output: before it is accepted, check its contents against the spec or an independent source and say how. Inputs such as sizes and limits may be imported from the code; expected results may not.
- No trivial tests: do not assert defaults, constants, getters or framework behaviour.
- Before reporting a test as done, break the code under test (flip a condition, remove a branch), confirm the test fails, then revert the break. Report every test that still passes after a break; do not hide it.
- Show the new and changed tests next to the code change: the report lists them, and the diff keeps them in the same commit as the code they cover.
- Docs move with code. Docs are in English; identifiers are in English.

## Git

- Branches: `type/short-description`. Commits: `TYPE: summary`, uppercase type (`ADD`, `FIX`, `UPDATE`, `REMOVE`, `REFACTOR`, `DOCS`, `TEST`, `CHORE`), imperative, at most 72 characters, one logical change each. No co-author or attribution trailers.
- Agents never push. The orchestrator fast-forwards `main` only when CI is green on that exact commit and the audit has no open blocker (owner-approved on 2026-11-30). Work lands on `integrate/<phase>` first.
- Never force-push, rewrite history or skip hooks.

## Rules for agents

- Read this file, the brief and the named docs before starting.
- Stay inside your file list. For a file you do not own, send the orchestrator a one-line request.
- Do not commit or push unless the brief says to. When the brief allows commits, commit only to your own branch and stage only your own files (`git status` first).
- Ask before anything destructive or outward-facing.
- Run targeted checks locally; CI is the full gate. Do not leave servers or windows running.
- Never claim a result you did not see. Say plainly what you skipped and what you could not verify.
- Reports go to the notes path in your brief; reply with three lines plus the path.

## Definition of done

- fmt, clippy (`-D warnings`) and tests pass.
- New logic has tests; hostile-input paths have a malformed-input test.
- Docs and the layout table above are updated.
- The report lists commits with reasons, tests added, what was skipped and what could not be verified.
