<p align="center"><img src="docs/logo.svg" width="112" height="112" alt="Nenrin logo"></p>

# Nenrin

Nenrin is a forensic timeline viewer written in Rust. It reads Windows Event Logs (`.evtx`), normalises every record into one event model with its provenance, and lets an analyst scroll and filter millions of events quickly. It runs on Linux (developed on Omarchy, Hyprland, native Wayland) and Windows.

The name is Japanese. 年輪 (*nenrin*) means the annual rings of a tree: 年 is "year" and 輪 is "ring". Each ring is one period of growth, layered around the one before it, and together they record the passage of time. A timeline of artefacts is built the same way.

**Status:** v0.1.0, a development build, not for casework. The app opens one or more `.evtx` files and shows them in a fast virtualised table with a filter bar, a time histogram with a brush, an inspector with Fields, Provenance, Raw XML and a Groups tab, inspector pivots, export with a manifest, UTC or local time, and a dark and a light theme. Parsing runs in a separate worker process (`nenrin-parser`). The current state and the plan are in `docs/09-review-and-v0.1-scope.md` section 5; the shortcuts are in `docs/user-guide.md`.

## Run it

Requirements: [rustup](https://rustup.rs/) (Rust 1.100.1 is pinned by `rust-toolchain.toml`); on Linux a Wayland or X11 session with Vulkan; on Windows the MSVC build tools and the Windows SDK.

```bash
git clone https://github.com/WhyN0t101/nenrin.git
cd nenrin
export CARGO_TARGET_DIR="$HOME/.cache/nenrin-target"    # build output stays out of the repository
scripts/fetch-samples.sh                                 # public EVTX samples, hash-verified
cargo run --release -p nenrin-app -- "$PWD/tests/samples/security.evtx"
```

- Pass absolute paths; several files merge into one timeline. Without a file the app starts empty; `Ctrl+O` or the Open button opens the file prompt.
- Keys in the table: `j` and `k` move, `g g` and `G` jump to the ends, `Ctrl+C` copies the selected row as tab-separated text. Click the Time header to flip the order; rows without a valid timestamp always stay last.
- Other keys: `F10` shows or hides the inspector, `Ctrl+E` opens the export panel, `Ctrl+Shift+T` switches between UTC and local time, `Ctrl+Shift+L` switches between the dark and the light theme.
- The first build takes about 5 to 7 minutes and several GB in the build folder. The shipped binary is about 45 MB; its debug information is kept in a separate `nenrin.dwp` file.

## Forensic principles

- **Evidence is read-only.** Files are opened read-only; size, modification time and SHA-256 are recorded before parsing and compared after. A changed file fails the load.
- **Time is exact.** Timestamps are 64-bit nanoseconds UTC; the original value is kept and out-of-range values are flagged, never clamped. The display is UTC by default; `Ctrl+Shift+T` switches to the machine's local zone, and the status bar, the Time column header and every export say which zone was used.
- **Nothing is dropped silently.** Corrupt chunks, truncated files and bad records become counted issues; the rest of the file is still read.
- **No network.** No telemetry, no update check, no account.

## Documents

| Document | Contents |
|---|---|
| `docs/09-review-and-v0.1-scope.md` | v0.1 scope, current status and milestones. Read first |
| `docs/user-guide.md` | One page: shortcuts, filter bar, strip, inspector, pivots, Groups, export |
| `docs/release-notes-draft.md` | Draft release notes for v0.1.0 with the known limits |
| `docs/06-decisions.md` | Decision log (ADR-001 to ADR-033) |
| `docs/design/v0.1-ui.md` | Approved UI design |
| `docs/findings.md`, `docs/audits/` | Every audit finding with its status, and the audit reports |
| `docs/windows-run-checklist.md` | Steps for the owner's hand run on Windows (not yet run) |
| `docs/briefs/`, `docs/reports/` | One brief per round and the agents' reports |
| `benchmarks/` | Measured results and screenshots |
| `docs/02-architecture.md`, `docs/03-tech-stack.md`, `docs/04-testing.md`, `docs/05-ci-windows.md` | Long-term design, crates and setup, testing, CI |
| `docs/00-overview.md`, `docs/01-plan.md`, `docs/07-debate.md`, `docs/08-backlog.md` | Original vision and plan (historical; 09 overrides them) |
| `AGENTS.md` | Working rules for contributors and coding agents |

## Project layout

| Path | Role |
|------|------|
| `crates/core` | `nenrin-core`: time, hashing, event model, EVTX source, store, filters, histogram, group counts, pivots, worker IPC and host, export, raw XML, loader. No GUI dependency |
| `crates/app` | `nenrin-app` (binary `nenrin`): the GPUI window, table, filter bar, histogram strip, inspector, Groups tab, theme, export and background loading |
| `crates/parser` | `nenrin-parser`: the worker process that parses evidence for the app |
| `tests/fixtures/evtx/` | Small committed EVTX files with a manifest |
| `tests/samples.lock` | Pinned upstream commits and SHA-256 of the fetched samples |
| `scripts/fetch-samples.sh` | Fetches and verifies the samples |
| `scripts/` | Also the release packaging and checksum scripts, the perf runners and the out-of-range fixture generator |
| `.github/workflows/` | `ci.yml` (format, clippy, tests on Ubuntu and Windows, `cargo-deny`), `perf.yml` (5M memory, manual), `release.yml` (tag build, checksums, draft release) |

## Development

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Tests check requirements, not implementations: expected values come from the spec, and every test must fail when the code it covers is broken. The full rules are in `AGENTS.md`.

## Test data

Public EVTX samples fetched at pinned commits and verified by SHA-256, plus a synthetic generator for scale. Sources and licences are listed in `NOTICE`.

## License

Proprietary, all rights reserved. See [LICENSE](LICENSE).
