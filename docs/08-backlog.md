# 08 — Backlog and Build Order

> **v0.1 filter.** Only tickets that serve the EVTX-only contract in
> `09-review-and-v0.1-scope.md` §3 are in the first build: NEN-001 to NEN-006 (with
> three crates, not eight), NEN-010, NEN-011 (in-memory only), NEN-012 (time order,
> no roaring), NEN-015, and a reduced NEN-020 to NEN-024 (basic filters, no DSL).
> NEN-013, NEN-014, NEN-016, NEN-025, NEN-026 and everything in M3/M4 are deferred.
> NEN-001 says "nine-crate"; the workspace has eight members at target and three
> in v0.1.
>
> Promoted into v0.1 by the owner on 2026-12-05 (ADR-025 amendment): the histogram
> with brush and the Groups tab (NEN-023, one column, no severity stacking),
> inspector pivots (part of NEN-024) and export with manifest (NEN-027, stages C1
> and C2). Shipped with the release round: the parser worker (NEN-031) and the
> light theme. Still deferred from NEN-031: crash quarantine and diagnostics
> (NEN-032); from NEN-033: icon, installer, signing; from NEN-043: version check,
> signing, SBOM, attestation, publishing.

The backlog is ordered by dependency, not by wishlist. Each epic has a milestone,
a demo, and acceptance criteria. Estimates are engineer-days for one experienced
Rust developer; agent assistance can parallelise independent epics but does not
remove the review/integration cost.

---

## 1. Epic map

| Epic | Milestone | Est. | Depends on | Demo |
|------|-----------|------|------------|------|
| E0 Repo, CI, skeleton | M0 | 3 | — | Windows + Linux CI green; GPUI window |
| E1 Core schema and time | M1 | 4 | E0 | Round-trip EVTX/Chromium/Plaso timestamps |
| E2 Columnar store + `.nrn` writer | M1 | 10 | E1 | 1M synthetic events ingested and queried |
| E3 Query engine | M1 | 8 | E2 | Facet + time + text queries over 1M |
| E4 EVTX source | M1 | 8 | E1 | Real EVTX → CLI timeline |
| E5 Chromium source | M2 | 4 | E1 | Chrome/Edge history → timeline |
| E6 Plaso CSV source | M2 | 4 | E1 | Super-timeline CSV → timeline |
| E7 CLI + export | M1/M2 | 3 | E2, E3 | `ingest`, `query`, `export`, `inspect` |
| E8 UI shell + layout | M2 | 5 | E0, E3 | Window with query bar, facets, table, inspector |
| E9 Timeline table + filters + histogram | M2 | 8 | E8, E3 | 5M rows, brush, chips, keyboard nav |
| E10 Inspector + provenance + export UI | M2 | 4 | E9 | Fields/Raw/Provenance; export with manifest |
| E11 Parser worker + security hardening | M3 | 6 | E4–E6 | Corrupt input kills worker, not app |
| E12 mmap reader + packaging + perf | M3 | 6 | E2, E9 | Open 5M in <1 s; installer on clean VM |
| E13 Beta, fuzz, docs, release | M4 | 5 | all | RC + release notes |
| E14 v1.1 Firefox + CSV presets + annotations | v1.1 | 8 | v1.0 | Firefox timeline, saved case notes |

Total v1.0: ~78 dev-days before buffer; with 20% buffer ≈ 94 days ≈ 13 weeks.
The schedule in `01-plan.md` targets 11–12 weeks by parallelising E4/E5/E6 and
E8/E9 with agent assistance.

---

## 2. M0 tickets (first commit → first gate)

### NEN-001 — Workspace skeleton

**As a** developer, **I want** the nine-crate workspace with shared lints and a
pinned toolchain, **so that** every later change has a home.

Acceptance:

- `cargo metadata` lists `core`, `store`, `query`, `ingest`, `parser`, `app`,
  `cli`, `xtask`.
- `rust-toolchain.toml` pins 1.100.1; edition 2024; `Cargo.lock` committed.
- `cargo fmt --check` and `cargo clippy --workspace --all-targets -- -D warnings`
  pass on Linux.
- `.gitattributes` enforces LF and marks `*.evtx`/`*.nrn` binary.
- `DEPENDENCIES.md` exists with the first entries.

### NEN-002 — CI skeleton

**As a** team, **I want** Windows and Linux CI on every PR, **so that** Windows
breakage is caught immediately.

Acceptance:

- `ci.yml` runs fmt, clippy, and a test matrix on `ubuntu-latest` +
  `windows-latest`.
- Windows job builds a trivial `nenrin-app` binary and runs `--selftest`.
- `cargo-deny` runs and passes with the license allowlist.
- A red Windows job blocks merge (branch protection documented).
- Warm PR < 15 min.

