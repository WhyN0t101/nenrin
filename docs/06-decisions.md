# 06 — Decision Log (ADRs)

Every load-bearing decision, why it was made, what it costs, and what would
reopen it. ADRs are append-only: supersede, don't rewrite. The debate that
produced them is in `07-debate.md`.

---

## 0. Shared assumption register

Most disagreements between the ten agents traced back to unstated assumptions
about **who the user is** and **how much data they have**. These are the
assumptions the plan is built on; each agent's own addendum is in
`07-debate.md` §3.

### Target user

| Dimension | Assumption |
|-----------|------------|
| Primary role | DFIR examiner / incident responder doing deep-dive analysis |
| Secondary role | SOC analyst doing fast triage on the same case file |
| Expertise | Comfortable with event IDs, logon types, timelines; not a developer; keyboard-heavy |
| Machine | Windows 10/11 x64 laptop or desktop; **16 GB RAM baseline, 8 GB minimum**; 4–8 cores; integrated GPU; 1920×1080 or 2560×1440 at 125–150% scaling |
| Context | Offline or air-gapped; evidence on local disk or a mounted image; no server, no cluster, no internet |
| Buyer vs operator | Team lead/IR manager buys; the examiner operates. v1 optimises for the operator, not the buyer's dashboard |
| Tolerance | Will wait 2–5 minutes for a 5M-event ingest; will not tolerate a 2-second filter or a UI that blanks |

### Data volume

| Dimension | Typical | p95 | Design maximum |
|-----------|---------|-----|----------------|
| Events per case | 1–3M | 5M | 10M (hard ceiling; graceful refusal above) |
| Sources / files | 5–20 EVTX + 1–3 browser DBs + 1 Plaso CSV | 50 | 200 |
| Time span | 1–30 days | 90 days | multi-year, sparse |
| Message size | 120–200 bytes | 1 KiB | 64 KiB cap per record |
| Case file | 300–700 MB | 1.2 GB | 2 GB |
| Peak RSS | 0.6–1.1 GB | 1.5 GB | 2.5 GB hard fail |
| Ingest time | < 2 min | < 5 min | 10 min then warn |
| Filter latency | < 50 ms | 120 ms | 250 ms |

If the real workload turns out to be 500k events on 8 GB laptops, several
decisions simplify (see §7). If it turns out to be 50M events on 32 GB
workstations, the store and query engine need a different design (see ADR-007).

**Why this profile and not the agents' extremes.** The ten agents' own estimates
ranged from "50k–200k typical, 10M max, 16 GB" (Windows/CI lenses) to "2–5M
typical, 50M max, 32–64 GB" (GPUI/performance lenses). The plan deliberately sits
between them: it optimises the 1–3M case that most examiners actually open,
guarantees 5M (the stated p95), and sets a 10M design ceiling. The mmap store and
the 16 GB baseline mean an 8 GB machine degrades gracefully and a 32 GB machine
gets page-cache speed without a second architecture. The 50M case is a **v2
trigger** (out-of-core/DuckDB/Parquet or a thin client), not a v1 requirement —
and the assumption matrix in `07-debate.md` §2 records exactly which agent would
flip which decision at that point.

---

## Decision index

