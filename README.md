<p align="center"><img src="docs/logo.svg" width="112" height="112" alt="Nenrin logo"></p>

# Nenrin

Nenrin is a forensic timeline viewer written in Rust. It reads forensic artefacts, normalises them into one event model, and lets an analyst scroll and filter millions of events quickly. Version 0.1 reads Windows Event Logs (`.evtx`) only.

The name is Japanese. 年輪 (*nenrin*) means the annual rings of a tree: 年 is "year" and 輪 is "ring". Each ring is one period of growth, layered around the one before it, and together they record the passage of time. A timeline of artefacts is built the same way, layer on layer, from the centre outwards.

**Status:** early development, not usable yet. A GPUI table spike (5 million rows on native Wayland) and the EVTX parsing core exist and are tested. The window that opens a real `.evtx` file is the next milestone. Do not use it on live evidence.

**Targets:** Omarchy (Arch, Hyprland, native Wayland) and Windows 10/11 x64. CI builds and tests both on every push.

| Document | Contents |
|---|---|
| `docs/00-overview.md` | Vision, decisions at a glance, performance budgets, non-goals |
| `docs/09-review-and-v0.1-scope.md` | The v0.1 scope contract, milestones, test data, development order. Read this first |
| `docs/02-architecture.md` | Event model, store, query, ingest, UI and threading design (the long-term target) |
| `docs/06-decisions.md` | Decision log (ADR-001 to ADR-031) |
| `docs/03-tech-stack.md` | Crates, versions, toolchain, platform setup, disk footprint |
| `docs/04-testing.md` | Test layers, fixtures, fuzzing, performance testing |
| `docs/05-ci-windows.md` | GitHub Actions design and Windows specifics |
| `docs/01-plan.md`, `docs/08-backlog.md`, `docs/07-debate.md` | Long-term plan, backlog, and the record of the design debate |
| `docs/findings.md`, `docs/audits/` | Ledger of every audit finding and its status, and the full audit reports |
| `docs/briefs/` | One brief per development phase |
| `benchmarks/` | Measured results, one file per gate |
| `AGENTS.md` | Working rules for contributors and coding agents |

## Contents

- [What it does](#what-it-does)
- [Forensic principles](#forensic-principles)
- [Quick start](#quick-start)
- [Project layout](#project-layout)
- [Development](#development)
- [Roadmap](#roadmap)
- [Test data](#test-data)
- [License](#license)

## What it does

Version 0.1 is deliberately small:

- Opens `.evtx` files and normalises each record into one event with its provenance: source hash, chunk, record id, parser version.
- Shows the events in a virtualised table that stays smooth at millions of rows.
- Filters by time range, event ID, channel, provider, computer, level and text.
- Shows an inspector with the normalised fields, the provenance and the raw XML of the selected record.

Deferred, and already designed in `docs/`: browser history, Plaso CSV, a query language, an on-disk case file, a density histogram, a sandboxed parser process, a CLI and packaging.

## Forensic principles

- **Evidence is read-only.** Input files are opened read-only. Size, modification time and SHA-256 are recorded before parsing and compared after.
- **Time is exact.** Timestamps are stored as 64-bit nanoseconds since the Unix epoch in UTC. The original value is kept, and the source offset is recorded. Out-of-range values are flagged, never clamped. Local time is a display choice that the interface always states.
- **Nothing is dropped silently.** A corrupt chunk or record becomes a counted issue in the report, and the rest of the file is still read.
- **No network.** No telemetry, no update check, no account.

## Quick start

Requirements: [rustup](https://rustup.rs/) (the toolchain is pinned to Rust 1.100.1 by `rust-toolchain.toml`), and on Linux a Wayland or X11 session with Vulkan. On Windows, the MSVC build tools and the Windows SDK.

```bash
git clone https://github.com/WhyN0t101/nenrin.git
cd nenrin
export CARGO_TARGET_DIR="$HOME/.cache/nenrin-target"   # keep build output out of the repository
scripts/fetch-samples.sh                               # public EVTX samples, hash-verified
cargo test -p nenrin-core
cargo run --release -p nenrin-app -- --bench           # 5M-row table spike, prints frame times
```

The first build of the GPUI app takes several minutes and several gigabytes. Platform packages and the disk footprint are in `docs/03-tech-stack.md`.

## Project layout

| Path | Role |
|------|------|
| `crates/core` | `nenrin-core`: time, hashing, event model, EVTX source. Never depends on GPUI |
| `crates/app` | `nenrin-app` (binary `nenrin`): the GPUI front end |
| `tests/fixtures/evtx/` | Small committed EVTX files with a manifest |
| `tests/samples.lock` | Pinned upstream commits and SHA-256 for the fetched samples |
| `scripts/` | `fetch-samples.sh` |
| `benchmarks/` | Measured results |
| `docs/` | Design, decisions, plans, briefs, logo |
| `.github/workflows/` | CI: format, clippy, tests on Ubuntu and Windows, `cargo-deny` |

## Development

Gates that CI also runs:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Every logic change and every fix has a test that fails without it. Parser code never panics on hostile input. The rules are in `AGENTS.md`.

## Roadmap

| Milestone | Outcome |
|-----------|---------|
| M0 | Workspace and CI, GPUI table spike, EVTX core (in review) |
| M1 | In-memory store, sorting and filters, checked against a naive scan |
| M2 | The app: open a file, scroll, filter, inspect. This is v0.1 |

The detailed order and the gates are in `docs/09-review-and-v0.1-scope.md`.

## Test data

There is no real case data. Tests use public EVTX samples, fetched at pinned commits and verified by SHA-256, and a synthetic generator for scale. Sources and licences are listed in `NOTICE`.

## License

Proprietary, all rights reserved. See [LICENSE](LICENSE).