### NEN-003 — GPUI window

**As an** analyst, **I want** a native window that opens on Windows and Linux,
**so that** the framework is proven before product work.

Acceptance:

- `nenrin-app` opens a window with title "Nenrin", icon, and a `DataTable`
  containing 5,000,000 synthetic rows.
- Window opens on Windows 11 at 150% DPI and on Linux X11/Wayland.
- `--safe-mode` sets `GPUI_DISABLE_DIRECT_COMPOSITION=1` and still opens.
- No console window in release (`windows_subsystem = "windows"`).

### NEN-004 — 5M-row table spike

**As a** performance owner, **I want** measured numbers, **so that** the M0 gate
is a fact, not an opinion.

Acceptance:

- `spike/table` measures first paint, scroll p50/p95/p99, one-facet filter,
  sort, and peak RSS at 5M rows.
- Results committed to `benchmarks/m0-table.md` with machine specs.
- Gate: first paint < 2 s, scroll p95 < 16 ms, filter < 100 ms, RSS < 1.5 GB.
- If the gate fails by >2×, ADR-001 fallback is triggered before M1.

### NEN-005 — EVTX spike

**As a** parser owner, **I want** throughput and robustness numbers on both OSes.

Acceptance:

- `spike/evtx` parses a 100 MB EVTX sample on Linux and Windows.
- Reports records/s, MB/s, error count, peak RSS.
- Truncated/corrupt chunk yields issues, not a panic.
- Gate: >50 MB/s with 8 threads; no panic on the corpus.

### NEN-006 — ADR review

**As a** team, **I want** ADR-001/003/007/012 accepted or amended with M0 data.

Acceptance:

- ADRs updated with measured numbers and a go/no-go note.
- `07-debate.md` assumption matrix reviewed against the actual test machine.
- Any scope change recorded in `01-plan.md` §2.4.

---

## 3. M1 tickets (core → CLI)

### NEN-010 — Canonical event and time

**As a** developer, **I want** one event type and one time model, **so that**
every source converges safely.

Acceptance:

- `Event`, `EventDraft`, `Provenance`, `EventFlags`, `TimestampPrecision`,
  `TimestampStatus` defined.
- FILETIME (1601/100 ns), Chromium (1601/µs), Firefox (Unix/µs), ISO-8601 with
  offset all convert to `i64` ns UTC.
- 1601 zero → `unknown`; out-of-range → `out_of_range`; no panic.
- Property tests: round-trip within precision; no f64 anywhere.
- Golden test: 1.34×10¹⁶ µs round-trips exactly.

### NEN-011 — Columnar store builder

**As a** performance owner, **I want** struct-of-arrays with interning and an
arena, **so that** 5M events fit in ~1 GB.

Acceptance:

- Columns for ts, source, severity, flags, event code, host, user, message refs.
- Interner dedups and serializes; arena appends UTF-8 with `(offset, len)`.
- `append_batch` is single-writer, bounded, and allocation-stable.
- `dhat` test: 5M synthetic events < 1.5 GB peak.
- Unit tests for empty/unknown/truncated values.

### NEN-012 — Time order and indexes

**As an** analyst, **I want** instant time ranges and facet filters.

Acceptance:

- Radix sort builds `order: Vec<u32>` by `(ts, row_id)` in <100 ms at 5M.
- Roaring bitmaps per categorical value; serialization round-trip.
- Binary search time range returns the exact row-id slice.
- Property test: shuffled input → identical order.

### NEN-013 — Query lexer/parser/AST

**As an** analyst, **I want** a query language that matches the UI.

Acceptance:

- Grammar in `02-architecture.md` §5.1 implemented.
- Precedence, parentheses, quoting, escapes, aliases, CIDR, time literals.
- Errors carry byte spans and suggestions.
- 10k malformed inputs: no panic; property round-trip on valid ASTs.

### NEN-014 — Query planner/executor

**As an** analyst, **I want** sub-50 ms filtering at 5M.

Acceptance:

- `RowSet::{All, Range, Bitmap, Empty}`; selectivity-ordered AND.
- Facet counts and 1024-bucket histogram.
- Token index for free text; regex candidates-only with cancellation.
- Oracle test: bitmap result == naive scan for 1k random queries.
- Bench: one facet <10 ms, boolean+time <30 ms, text <80 ms at 5M.

### NEN-015 — EVTX source

**As an** analyst, **I want** EVTX records normalised with provenance.

Acceptance:

- Chunk validation, corrupt-chunk recovery, per-record issues.
- Fields from `02-architecture.md` §6.3 mapped.
- Parallel chunk parse with ordered emit.
- Golden fixtures for 4624/4625/4688/1102/Sysmon; partial-file test.
- Throughput >50 MB/s at 8 threads.

