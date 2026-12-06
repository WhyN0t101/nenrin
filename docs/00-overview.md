# 00 — Overview

> **Nenrin** (年輪, "tree rings") is a desktop forensic timeline viewer written in Rust and GPUI.
> It ingests forensic artefacts and makes millions of events feel like a single, instantly
> filterable timeline. **v0.1 reads EVTX only**; browser history and Plaso CSV are deferred.

**Status:** historical vision document. The current state is in `09-review-and-v0.1-scope.md` section 5.
**Scope:** read [`09-review-and-v0.1-scope.md`](09-review-and-v0.1-scope.md) first. It
overrides documents 01–08 where they disagree (EVTX-only v0.1, three crates, SHA-256,
EVTX time semantics, platforms). Sections below describing Chromium, Plaso, `.nrn`,
the query DSL, roaring indexes and packaging are the **long-term target**, not v0.1.
The parser worker is no longer a target: it ships in v0.1 (`nenrin-parser`).
**Targets:** Omarchy (Arch, Hyprland, native Wayland) and Windows 10/11 x64, both first-class.
Development happens on Omarchy.
**CI:** GitHub Actions on `windows-latest` and `ubuntu-latest` from the first commit.

---

## 1. What we are building

A DFIR analyst drops a case folder onto the app. Nenrin:

1. Detects and parses Windows Event Logs (`.evtx`), Chromium browser history
   (Chrome/Edge `History` SQLite), and Plaso/log2timeline CSV exports.
2. Normalises every record into one canonical, provenance-bearing event schema.
3. Builds a columnar, memory-mapped case file so reopening a 5M-event case takes
   milliseconds, not minutes.
4. Renders the result in a virtualised, fixed-row-height table with a
   time-aligned density histogram, faceted filters, a query language, and a
   provenance inspector.
5. Exports exactly what is on screen — with the filters, source hashes, parser
   version, and timezone used — so a finding can be defended.

The design centre is **query-first, not scroll-first**. Infinite scrolling is a
demo; analysts interrogate a timeline: "02:14–02:19 on WEB-01", "failed logons
followed by a type-10 logon", "what touched this file". The histogram and query
bar are therefore primary navigation; the table is the evidence view.

### Why GPUI

GPUI gives retained-mode, GPU-composited rendering with a real element tree and
`uniform_list` virtualisation. For a dense table that must repaint at 60–120 fps
while filters change underneath it, that is the right primitive. The risk that
GPUI has no table widget is largely removed by **`gpui-kit` 0.12**, which ships
`DataTable`/`TableDelegate`: virtual scrolling, fixed and resizable columns,
sorting, row/cell selection, AccessKit roles, and headless UI integration tests.
Nenrin uses that as the substrate and owns only the forensic-specific delegate,
not a grid from scratch.

This is still a bet on a young framework. Section 6 of `07-debate.md` records the
red-team case against GPUI and the conditions under which we would change course.

---

## 2. Document map

Read in this order:

| # | Document | What it answers |
|---|----------|-----------------|
| 00 | `00-overview.md` (this file) | Vision, decisions at a glance, budgets |
| 01 | [`01-plan.md`](01-plan.md) | Scope, milestones, work breakdown, risks, go/no-go gates |
| 02 | [`02-architecture.md`](02-architecture.md) | Crates, data model, store, query engine, ingest, UI, threading |
| 03 | [`03-tech-stack.md`](03-tech-stack.md) | Exact crates and versions, toolchain, rejected alternatives |
| 04 | [`04-testing.md`](04-testing.md) | Test pyramid, fixtures, fuzzing, performance and UI testing |
| 05 | [`05-ci-windows.md`](05-ci-windows.md) | GitHub Actions design, Windows runner specifics, release pipeline |
| 06 | [`06-decisions.md`](06-decisions.md) | ADR log: every load-bearing decision and its consequences |
| 07 | [`07-debate.md`](07-debate.md) | The 10-agent debate: positions, conflicts, resolutions, dissent |
| 08 | [`08-backlog.md`](08-backlog.md) | Epics, user stories, acceptance criteria, build order |
| 09 | [`09-review-and-v0.1-scope.md`](09-review-and-v0.1-scope.md) | **Review findings, v0.1 scope contract, re-baselined milestones. Read first.** |

---

## 3. Decisions at a glance

