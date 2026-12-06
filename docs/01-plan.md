# 01 — Delivery Plan

> **Superseded in part.** The v1.0 scope and the M0–M4 schedule below describe the
> long-term plan. The first build is **v0.1 (EVTX only, three crates)** with milestones
> re-baselined in [`09-review-and-v0.1-scope.md`](09-review-and-v0.1-scope.md). Treat
> §2.1 and §4 as the roadmap that v0.1 grows into, not as the next deliverable.

This document turns the architecture into a sequence of shippable, measurable
milestones. It is deliberately front-loaded with the two things most likely to
kill the project: **GPUI on Windows** and **the 5M-row table**.

---

## 1. Product definition

**One sentence:** Nenrin is a local, read-only desktop application that turns
EVTX, browser history, and Plaso CSV into one provenance-preserving timeline that
an analyst can filter interactively at millions of events.

**Primary user:** a DFIR analyst or incident responder on a Windows workstation,
working a case under time pressure, who currently alternates between EvtxECmd,
Plaso/Timesketch, Excel, and a text editor.

**Jobs to be done:**

1. "Get me from a folder of evidence to a trustworthy merged timeline in minutes."
2. "Let me isolate the 200 events that matter out of 4 million without waiting."
3. "Show me why this row says what it says — file, record, parser, hash."
4. "Let me hand a colleague a filtered export that is reproducible and defensible."

**Differentiators (why not just Timesketch/Kibana/AXIOM):**

- Local-first, no server, no ingest cluster, no browser tab.
- Sub-50 ms interactive filtering at 5M rows on a laptop.
- Provenance is a first-class column, not a tooltip afterthought.
- A query language that is also the UI state, so every click is reproducible text.

---

## 2. Scope

### 2.1 v1.0 — ship

| Capability | Detail |
|------------|--------|
| EVTX ingestion | Binary EVTX, chunk-level corruption recovery, core security/Sysmon/PowerShell fields |
| Chromium history | Chrome/Edge `History` SQLite, WAL-aware copy, `visits` as source of truth |
| Plaso CSV | Super-timeline CSV with column mapping and multi-row-per-artifact preservation |
| Canonical schema | Time, precision, timezone status, source, host, user, event code, action, message, provenance |
| Store | Columnar, interned, memory-mapped `.nrn` case file; atomic publish |
| Query | Field predicates, boolean logic, time ranges, free text, regex; facets and chips |
| UI | Virtualised table, density histogram, filter bar, inspector, status bar, keyboard nav |
| Export | Filtered CSV/JSONL + manifest (filters, versions, source hashes, display timezone) |
| Windows | Portable zip + Inno Setup installer, icon/version metadata, high-DPI, IME |
| Safety | Read-only evidence, parser worker isolation, bounded allocation, no network |

### 2.2 v1.1 — fast follow

- Firefox `places.sqlite` (different epoch and schema).
- Generic CSV with saved column presets (covers many niche tools).
- Saved queries and case annotations (bookmarks/tags) stored beside the case file.
- Optional encrypted case file (age or AES-GCM) — design now, ship later.
- Column chooser and saved layouts.

### 2.3 Explicitly out

- macOS support (code stays portable; no CI, no packaging).
- Live system acquisition, registry hives, MFT, memory images.
- Native `.plaso` storage, Timesketch API sync, Elasticsearch.
- Multi-user collaboration or a server component.
- Plugins/scripting.
- Editing or normalising evidence in place.

### 2.4 Cut list (if a milestone slips)

In order: Firefox → generic CSV presets → annotations → histogram brush →
saved layouts → encrypted case file. **Never cut:** provenance, read-only
guarantee, parser isolation, Windows CI, or the query/export reproducibility.

---

## 3. Workstreams

| Workstream | Crates | Owner skill | Est. dev-days |
|------------|--------|-------------|---------------|
| Domain & time | `nenrin-core` | Rust + forensics | 4 |
| Ingestion | `nenrin-ingest` | Parsing, robustness | 16 |
| Store & indexes | `nenrin-store` | Data structures, perf | 10 |
| Query | `nenrin-query` | Parsers, algorithms | 8 |
| UI | `nenrin-app` | GPUI, UX | 15 |
| Parser worker | `nenrin-parser` | IPC, Windows sandboxing | 5 |
| CLI & export | `nenrin-cli` | Rust, CSV | 3 |
| Packaging | `xtask`, `installer/` | Windows, CI | 3 |
| Test & CI | `tests/`, `.github/` | QA, DevOps | 8 |
| Docs & beta | `docs/` | Technical writing | 3 |
| **Total** | | | **75 + 20% buffer ≈ 90** |