### NEN-016 — CLI

**As a** developer, **I want** a headless pipeline, **so that** CI and forensic
exports don't need a GUI.

Acceptance:

- `nenrin ingest <paths> --out case.nrn`
- `nenrin query case.nrn "<query>" --format table|json|jsonl`
- `nenrin export case.nrn "<query>" --out filtered.csv --manifest`
- `nenrin inspect case.nrn --source <id> --ordinal <n>`
- Exit codes: 0 success, 2 parse error, 3 partial ingest, 4 corrupt case.
- Works identically on Linux and Windows.

---

## 4. M2 tickets (UI → sources)

### NEN-020 — App shell and layout

**As an** analyst, **I want** the timeline layout from the design.

Acceptance:

- Query bar, histogram, facets, table, inspector, status bar.
- Panels resizable/collapsible; `F9` facets, `F10` inspector.
- Status bar shows filtered/total, latency, memory, UTC/local.
- Empty/loading/error states per `02-architecture.md` §7.9.

### NEN-021 — TimelineDelegate and row cache

**As an** analyst, **I want** smooth scrolling at 5M rows.

Acceptance:

- `TableDelegate` with O(1) `rows_count` and `render_tr`.
- Fixed 24/28 px rows; frozen time column; column resize; sort.
- `RowCache` pre-formats 200 rows; no `format!` in render.
- 60 fps at 1080p; p95 frame <16 ms.
- Selection: click, Ctrl, Shift range, Ctrl+A filtered, copy TSV.

### NEN-022 — Query bar and facets

**As an** analyst, **I want** one query state, visible as text and chips.

Acceptance:

- `gpui-component` text input with IME support.
- Autocomplete for fields/operators/values.
- Chips render the AST; adding/removing a chip edits the text.
- Debounce 120 ms; stale generation dropped; old rows dimmed, never blanked.
- Parse error underlines token, keeps last valid query.

### NEN-023 — Histogram

**As an** analyst, **I want** to brush a time window.

Acceptance:

- 1024 canvas bars, severity-stacked, Okabe–Ito + glyphs.
- Brush emits `time between`; double-click clears.
- Viewport bracket; click-to-centre.
- Non-time sort shows "density by time (unsorted)".
- Histogram and table share the same x-axis when time-sorted.

### NEN-024 — Inspector

**As an** analyst, **I want** to defend a row.

Acceptance:

- Fields / Raw / Provenance tabs.
- Raw EVTX XML rendered on demand from source + offset; CSV/SQLite row.
- Provenance: path, hash, record offset, parser version, ingest run, UID.
- Context actions: ±5 min, same host, same user, exclude source; count on hover.
- Copy field/row/JSON.

### NEN-025 — Chromium source

Acceptance:

- Copy `History` + `-wal` + `-journal` before open.
- Read-only, defensive, extension-disabled.
- `visits` joined to `urls`/`visit_source`; transition decoded.
- Imported/synced rows flagged low confidence.
- Fixture with WAL and deleted rows; golden output.

### NEN-026 — Plaso CSV source

Acceptance:

- Columns mapped; unknown columns preserved in raw view.
- ISO-8601 offset preserved; `ts_raw` kept.
- Multi-row-per-artifact preserved; no dedup.
- Adversarial CSV tests (unclosed quote, 10 MiB field, invalid UTF-8).

### NEN-027 — Export

Acceptance:

- CSV/JSONL from the current filtered set.
- Manifest: query text, filters, tool version, parser versions, source hashes,
  display timezone, row count.
- CSV formula-injection guard.
- Golden export bytes; manifest snapshot.

---

## 5. M3 tickets (persistence → release)

### NEN-030 — `.nrn` reader (mmap)

Acceptance:

- Header/section validation, CRC32C, alignment checks.
- Zero-copy column access; corrupt file → clear error + re-ingest offer.
- Open 5M case <1 s; RSS <1.5 GB.
- Windows: close mmap before rename/delete; test `os error 32` path.

### NEN-031 — Parser worker

Acceptance:

- `nenrin-parser` spawns, frames IPC, streams batches/progress/issues.
- 2 GiB cap; kill-on-close; cancellation terminates cleanly.
- Crash → source quarantined, UI alive, other sources continue.
- Corrupt/zip-bomb/length-lie test.
- Windows job object + Linux `setrlimit`.

### NEN-032 — Diagnostics and logging

Acceptance:

- Rotating JSON logs in local app data; ring buffer 2000 events.
- `--diagnostics` produces a zip with version/OS/GPU/log tail/ingest stats.
- Golden test: no paths, usernames, SIDs, hostnames, or record contents.