| ADR | Decision | Status |
|-----|----------|--------|
| 001 | GPUI via `gpui-kit 0.12` / `gpui-pre 0.3.15`, gated by an M0 spike | Accepted |
| 002 | GPUI-free core/store/query/ingest crates; CLI-first testing | Accepted |
| 003 | Canonical time is `i64` ns UTC with precision and timezone status | Accepted |
| 004 | Columnar struct-of-arrays, interning, text arena | Accepted |
| 005 | Stable `u32` row ids and sort permutations; never reorder columns | Accepted |
| 006 | Hand-rolled bitmap query engine; no DataFusion/DuckDB/Polars | Accepted |
| 007 | Single memory-mapped `.nrn` case file; evidence never mmapped | Accepted |
| 008 | Streaming ingest with bounded channels and rayon over EVTX chunks | Accepted |
| 009 | Parser runs in a separate, memory-capped process (release blocker) | Accepted |
| 010 | One query AST is the UI's single source of truth | Accepted |
| 011 | Fixed-row-height `DataTable`; no inline row expansion | Accepted |
| 012 | Windows is a required PR gate; pixels are not | Accepted |
| 013 | Evidence is read-only and every row carries provenance | Accepted |
| 014 | No network, no telemetry, no auto-update in v1 | Accepted |
| 015 | v1 scope: EVTX + Chromium + Plaso CSV; Firefox in v1.1 | Accepted |
| 016 | `panic = "unwind"` with `catch_unwind` at parser boundaries | Accepted |
| 017 | Bundled SQLite, read-only copy including WAL/SHM | Accepted |
| 018 | CSV export neutralises formula injection | Accepted |
| 019 | Exact-pin GPUI family; upgrades only at milestone boundaries | Accepted |
| 020 | `thiserror` in libraries, `anyhow` only at app/CLI boundaries | Accepted |
| 021 | Accessibility: keyboard-complete + AccessKit, no full grid claim | Accepted |
| 022 | Windows packaging: static CRT, GPUI manifest, zip + Inno Setup | Accepted |
| 023 | Timezone display is UTC by default, local as an explicit transform | Accepted |
| 024 | EVTX fixtures are generated on Windows CI, not vendored from unclear sources | Superseded by ADR-031 |
| 025 | v0.1 scope is EVTX + timeline + basic filter; two crates (`core`, `app`) | Accepted (supersedes ADR-015 for v0.1) |
| 026 | Omarchy (native Wayland/Hyprland) and Windows are both first-class | Accepted (amends ADR-012 framing) |
| 027 | EVTX instants are UTC with source offset 0; host local zone is separate metadata | Accepted (supersedes EVTX parts of ADR-003, ADR-023) |
| 028 | SHA-256 is the evidence hash; EVTX locator is `(chunk_index, event_record_id)` | Accepted (supersedes BLAKE3 identity in ADR-013) |
| 029 | GPUI pin: vendored snapshot and a Zed git-rev fallback before egui | Accepted (amends ADR-001, ADR-019) |
| 030 | Proprietary, all rights reserved | Accepted |
| 031 | Public-sample test corpus, pinned and hash-verified | Accepted (supersedes ADR-024) |
| 032 | The `user` field is the actor, except for logon events where it is the account logging on | Accepted |
| 033 | Release binary ships without debug info; debug info is kept in a separate packed file | Accepted |

---

## ADR-001 — UI framework: GPUI via `gpui-kit`

**Context.** GPUI is Zed's GPU-accelerated, retained-mode UI framework. The
crates.io `gpui 0.2.2` release is a year stale; Zed's main branch is the real
framework. `gpui-kit 0.12.0` publishes an umbrella crate that pins
`gpui-pre 0.3.15` exactly and ships `DataTable`/`TableDelegate`, AccessKit, and
headless UI tests. The alternative is egui/iced/Tauri/Qt.

**Decision.** Use `gpui-kit = "=0.12.0"` with the `gpui-pre` backend. Do not add
`gpui 0.2.2`. Treat the framework as a pinned dependency, not a version range.

**Consequences.** We get `uniform_list`-based virtualisation, a table widget,
fixed/resizable columns, selection, and a test harness without writing a grid.
We accept a young framework, a thin Windows/a11y story, and a quarterly upgrade
tax. The M0 spike (5M rows, Windows, 150% DPI) is the go/no-go.

**Reopen if.** The M0 table misses its budget by >2×, Windows cannot build/launch
GPUI reliably for a week, or `gpui-kit` is abandoned. Fallback order: pinned
`gpui-pre` git rev + custom `uniform_list` delegate, then egui over the same
core crates. The core/store/query/ingest crates are UI-agnostic precisely so this
fallback is possible.

---

## ADR-002 — GPUI-free core; CLI-first

**Context.** A GUI-only architecture makes parsing, query, and performance
untestable on a GPU-less CI runner and couples every change to framework churn.

**Decision.** `nenrin-core`, `nenrin-store`, `nenrin-query`, and `nenrin-ingest`
have no GPUI dependency. `nenrin-cli` exposes ingest/query/export/inspect. GPUI
lives only in `nenrin-app`.

**Consequences.** CI can test the product's riskiest logic on both OSes without a
display. The CLI is also a forensic feature (reproducible exports). The cost is
one extra binary and some wiring.

**Reopen if.** Never; this is a structural invariant.

---

## ADR-003 — Canonical time