At one full-time engineer that is ~13 weeks; with agent assistance and parallel
workstreams, the schedule below targets 11–12 weeks. The buffer is not optional:
GPUI upgrades and Windows surprises will consume it.

---

## 4. Milestones

Each milestone has a **demo**, **exit criteria**, and a **gate decision**. A gate
is not a status meeting; it is a numeric check that can fail.

### M0 — Skeleton and spikes (week 1)

**Deliverables**

- Cargo workspace with the eight crates and a shared `rust-toolchain.toml`.
- `nenrin-app` opens a GPUI window on Linux and Windows with a title, icon, and
  a `DataTable` containing 5,000,000 synthetic rows.
- CI (`ci.yml`) runs fmt, clippy, and tests on `ubuntu-latest` + `windows-latest`;
  a Windows release build is produced as an artifact on `main`.
- `spike/table` bench binary: synthetic rows, scroll, sort, filter, memory.
- `spike/evtx` binary: parse a 100 MB EVTX sample on both OSes and report
  records/s, errors, and peak RSS.
- ADR-001 (GPUI/gpui-kit) and ADR-012 (Windows CI) accepted or amended.

**Exit criteria**

| Check | Threshold |
|-------|-----------|
| Windows CI green from a clean cache | yes |
| GPUI window opens on Windows 11 VM at 150% DPI | yes |
| 5M-row first paint | < 2 s |
| Scroll frame time, 5M rows | p95 < 16 ms |
| Filter one facet, 5M rows | < 100 ms |
| Peak RSS, 5M synthetic rows | < 1.5 GB |
| EVTX parse throughput, 8 threads | > 50 MB/s |

**Gate:** if the table misses by < 2×, proceed and optimise in M2; if it misses by
> 2× or Windows cannot build GPUI reliably, invoke the fallback in ADR-001
(custom `uniform_list` delegate, then egui shell) before writing product code.

**Demo:** a Windows VM scrolling 5M rows while a live filter narrows them.

---

### M1 — Core, store, query, EVTX (weeks 2–4)

**Deliverables**

- `nenrin-core`: canonical `Event`, timestamp/precision/timezone model, IDs,
  provenance, `RecordIssue`, schema versioning.
- `nenrin-store`: columnar builder, interning, arenas, row ids, sort permutation,
  roaring indexes, `.nrn` writer (reader can be memory-only at this stage).
- `nenrin-query`: lexer, parser, AST, planner, bitmap evaluation, free text,
  regex, facet counts.
- `nenrin-ingest`: `Source` trait, EVTX source, normaliser, sink, progress,
  cancellation, per-record error accumulation.
- `nenrin-cli`: `ingest`, `query`, `export`, `inspect` commands. This is the
  headless test harness and the CI workhorse.
- Golden NDJSON fixtures for EVTX; property tests for time and query round-trip.

**Exit criteria**

| Check | Threshold |
|-------|-----------|
| Ingest 1M-event EVTX to `.nrn` | < 90 s |
| Query `event_id:4624 and host:WEB-01` over 1M | < 60 ms |
| Free-text query over 1M | < 150 ms |
| Reopen 1M case (memory reader) | < 2 s |
| Corrupt-chunk corpus: no panic, partial success | 100% |
| Query parser: 10k fuzz cases, no panic | 100% |
| Windows + Linux test suite | green |

**Gate:** query latency and memory within 1.5× of target. If not, stop adding
features and fix the data layout before UI work.

**Demo:** CLI ingests a real EVTX, prints 20 rows around a suspicious logon, and
exports the filtered set with a manifest.

---

### M2 — UI and remaining sources (weeks 5–7)

**Deliverables**

- App shell: title bar, query bar, histogram, facets, table, inspector, status bar.
- `TimelineDelegate` implementing `TableDelegate`: O(1) `rows_count` and
  `render_tr`, fixed row height, frozen time column, row/cell selection,
  column resize, sort.