| Area | Decision |
|------|----------|
| UI framework | `gpui-kit = "=0.12.0"` (re-exports GPUI, `gpui-base`, `gpui-component`), pinned exactly; `DataTable` for the grid |
| Language / edition | Rust stable, edition 2024, MSRV pinned in `rust-toolchain.toml` |
| Workspace | **v0.1:** `nenrin-core`, `nenrin-parser`, `nenrin-app`. Target: `core`, `ingest`, `store`, `query`, `parser`, `app`, `cli`, `xtask` (ADR-025) |
| Canonical time | `i64` nanoseconds since Unix epoch, UTC; explicit precision, raw value, timezone status; range 1677–2262 with out-of-range flag |
| Event storage | Struct-of-arrays columns, interned low-cardinality strings, message arena, `u32` row ids |
| Indexes | Roaring bitmaps per categorical value + sorted time order + token inverted index |
| Query engine | Hand-rolled AST → selectivity-ordered bitmap plan. No DataFusion/DuckDB/Polars |
| Persistence | Single memory-mapped `.nrn` case file (columns, arena, indexes, manifest), atomically published |
| Sorting | Sort permutation over row ids; columns are never physically reordered |
| Ingest | Streaming `Source` → normaliser → sink; bounded channels; rayon over EVTX chunks |
| Parser isolation | Separate `nenrin-parser` worker process, memory-capped; **ships in v0.1** (ADR-009) |
| UI state | One query AST is the single source of truth; facets/chips are views of it |
| Grid | Fixed row height, frozen time column, no inline expansion; detail in inspector |
| Windows | MSVC toolchain, `lld-link`, embedded manifest/icon/version, portable zip + Inno Setup installer |
| CI | `windows-latest` + `ubuntu-latest` test matrix on every PR; Linux-only fuzz/bench nightly; tag-driven release |
| Security | Read-only evidence, no network, no telemetry, bounded allocation, CSV-injection-safe export |
| Scope v1 | EVTX + Chromium history + Plaso CSV. Firefox and generic CSV presets in v1.1 |

---

## 4. Budgets (the numbers the design is held to)

| Metric | Target | Hard fail |
|--------|--------|-----------|
| Cold start to interactive window | < 1.5 s | 3 s |
| Open cached 5M-event case | < 1.0 s | 2.5 s |
| Ingest 5M events (EVTX, 8 threads) | < 3 min | 6 min |
| Filter keystroke → painted result (5M rows) | < 50 ms p50, 120 ms p95 | 250 ms |
| Scroll | 60 fps at 1080p, 120 fps where display allows | any frame > 33 ms |
| Peak RSS, 5M events, all columns | < 1.5 GB | 2.5 GB |
| Case file size, 5M events | < 1.2 GB | 2 GB |
| PR CI wall clock (warm) | < 15 min | 25 min |
| Binary size, release | < 60 MB | 100 MB |

These are **targets**, not all of them measurements. The measured baselines are in
`benchmarks/` and in `09-review-and-v0.1-scope.md` §5; the budget rows that v0.1 does
not exercise (cached case open, case file size) belong to the `.nrn` design.

---

## 5. Non-goals for v1

- Live acquisition, disk imaging, memory forensics, registry hive parsing.
- Remote/team collaboration, server mode, case database sync.
- Plugin SDK or scripting. (The core is a library; a CLI exists; no plugin ABI yet.)
- macOS. The code should stay portable, but it is not a supported target.
- Editing evidence. Nenrin is read-only by construction.
- Full Plaso native (`.plaso`) support. v1 reads Plaso **CSV**; native storage is v2.

---

## 6. Timeline

> Superseded for the first build: see `09-review-and-v0.1-scope.md` §5 (M0 spikes,
> M1 core, M2 app = v0.1). The table below is the long-term roadmap.

| Phase | Duration | Outcome |
|-------|----------|---------|
| M0 — Skeleton + spikes | 1 week | Windows and Linux CI green; GPUI window on both; 5M-row `DataTable` spike measured |
| M1 — Core + EVTX | 3 weeks | Schema, columnar store, query engine, CLI, EVTX end-to-end |
| M2 — UI + sources | 3 weeks | Timeline UI, histogram, inspector, Chromium + Plaso, export |
| M3 — Hardening | 2 weeks | mmap persistence, parser worker, Windows packaging, perf pass |
| M4 — Beta + release | 2 weeks | Fuzzing, docs, installer, signed/unsigned release candidate |

Assumes one full-time engineer plus agent assistance. The milestone gates are
deliberately harsh: a failed gate changes scope, not the date.

---

## 7. How this plan was produced

Ten specialist agents argued the design independently — GPUI internals, Rust
performance, Windows platform, forensics domain, parsing, UX, testing, CI/CD,
security, and a red team. Their position papers, the conflicts between them, and
the resolutions are recorded verbatim-in-summary in [`07-debate.md`](07-debate.md).
The ADR log in [`06-decisions.md`](06-decisions.md) is the binding output.

Where the agents disagreed, the tie-breakers were:

1. **Forensic correctness beats speed.** Never lose provenance to save a column.
2. **Measure before adopting.** GPUI and the in-memory/mmap choice both have a
   spike and a numeric gate.
3. **The UI process never parses an untrusted byte.** Isolation is a release
   blocker even if it slips a milestone.
4. **Windows breakage is found on the PR, not the release.** But pixels are not
   gated on a GPU-less runner.