**Context.** Sources use different epochs (EVTX FILETIME 1601/100 ns, Chromium
1601/µs, Firefox Unix/µs, Plaso ISO-8601 with offsets). Floats corrupt
nanosecond-scale values; local time loses meaning; micros collapse 100 ns ties.

**Decision.** Store `ts_utc_ns: i64` (nanoseconds since Unix epoch, UTC), plus
`ts_precision`, `ts_status`, `ts_raw`, and an optional `tz_offset_min`. Range is
1677–2262; out-of-range values (including the 1601 zero sentinel) are flagged and
sorted last, never silently clamped. Display UTC by default; local time is an
explicit transform (ADR-023).

**Consequences.** Exact EVTX ordering, one 8-byte sort key, no float paths. Events
outside the range need a flag and a raw display. The schema is stable across
sources.

**Reopen if.** A source legitimately produces pre-1677 timestamps that must sort
correctly; then add an i128 path or a separate "epoch offset" column.

---

## ADR-004 — Columnar store

**Context.** `Vec<Event>` with four `String`s per row costs ~2.5–3 GB at 5M and
turns every filter into a pointer chase.

**Decision.** Struct-of-arrays columns; intern low-cardinality strings to `u32`;
store free text in one UTF-8 arena with `(offset, len)` refs; cap messages at
64 KiB.

**Consequences.** ~0.9–1.1 GB at 5M, cache-friendly scans, O(1) exact-match
lookups. Ingest must maintain interners and arenas; random access to a message
is a slice, not a `String`.

**Reopen if.** Message templating (v1.1) changes the arena layout; that is an
additive schema version, not a reversal.

---

## ADR-005 — Row ids and sort permutations

**Context.** Analysts sort by time, host, user, severity, and event code. Physically
reordering 1 GB of columns per sort is unacceptable and invalidates indexes.

**Decision.** `row_id` is insertion order and immutable. Sorting produces a
`Vec<u32>` permutation, cached (max 4), with a stable `row_id` tie-break.

**Consequences.** Indexes and annotations stay valid across sorts. Each cached
sort costs ~20 MB; eviction is explicit. Query results are a set + an order.

**Reopen if.** A sort needs a key not in memory; add a computed key column.

---

## ADR-006 — Hand-rolled bitmap query engine

**Context.** The workload is millions of rows with simple predicates, repeated
interactively with small deltas. DataFusion/DuckDB/Polars bring large binaries,
planning overhead, their own memory/row batches, and Windows build complexity.

**Decision.** Hand-rolled lexer/parser/AST/planner/executor over roaring bitmaps,
a sorted time order, and a token inverted index. Selectivity-ordered AND,
bitmap OR, materialised NOT.

**Consequences.** We own ~2k lines of query code and its tests, but we control
row ids, cancellation, memory, and binary size. Facet counts and histogram are
first-class, not SQL afterthoughts.

**Reopen if.** The language needs joins, group-by, or multi-table aggregation; then
evaluate DuckDB behind the same `Query` trait. The UI/AST does not change.

---

## ADR-007 — Memory-mapped `.nrn` case file

**Context.** In-memory 5M events is ~1 GB; analysts run other tools; reopening a
case must not re-parse for minutes. A row-store (SQLite) is slow for bulk
columnar scans; B-tree stores add page overhead.

**Decision.** A single `.nrn` file with a validated section table: fixed columns,
interner, text arena, time order, serialized roaring indexes, manifest. Write to
a temp file and atomically publish. Read via `memmap2` and zero-copy
`bytemuck` casts. **Evidence files are never mmapped**; they are read with
`pread` into bounded buffers.

**Consequences.** Reopen in milliseconds; the OS manages the page cache; RSS can
stay under 1.5 GB. Windows holds a file handle while mapped, so close before
rename/delete; validate every offset/CRC and fall back to re-ingest on damage.

**Reopen if.** 10M+ events on 8 GB machines becomes the norm; then add compressed
segments or an out-of-core scan path.

---

## ADR-008 — Streaming ingest

**Context.** A 2 GB EVTX file must not be loaded into memory; the UI must show
progress and cancel cleanly.

**Decision.** `Source → normaliser → sink` with bounded `crossbeam-channel`
batches (≤8 MiB), rayon over independent EVTX chunks with a bounded reorder
buffer, coalesced progress at 10 Hz, and a `CancelToken`.