- Query bar with autocomplete over field names and indexed values; chips render
  the same AST; histogram brush emits a time predicate.
- Inspector: Fields / Raw / Provenance tabs; raw EVTX XML rendered on demand from
  the source file and the record's `(chunk_index, event_record_id)` locator
  (ADR-028: `evtx 0.15.1` exposes no per-record byte offset).
- Chromium history source and Plaso CSV source.
- Export from the UI (CSV/JSONL + manifest), copy-as-TSV.
- Keyboard map, dark/light/high-contrast themes, 150% DPI pass, IME pass with a
  CJK input method on Windows.

**Exit criteria**

| Check | Threshold |
|-------|-----------|
| 5M-row case: filter → paint | p50 < 50 ms, p95 < 120 ms |
| 5M-row case: scroll | 60 fps sustained |
| First interactive paint after open | < 1.5 s |
| Scripted UI tests (`gpui-kit` headless) | 15 passing |
| Manual smoke on Windows 11 @ 150% + Japanese IME | pass |
| Empty/error/partial states reviewed | pass |

**Gate:** the three analyst tasks in §7 must be completable without a mouse and
without reading documentation. If not, fix UX before M3.

**Demo:** open a mixed case (EVTX + Chrome + Plaso), brush a 30-minute window,
pivot to one host, inspect provenance, export.

---

### M3 — Persistence, isolation, Windows hardening (weeks 8–9)

**Deliverables**

- `.nrn` memory-mapped reader: zero-copy columns, validated section table,
  corrupt-file fallback to re-ingest, schema migration hook.
- `nenrin-parser` worker: spawn, framed IPC, progress, cancellation, memory cap,
  Windows job object, crash quarantine.
- Windows packaging: icon, VERSIONINFO, manifest (DPI-aware, long-path aware),
  portable zip, Inno Setup installer, uninstaller, `SHA256SUMS.txt`.
- Diagnostics bundle with redaction; rotating logs; panic hook.
- Security P0 checklist from `07-debate.md` implemented and tested.
- Performance pass: arena compaction, query plan cache, histogram pre-aggregation.

**Exit criteria**

| Check | Threshold |
|-------|-----------|
| Open cached 5M case (mmap) | < 1 s |
| Peak RSS, 5M case | < 1.5 GB |
| Corrupt/zip-bomb/length-lie input | worker dies, UI survives, case marked partial |
| Installer on clean Windows 11 VM (no Rust, no VC redist) | installs and runs |
| Evidence hash/mtime unchanged after ingest | 100% |
| No network syscalls in E2E (firewall block-all) | pass |
| PR CI wall clock (warm) | < 15 min |

**Gate:** release-blocking security and packaging items must be green. If the
worker is not stable, ship the beta with in-process parsing **only** to trusted
testers and keep the worker as the v1.0 blocker.

---

### M4 — Beta and release candidate (weeks 10–11)

**Deliverables**

- 24-hour fuzz run per parser target, zero crashes; regressions committed.
- Beta with 3–5 analysts on real cases; instrumented task timings.
- Documentation: user guide, query language reference, case-file format,
  provenance/limitations page, privacy statement.
- Release workflow: tag → version check → build → sign (if certificate ready) →
  SBOM → attestation → GitHub Release.
- v1.0 release candidate; v1.1 backlog groomed.

**Exit criteria**

- No open P0/P1 bugs.
- All three analyst tasks completed in < 10 minutes by a first-time user.
- Fuzz clean; `cargo-deny` clean; no high-severity advisories.
- Installer and portable zip both pass a clean-VM checklist.
- Release notes state known limitations (accessibility, macOS, native Plaso).

**Gate:** ship, or slip two weeks once. A second slip triggers the cut list in
§2.4.

---

## 5. Critical path

```
M0 spike ──> store/query (M1) ──> table delegate (M2) ──> mmap reader (M3) ──> release
   │                │                    │
   └─ CI green      └─ EVTX parser       └─ Chromium + Plaso
```

The critical path is **store → query → table delegate**. Parsers are parallel and
additive; UI chrome, themes, and export are not on the critical path. The parser
worker can start after M1 because it consumes the same `Source` trait.

