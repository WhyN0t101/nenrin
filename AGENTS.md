# Nenrin agent rules

Nenrin is a forensic timeline viewer in Rust. v0.1 reads EVTX only. Read
`docs/09-review-and-v0.1-scope.md` first: it overrides the other numbered docs where they
disagree. Decisions are in `docs/06-decisions.md` (ADR-001 to ADR-033).

## Stack and layout

| Path | Job |
|------|-----|
| `crates/core` | `nenrin-core`: modules `time`, `hash`, `model`, `evtx_source`, `store` (columns, interners, time order), `filter`, `histogram` (time histogram, filter with histogram), `group` (group counts per column), `pivot` (pivot filters from one row), `ipc` (framed worker protocol), `host` (spawn workers, memory cap, silence timeout, no-new-privileges on Linux, kill-on-close), `export` (CSV and JSONL with manifest), `raw_xml` (re-read one record's XML, verify a source file against its fingerprint), `load` (several files into one store, cancel and progress). **Never depends on GPUI.** |
| `crates/app` | `nenrin-app` (binary `nenrin`): GPUI front end: `main.rs` (CLI, window, key bindings), `shell.rs` (title bar, empty state, status bar, filter and inspector orchestration), `filterbar.rs` (filter rows), `form.rs` (filter form to core `Filter`), `tz.rs` (UTC or local display zone), `tracker.rs` (filter generation, cancel flag of the running scan, busy state), `exporter.rs` (background export through core, result sentences), `inspector.rs` (Fields, Provenance, Raw XML state), `pane.rs` (inspector and empty-result views), `rawxml.rs` (Raw XML and file verification through core), `theme.rs` (both palettes), `table.rs`, `severity.rs`, `assets.rs`, `strip.rs` (strip data: context cache, brush to range, geometry, words), `stripview.rs` (strip view), `groups.rs` (Groups tab data), `pivots.rs` (inspector pivots), `rows.rs` (synthetic rows), `data.rs` (store rows to table text), `loader.rs` (background load through the core loader), `bench.rs` (`--bench`); `assets/` holds fonts, logos, severity shapes |
| `crates/parser` | `nenrin-parser`: the worker of ADR-009, a thin binary over `nenrin-core` (never GPUI): reads one request on stdin, answers on stdout. The app always starts it through core `host`. |
| `benchmarks/` | measured results and screenshots, one file per round |
| `docs/reports/` | one report per agent per round (`<round>-<agent>.md`) |
| `docs/design/` | approved UI design (`v0.1-ui.md`) |
| `docs/user-guide.md` | one page of shortcuts and features, each claim citing its source file |
| `docs/release-notes-draft.md` | draft release notes and known limits |
| `docs/windows-run-checklist.md` | steps for the owner's hand run on Windows |
| `tests/fixtures/evtx/` | small committed EVTX files and `MANIFEST.toml` |
| `tests/samples/` | fetched samples, gitignored; `tests/samples.lock` pins them |
| `scripts/` | `fetch-samples.sh`, `gen-out-of-range-fixture.py`, `release-package.sh`, `release-sums.sh`, `perf-run.sh`, `perf-peak-rss.ps1` |
| `.github/workflows/` | `ci.yml`, `perf.yml`, `release.yml` |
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
- Build output goes to one shared folder for everyone, agents included: run
  `export CARGO_TARGET_DIR="$HOME/.cache/nenrin-target"` in every shell. Never create a `target/` inside the repo or a second build folder; parallel agents wait on Cargo's build lock instead of filling the disk.
- Release builds are for measurements only and are announced in the report (they take about 5 minutes at full CPU).

## Running the app window

Agents never open a window. The owner works on Hyprland on their own screen, and a window on a workspace nobody is looking at gets no frames, so no run can be trusted unattended. Instead:

- Write the code and run every non-window check (fmt, clippy, unit and draw tests, `cargo check`).
- List each window check as **pending window run** in your report with its exact command and what to look for (screenshots, numbers).
- The orchestrator batches the pending runs and executes them only after the owner confirms they are on **workspace 3**, launching on that workspace and taking screenshots of it. Nothing runs without that confirmation.
- A headless output is not used. Do not create, remove or change outputs, workspaces or focus with `hyprctl`.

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
- Reports go to `docs/reports/` (path in your brief) and are committed; reply with three lines plus the path.

## TWEAK annotations

The owner marks improvement proposals in code with `// TWEAK:` comments.

- Every audit lists all of them (`grep -rn "TWEAK:" crates/`) and judges each: adopt now, adopt later or reject, with evidence and a reason. The audit stays read-only.
- The orchestrator removes every judged TWEAK line in the round's merge commit. An adopt-now TWEAK gets its change from a code agent; adopt-later ones become scheduled work.
- `docs/findings.md` and the audit report keep the record: original text, file and line, verdict, reasoning, and the commit that removed or applied it.
- Agents other than the auditor do not add, edit or remove TWEAK lines.

## Definition of done

- fmt, clippy (`-D warnings`) and tests pass.
- New logic has tests; hostile-input paths have a malformed-input test.
- Docs and the layout table above are updated.
- The report lists commits with reasons, tests added, what was skipped and what could not be verified.