**Consequences.** Memory is bounded by batch size, not file size; order is
preserved; cancellation is a value, not a panic. Backpressure is explicit.

**Reopen if.** A source cannot be chunked; then it gets a streaming parser or a
separate process with a smaller cap.

---

## ADR-009 — Parser process isolation

**Context.** Evidence is adversarial. A parser bug or a lying length can crash or
exhaust the UI process; a forensic tool that dies mid-triage loses the analyst's
work.

**Decision.** `nenrin-parser` is a separate process per source, framed IPC over
stdin/stdout, a 2 GiB memory cap (Windows Job Object; `setrlimit` on Linux),
kill-on-close, and quarantine-on-crash. The UI process never parses untrusted
bytes. Early milestones may use an in-process `ParserHost`; the worker is a
**release blocker**.

**Consequences.** Crash containment and clean cancellation; more moving parts and
IPC tests. A worker crash marks one source partial, not the case.

**Reopen if.** Process spawn is too slow for many small files; then pool workers,
but never parse in the UI process.

---

## ADR-010 — Query AST as the single UI state

**Context.** Form-only filters drift from a text query; text-only filters are
hostile at 3 a.m. Chips that are not the query are a lie.

**Decision.** The query string is the state. Facets, chips, histogram brushes, and
context actions all append/remove clauses in the same AST; the text and chips are
two views of it. Autocomplete suggests fields and indexed values.

**Consequences.** Every click is reproducible text; saved queries are portable;
one parser to test. The UI must render chips from the AST and keep the text in
sync, including on parse errors (last valid query stays active).

**Reopen if.** A visual query builder becomes a product requirement; it still
emits the same AST.

---

## ADR-011 — Fixed-row-height table

**Context.** Variable row heights break scroll-to-time and make 4M-row navigation
land hundreds of rows off. Inline expansion changes heights mid-scroll.

**Decision.** Fixed row height (24/28 px), `DataTable` virtualisation, frozen time
column, no inline expansion. Detail lives in the inspector.

**Consequences.** Exact `scroll_to_item`, predictable frame cost, simple hit
testing. Long messages truncate with a tooltip/inspector; users cannot expand a
row in place.

**Reopen if.** A detail-in-row workflow proves essential; then a separate
"expanded view" pane, not variable heights in the main list.

---

## ADR-012 — Windows-first CI, no pixel gate

**Context.** Windows is the product; Linux-only development hides `cfg(windows)`,
linker, manifest, path, and DPI bugs for weeks. But a GPU-less hosted runner
cannot meaningfully test rendering.

**Decision.** Every PR runs fmt, clippy (Linux), tests on Ubuntu **and** Windows,
and `cargo-deny`. Windows compiles the real app and runs headless UI tests;
`--selftest` is required. `--smoke-window` is non-blocking on PRs and required on
`main`. Rendering/screenshot tests are nightly/Linux or manual Windows.

**Consequences.** Windows breakage surfaces on the PR. CI is slower and more
expensive; a red Windows job blocks merge. Pixels still need a human/VM check.

**Reopen if.** Windows CI becomes chronically flaky; then quarantine specific
tests, not the whole job.

---

## ADR-013 — Read-only evidence and provenance

**Context.** A forensic tool that mutates evidence or loses the link between a row
and its source is not defensible.

**Decision.** Open evidence read-only; copy SQLite (with WAL/SHM) before opening;
hash sources with BLAKE3; store source path/hash/record offset/parser version per
event; assert hash and mtime unchanged after ingest.

**Consequences.** Every row can be traced to a byte offset; exports carry a
manifest. Moving evidence breaks raw view (clearly reported), not the timeline.

**Reopen if.** Never.

---

## ADR-014 — No network, no telemetry

**Context.** Case data is sensitive; an air-gapped lab may not allow egress.

**Decision.** No telemetry, no crash upload, no auto-update, no account. Logs are
local. The diagnostics bundle is explicit and redacted. CI proves no outbound
connection in an E2E run.

**Consequences.** Support relies on user-provided bundles. Updates are manual.
This is a feature for the target user.

**Reopen if.** An enterprise deployment requires a managed update channel; it
must be opt-in and separately audited.

---

## ADR-015 — v1 scope

**Context.** EVTX + three browser formats + Plaso is five parsers and five schema
mappings; that is a research project, not a v1.