**Parallelisation for agents:** while one agent builds the EVTX source, another
can build the query parser against a synthetic `EventStore`, and a third can
build the `DataTable` delegate against the 5M-row spike. All three meet at the
`EventStore`/`RowSet` traits defined in M1.

---

## 6. Risk register

| # | Risk | L | I | Mitigation | Trigger / early warning |
|---|------|---|---|------------|-------------------------|
| R1 | GPUI Windows bugs (DPI, IME, focus) block UI | M | H | M0 spike on real Windows VM; pin `gpui-kit`; 150% DPI + IME from week 1; fallback ADR-001 | Any Windows-only UI bug open > 3 days |
| R2 | 5M-row table misses frame/filter budget | M | H | M0 numeric spike; custom delegate; profile before optimising; fallback to custom `uniform_list` | p95 > 33 ms after M2 week 1 |
| R3 | Memory blow-up on analyst laptops | H | H | mmap store; string arena; caps; `dhat`; 8 GB VM test | RSS > 1.5 GB at 5M |
| R4 | Parser correctness (timezone, epochs, fields) | M | H | Domain golden tests; diff vs EvtxECmd/plaso on same evidence; provenance | Any golden mismatch |
| R5 | Windows CI flaky/slow, team bypasses it | M | M | Warm cache, `lld-link`, headless tests only, timeouts, quarantine policy | PR > 25 min twice in a row |
| R6 | Scope creep (Firefox, native Plaso, plugins) | H | M | Cut list; v1.1 gate; "no" by default | Any unplanned parser in M1/M2 |
| R7 | Parser worker complexity slips | M | M | `ParserHost` trait with in-process impl first; worker is release blocker, not M1 blocker | Worker not stable by M3 exit |
| R8 | Accessibility gap unacceptable | M | M | Keyboard-complete, AccessKit via `gpui-kit`, copy-as-text, documented limits | Beta feedback from screen-reader user |
| R9 | GPUI/gpui-kit breaking upgrade | H | M | Exact pin, committed lockfile, upgrade only at milestone boundaries, 2-day budget | Upstream breaking change |
| R10 | Legal/evidentiary challenge | L | H | Hashes, read-only, provenance, export manifest, limitations doc | Any export without manifest |
| R11 | SmartScreen/signing delays release | M | M | Start Azure Trusted Signing paperwork in M2; ship unsigned with documented warning if needed | No certificate by M4 |
| R12 | Single-engineer bus factor | M | H | ADRs, docs, CLI-first testing, agent-ready backlog | Any undocumented subsystem |

L/I = likelihood/impact (H/M/L).

---

## 7. Acceptance scenarios (the three analyst tasks)

These are the product's real acceptance tests. They are scripted in M2 and run
with a first-time user in M4.

1. **Suspicious logon.** Given a mixed case, find all failed logons (4625)
   followed within 10 minutes by a successful type-3 or type-10 logon from a new
   IP, on any host. Export the result with provenance.
2. **Insider file access.** Given a host and a file path fragment, show every
   event touching it ±5 minutes, across EVTX and browser history, sorted by time.
3. **Timeline reconstruction.** Given a 30-minute window around a known alert,
   produce a de-duplicated super-timeline of logon, process, service, and web
   activity, and explain one row's provenance down to the source record.

Success: each task in under 10 minutes, keyboard-only, with no documentation.

---

## 8. Definition of done

A change is done when:

- `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
  and `cargo nextest run --workspace` pass on **both** Linux and Windows.
- New parser behaviour has a golden fixture and a malformed-input test.
- New query syntax has parser round-trip and evaluation tests.
- New hot-path code has a benchmark or an iai-callgrind baseline.
- No new `unsafe`; no new dependency without a line in `DEPENDENCIES.md`.
- User-visible changes update the changelog and, if needed, the query reference.
- The PR states its effect on the budgets in `00-overview.md` §4.

---

## 9. Change control

- **Scope changes** require an ADR amendment and an explicit cut from §2.4.
- **Dependency additions** require a one-line justification and a `cargo-deny`
  pass; GPUI/gpui-kit upgrades require a milestone-boundary slot.
- **Budget changes** (e.g. accept 2 GB RSS) require a written note in
  `06-decisions.md` and a test threshold update in the same PR.
- **Security exceptions** require a P0 review and a dated removal plan.