### NEN-033 — Windows packaging

Acceptance:

- Icon + VERSIONINFO embedded; exactly one manifest with `PerMonitorV2`.
- Portable zip + per-user Inno Setup installer; uninstaller.
- `SHA256SUMS.txt`; PDB symbols artifact.
- Clean Windows 11 VM install/run/uninstall.
- `--selftest` and `--smoke-window` pass; `--safe-mode` passes.

### NEN-034 — Performance pass

Acceptance:

- Query plan cache; histogram cache; arena compaction.
- 5M filter p50 <50 ms, p95 <120 ms.
- Frame p95 <8 ms on the reference Windows machine.
- 8 GB VM: no OOM, no swap death; degraded mode documented.

---

## 6. M4 tickets (beta → release)

### NEN-040 — Fuzz and regression corpus

Acceptance:

- 6 targets; 24 h clean; corpus committed; every crash has a regression test.
- Windows corpus replay in CI.

### NEN-041 — Beta program

Acceptance:

- 3–5 analysts run the three acceptance scenarios (`01-plan.md` §7).
- Time-to-answer and friction notes recorded.
- P0/P1 bugs triaged; no open P0 at RC.

### NEN-042 — Documentation

Acceptance:

- User guide, query reference, case-file format, provenance/limitations,
  privacy statement, Windows install/troubleshooting.
- Known limitations: accessibility, macOS, native Plaso, 10M ceiling.

### NEN-043 — Release pipeline

Acceptance:

- Tag → version check → build → sign (if ready) → installer → SBOM → attest →
  GitHub Release.
- Artifacts: zip, setup.exe, symbols, checksums, SBOM.
- Release notes generated; known issues listed.

---

## 7. v1.1 backlog (post-release)

| Ticket | Feature | Est. | Why later |
|--------|---------|------|-----------|
| NEN-050 | Firefox `places.sqlite` | 4 | Additive source; epoch/schema variant |
| NEN-051 | Generic CSV presets | 3 | Covers niche tools without a parser each |
| NEN-052 | Annotations (bookmarks/tags) | 3 | Sidecar keyed by event UID |
| NEN-053 | Triage mode | 3 | Saved hunts, live tail, hidden facets |
| NEN-054 | Partial-query during ingest | 5 | Sealed segments + prefix snapshot |
| NEN-055 | Encrypted case file | 5 | age/AES-GCM; design now, ship later |
| NEN-056 | Column chooser/layouts | 2 | Persist per schema |
| NEN-057 | MSI/WiX for GPO/SCCM | 3 | Enterprise procurement trigger |
| NEN-058 | IPv6 CIDR + more fields | 2 | Domain completeness |

---

## 8. Build order (critical path)

```
E0 ──> E1 ──> E2 ──> E3 ──> E4 ──> E7 ──> E8 ──> E9 ──> E12 ──> E13
        │       │       │       │
        │       │       │       └─> E5/E6 (parallel, after E1)
        │       │       └─> E7 (CLI, after E2/E3)
        │       └─> E11 (worker, after E4–E6)
        └─> E10 (inspector, after E9)
```

**Parallel lanes for agents:**

- Lane A: E2 store → E3 query → E12 mmap.
- Lane B: E4 EVTX → E5 Chromium → E6 Plaso → E11 worker.
- Lane C: E8 shell → E9 table → E10 inspector.
- Lane D: E0 CI, E7 CLI, E13 release (continuous).

All lanes meet at the `Event`/`EventSink`/`RowSet` traits defined in E1–E3. Do
not start Lane C before the `RowSet` API is stable; do not start E11 before the
`Source` trait is stable.

---

## 9. Definition of ready / done

**Ready:** the ticket names the user-visible outcome, the acceptance test, the
affected budget, and the assumption it depends on (from `06-decisions.md` §0).

**Done:** the `01-plan.md` §8 checklist, plus:

- The acceptance test exists and passes on Linux and Windows.
- Any new parser path has a malformed-input test.
- Any new query syntax has an oracle test.
- Any hot-path change has a benchmark number in the PR.
- The ADR/assumption register is updated if the decision changed.

---

## 10. Labels and priorities

- `p0`: release blocker (security, data loss, Windows install).
- `p1`: required for the milestone demo.
- `p2`: v1.1 / nice-to-have.
- `perf`: budget-affecting; requires a benchmark.
- `windows`: needs a real Windows run, not just `cargo check`.
- `parser`: needs fuzz/golden coverage.
- `ux`: needs a manual smoke or headless UI test.
- `assumption`: reopens an ADR; link the assumption row.

A ticket without a milestone, an acceptance test, and a priority is not ready to
be worked on.