**Decision.** v1: EVTX, Chromium (Chrome/Edge), Plaso CSV. v1.1: Firefox, generic
CSV presets. Edge is Chromium, so this is three parsers, not five. Native
`.plaso` is v2.

**Consequences.** The canonical schema and query UX ship first; parsers are
additive. Firefox users wait one release.

**Reopen if.** A design partner requires Firefox for v1; it is a 4-day additive
source, not an architecture change.

---

## ADR-016 — Panic strategy

**Context.** `panic = "abort"` is smaller but kills autosave and gives the analyst
a WER dialog with no context. `catch_unwind` can contain a bad record.

**Decision.** `panic = "unwind"`; `catch_unwind` at the parser record loop and the
in-process parser boundary; panic hook writes a redacted crash record; second
panic aborts. Never `catch_unwind` across FFI.

**Consequences.** A malformed record becomes a typed issue, not a process death.
Parsers must be pure over owned state (no poisoned locks across a parse). Binary
size is slightly larger.

**Reopen if.** A dependency requires abort; isolate it in the worker, not the UI.

---

## ADR-017 — Bundled SQLite

**Context.** System SQLite differs across Windows/Linux; browser DBs need
read-only, defensive, extension-disabled access.

**Decision.** `rusqlite` with `bundled` and `limits`; copy DB + WAL + SHM to a
workspace temp dir; open `READ_ONLY`, `query_only`, `immutable=1`,
`SQLITE_DBCONFIG_DEFENSIVE`; disable extension loading; set a length limit.

**Consequences.** Identical engine on both OSes; ~20 s MSVC build cost. A locked
browser DB is copied, not opened in place.

**Reopen if.** A system SQLite feature is required; it is not.

---

## ADR-018 — CSV export safety

**Context.** A cell beginning with `=`, `+`, `-`, `@`, TAB, or CR executes as a
formula when opened in Excel — a real attack path from evidence to analyst.

**Decision.** Prefix such cells with `'` on export; strip control characters;
emit UTF-8 with `\n`; include a manifest. JSONL export is unaffected.

**Amendment (2026-12-06).** CSV cells also lose the bidirectional controls U+200E, U+200F, U+202A to U+202E and U+2066 to U+2069 (they reorder how a cell reads); JSONL keeps the raw value.

**Consequences.** Exported CSV is safe but not byte-identical to the source cell;
the manifest and JSONL preserve the raw value.

**Reopen if.** Never; this is a security invariant.

---

## ADR-019 — GPUI pin and upgrade policy

**Context.** GPUI's API moves with Zed snapshots; a caret range can silently pull
an incompatible `gpui-pre`.

**Decision.** `gpui-kit` and the `gpui-pre-*` family are exact-pinned; `Cargo.lock`
is committed; upgrades happen only at milestone boundaries in a dedicated PR with
the full matrix, the 5M-row spike, and a manual Windows smoke. Budget: 2 days per
upgrade, one per quarter.

**Consequences.** No surprise breakage; security fixes may wait for a milestone.
A CI check (`cargo tree`/lockfile assertion) fails if the pin drifts.

**Reopen if.** A critical GPUI bugfix is needed between milestones; cherry-pick the
rev and run the full gate.

---

## ADR-020 — Error model

**Context.** `anyhow` everywhere erases the typed parser errors the UI needs;
`thiserror` everywhere makes the app layer verbose.

**Decision.** `thiserror` enums in libraries; `anyhow` only in `nenrin-app` and
`nenrin-cli` for context. `RecordIssue` values for per-record failures.

**Consequences.** The UI can match on issue codes and show actionable messages;
the CLI can print a chain. More enum boilerplate in libraries.

**Reopen if.** Never.

---

## ADR-021 — Accessibility approach

**Context.** GPUI has AccessKit wiring but no mature grid/table semantics. A
forensic tool cannot claim full screen-reader support it does not have.

**Decision.** Use `gpui-kit`'s AccessKit roles/names/states; make every action
keyboard-reachable; provide "copy selection as text report"; support high
contrast; document the grid limitation. Test with Narrator/NVDA in M4.

**Consequences.** Usable without a mouse; not a fully accessible data grid in v1.
Honest documentation is part of the release.

**Reopen if.** Upstream adds grid semantics; adopt them and remove the caveat.

---

## ADR-022 — Windows packaging

**Context.** Analysts may not have admin rights or the VC++ redistributable;
SmartScreen punishes unsigned binaries.

**Decision.** `x86_64-pc-windows-msvc`, static CRT, GPUI's manifest (no second
manifest), icon/VERSIONINFO via `embed-resource`, portable zip + per-user Inno
Setup installer, PDB artifact, optional Azure Trusted Signing. No MSI in v1.

**Consequences.** No redistributable, no UAC, clean uninstall. MSI/SCCM is a
later enterprise ask.

**Reopen if.** A lab requires GPO/SCCM deployment; add a WiX 5 MSI.

---

## ADR-023 — Timezone display

**Context.** Analysts reason in local time; evidence is UTC; assuming a timezone
is a forensic error.

**Decision.** Default display UTC. A Local toggle applies the workstation
timezone as a display transform; the status bar and exports state which was used.
EVTX rows carry `tz_status=unknown`; Plaso offsets are preserved; DST ambiguity
is shown, not resolved.

**Consequences.** No silent timezone claims; exports are unambiguous. Users must
notice the toggle, so it is always visible in the status bar.

**Reopen if.** A case-level timezone override is requested; it becomes an explicit
case setting with a warning.

---

## ADR-024 — EVTX fixtures from Windows CI

**Context.** The `evtx` crate is read-only; vendored evidence samples have unclear
licensing and size.

**Decision.** Generate small EVTX fixtures on `windows-latest` with
`New-WinEvent`/`wevtutil`, commit them with a SHA-256 manifest, and refresh via a
bot PR. Above the binary layer, test with synthetic records through the `Source`
trait.

**Consequences.** Clean licensing and small fixtures; EVTX coverage is a thin
shell, not the whole parser test surface. Linux dev uses the committed fixtures.

**Reopen if.** A real-world sample is needed for a specific bug; verify its license
and record provenance per file.

---

## ADR-025 — v0.1 scope and workspace

**Context.** The brief asks for one source (EVTX), a virtualised timeline and
basic filtering, with everything else deferred. ADR-015 scoped v1 to three
sources and the architecture assumed eight crates (review: `09-review-and-v0.1-scope.md`, F1, F9).

**Decision.** v0.1 ships EVTX, an in-memory store, a virtualised timeline, basic
filters, and an inspector. The workspace is `nenrin-core` (model, time, hash,
EVTX parsing, store, filters; no GPUI) and `nenrin-app`. Core modules mirror the
future crates (`store`, `query`, `ingest`) so extraction is mechanical. All other
capabilities in `02-architecture.md` remain the target and are promoted one at
a time (09 §4).

**Consequences.** Roughly a quarter of the previously planned surface. A
development build, not for casework: parsing runs in-process until ADR-009's
worker exists. Re-ingest on every open until the `.nrn` file is promoted.

**Reopen if.** In-memory filtering misses the 5M budget in M1; then promote
roaring indexes (ADR-006) before anything else.

**Amendment (owner, 2026-12-05).** The workspace gains a third crate, `nenrin-parser`: a thin binary that depends only on `nenrin-core` (never GPUI) and is the worker of ADR-009. IPC framing and the host side live in `nenrin-core`, so both ends share one codec. Export (filtered CSV and JSONL with a manifest, NEN-027 C1 and C2) is promoted into the release round as a deliberate scope amendment (09 §4). The density histogram with brush, inspector pivots (exact field equality only) and one-column grouping with click-to-filter (R1b) are promoted into the same round. The statement above that parsing runs in-process until ADR-009's worker exists no longer holds: the worker ships with this round and the app never parses in-process.

---

## ADR-026 — Platforms

**Context.** The owner develops on Omarchy (Arch, Hyprland, Wayland) and ships to
Windows. The plan called Windows "the product" and Linux "development and CI",
listed Debian packages, and never tested Wayland.

**Decision.** Both platforms are first-class. `gpui-kit` already enables the
`wayland` and `x11` backends through `gpui-pre-platform`; M0 must prove a native
Wayland window on Hyprland (check that it is not running under XWayland,
including client-side decorations, fractional scaling and the GPU driver in
use). Windows CI stays a required gate. Document Arch packages next to the
Debian ones.

**Consequences.** Hyprland has no server-side decorations by default, so the
title bar must come from the toolkit. Two platform smoke checklists instead of
one.

**Reopen if.** GPUI cannot run natively on Wayland acceptably; then record the
XWayland fallback as a known limitation or invoke the ADR-001 egui path.

---

## ADR-027 — EVTX time semantics

**Context.** 02 §3.3 marked EVTX `tz_status = unknown` while stating `SystemTime`
is UTC. The UTC instant is exact; only the host's local zone is unknown.

**Decision.** EVTX events store `ts_utc_ns` from FILETIME, `ts_raw` as the
original 64-bit value, `tz_offset_min = 0`, and `tz_status = ok` with
`tz_basis = utc_by_format`. The host's local zone is optional case metadata
(entered by the analyst or read from a separate artefact later). It is never
inferred from the analysis machine and never applied unless the analyst enables
the Local display toggle, which states the zone used (ADR-023 otherwise
unchanged). `unknown` is reserved for events with no parseable timestamp.

**Consequences.** Sorting and filtering are exact; no event is mislabelled as
having an unknown instant. Sources with a stated non-zero offset (Plaso, later)
keep it in `tz_offset_min`.

**Reopen if.** A source stores local time without an offset; that source gets
`assumed_tz` or `unknown`, as in the original design.

---

## ADR-028 — Hashing and EVTX provenance locator

**Context.** The design used BLAKE3 for identity while tests asserted SHA-256.
Examiners report SHA-256. `evtx 0.15.1` exposes `event_record_id`, `timestamp`,
`recovered` and chunk iteration, not per-record byte offsets.

**Decision.** Each input is hashed with SHA-256 (streaming, before parsing),
re-hashed after ingest, and compared; size and mtime are recorded and compared
too. `source_id` is the first 16 bytes of the SHA-256. The EVTX locator is
`(chunk_index: u32, event_record_id: u64)`; raw XML is produced by re-parsing
that chunk. `blake3` and `xxhash-rust` are removed from v0.1. MD5 is not
computed unless requested.

**Consequences.** Hashes match what other tools and reports use. The locator is
honest about what the parser provides. Hashing reads each file twice at ingest
(page cache makes the second pass cheap on typical sizes).

**Reopen if.** Hashing dominates ingest time on multi-GB logs; then hash in the
same pass as parsing via a `Read` wrapper.

**Note.** Read-only access guarantees the tool does not write evidence. It does
not guarantee the filesystem leaves `atime` unchanged; analysts should work from
read-only mounts or write-blocked images. The tool states this in its
limitations text.

---

## ADR-029 — GPUI pin and fallbacks (amends ADR-001, ADR-019)

**Context.** `gpui-kit` and `gpui-pre` are published by one third-party account,
`gpui-pre` is a republished Zed snapshot, and both release weekly. An exact `=`
pin does not protect against yank or abandonment. The brief asks for a pinned
revision.

**Decision.** Primary: `gpui-kit = "=0.12.0"`. At each pin, run `cargo vendor`
for the GPUI family and keep the archive with its SHA-256 outside the repository
history (release artefact or local backup). Fallback order: (1) pinned Zed git
revision with our own table delegate, (2) egui over the same core. The core
crate's GPUI-free rule makes both real.

**Consequences.** A yanked crate cannot block a build. Upgrades stay at
milestone boundaries (ADR-019).

**Reopen if.** M0 shows `gpui-kit`'s `DataTable` missing the budget by more than 2×.

---

## ADR-030 — Licence

**Context.** Private project, no distribution planned. The earlier plan assumed
`MIT OR Apache-2.0`, which grants everyone rights the owner may want to keep.

**Decision.** Proprietary, all rights reserved. `license = "LicenseRef-Proprietary"`
and `publish = false` in `Cargo.toml`; a `LICENSE` file stating the terms. The
`cargo-deny` allowlist for dependencies stays (MIT, Apache-2.0, BSD, ISC,
Unicode-3.0, Zlib, OFL-1.1) and denies copyleft crates. Dependency notices are
collected in `NOTICE` and `THIRD_PARTY` before any binary leaves the owner's
machines.

**Consequences.** Nothing is granted to third parties. As sole copyright holder
the owner can relicense later (including to MIT or Apache-2.0) without consent
from others, provided no outside contributions are accepted without an
assignment or licence. The owner confirmed (2026-11-30) that the MSc is finished
and the project has no institutional or employer affiliation, so no third-party
ownership claim applies.

**Reopen if.** The project is published, contributed to by others, or an
institution claims rights.

---

## ADR-031 — Test corpus (supersedes ADR-024)

**Context.** No real EVTX data is available. ADR-024 assumed fixtures generated
on Windows CI, which gives clean licensing but little hostile or realistic
content and delays Linux-side development.

**Decision.** Use public samples (`09-review-and-v0.1-scope.md` §7): the
parser's own samples (MIT or Apache-2.0) as primary, mdecrevoisier's CC0 attack
set for realism, GPL-licensed sets only fetched and never committed. Fetch at
pinned commit SHAs with SHA-256 in `tests/samples.lock`. Commit only small files,
with attribution in `NOTICE`. Scale tests use replicated ingest and a seeded
synthetic generator. Windows-generated fixtures remain an option for gaps.

**Consequences.** Real corrupt and edge-case files from day one; a small repo;
per-file origin of the main set is undocumented, accepted for private use.
Tests needing a missing sample skip locally and fail in CI.

**Reopen if.** The project is distributed, or a sample's licence is found to
forbid use.

---

## Amendment (2026-11-30) — M0 audit

- **ADR-027, limitation.** `evtx 0.15.1` rejects a record whose header FILETIME lies beyond year 9999, so such a record is a counted skipped record, not an event with `ts_status=out_of_range`. `OutOfRange` is reachable only for years 2262 to 9999. Accepted for v0.1; revisit with an own header read.
- **ADR-029, dependency note.** `gpui-kit`'s `assets` feature pulls an HTTP and TLS stack (`hyper`, `rustls`, `ring`, `tokio`). Nenrin calls none of it, but it conflicts in spirit with the no-network rule. To test later whether the `assets` feature can be dropped; not measured.
- **Licence allowlist.** `0BSD` added to `deny.toml` (permissive; required by `enum-iterator` through `gpui-component`).
- **Sample lock.** CI runs `fetch-samples.sh --strict`; a `-` hash fails the job.

---

## ADR-032 — Meaning of the `user` field

**Context.** The first heuristic took `TargetUserName`, then `SubjectUserName`. For group-membership events (4728, 4732, 4756) `TargetUserName` is the group, so a filter `user = Administrators` would match membership changes, not logons (audit 1; golden snapshot provisional).

**Decision (owner, 2026-12-01).** `user` is the account that performed the action (the Subject), except for logon events (4624, 4625, 4634, 4647, 4648) where it is the account that logs on (the Target). For group changes the added member is shown in the message, not in `user`. The mapping is per event id, kept in one table in the core, with a test for each listed id derived from the Windows event definitions; ids not in the table fall back to the previous heuristic.

**Amendment (2026-12-06).** The distribution (security-disabled) group events 4744 to 4753 and 4760 to 4764 name the requester in `Subject*` and the group in `Target*`; `user` is the Subject, like 4727 to 4759. Source: Microsoft Learn, Audit Distribution Group Management and Audit Security Group Management.

**Consequences.** The `user` filter (slice U3) matches who acted. Examiners see the group member in the message. The mapping needs maintenance as sources and event ids grow.

**Reopen if.** Examiners need both actor and target as separate filterable fields; then add a second column instead of overloading `user`.

**Note (R1, audit 7 N1).** For 4648 (logon with explicit credentials) `user` is the Target, the account whose credentials were used, as decided above; the Subject, the account that used them, is in the message. The owner's decision stands; no behaviour changes.

---

## ADR-033 — Release debug information

**Context.** `debug = 1` in the release profile is required for symbolised crash reports (docs/03), but it made the binary 238 MB, of which 192 MB was debug information (measured with `objcopy`, lean pass).

**Decision (owner, 2026-12-03).** Keep `debug = 1` and add `split-debuginfo = "packed"` and `strip = "debuginfo"`. The shipped `nenrin` is 45.4 MB; the debug information is in `nenrin.dwp` (144.5 MB), archived beside each release for symbolisation (measured on `0d0cd73`).

**Consequences.** The 60 MB binary budget is met. A release must publish or archive the `.dwp` with the binary, or crash reports cannot be symbolised. Windows produces a `.pdb` instead; check it in the release workflow.

**Reopen if.** Symbolisation from the separate file fails in practice.
