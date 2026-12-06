# 02 — Architecture

> **v0.1 note.** This is the long-term target design. v0.1 implements only the
> EVTX path with an in-memory store in three crates (`09-review-and-v0.1-scope.md`,
> ADR-025): `nenrin-core`, the `nenrin-parser` worker and `nenrin-app`. Query DSL,
> roaring indexes, `.nrn`, Chromium and Plaso are deferred; the parser worker
> ships. Where this document says BLAKE3, read SHA-256 (ADR-028). Sections 4, 6.6,
> 7.3 to 7.8 and 11 carry a short "v0.1 as built" note where the code differs
> from the target; everything else here is target design only (no query engine,
> no `.nrn`, no tracing, no Chromium or Plaso source, no CLI).

This is the binding technical design. If code and this document disagree, either
the code changes or an ADR in `06-decisions.md` changes this document — not both
silently.

---

## 1. System overview

```
┌──────────────────────────────────────────────────────────────────────┐
│                          nenrin-app (GPUI)                           │
│  QueryBar ──┐   Histogram   TimelineTable (DataTable)   Inspector   │
│             │        │              │                       │        │
│         QueryState   │         TimelineDelegate ── RowCache  │        │
│             └────────┴──────────────┴───────────────────────┘        │
│                              CaseController                          │
└───────────────┬───────────────────────────────┬──────────────────────┘
                │ query (Arc<RowSet>)           │ spawn / progress
                ▼                               ▼
┌──────────────────────────────┐   ┌───────────────────────────────────┐
│        nenrin-query          │   │          nenrin-parser            │
│ lexer → AST → plan → bitmap  │   │  worker process, framed IPC       │
└──────────────┬───────────────┘   │  evtx / chromium / plaso          │
               │                   └───────────────┬───────────────────┘
               ▼                                   │ EventBatch
┌──────────────────────────────┐                   ▼
│        nenrin-store          │◀──────────  nenrin-ingest (normalise)
│ columns · arena · indexes    │                   │
│ .nrn mmap reader/writer      │                   ▼
└──────────────┬───────────────┘            nenrin-core (Event, time,
               │                            provenance, issues)
               ▼
        .nrn case file
```

**Hard rule:** `nenrin-core`, `nenrin-store`, `nenrin-query`, and `nenrin-ingest`
have **no GPUI dependency**. They are testable headlessly, on both operating
systems, without a GPU. GPUI churn is confined to `nenrin-app`.

---

## 2. Workspace layout

```
nenrin/
├── Cargo.toml                  # workspace, shared lints, profiles
├── rust-toolchain.toml         # channel = "1.100.1", edition 2024
├── .cargo/config.toml          # target flags, aliases (no linker override by default)
├── crates/
│   ├── core/                   # nenrin-core
│   ├── store/                  # nenrin-store
│   ├── query/                  # nenrin-query
│   ├── ingest/                 # nenrin-ingest
│   ├── parser/                 # nenrin-parser (worker binary)
│   ├── app/                    # nenrin-app (GPUI binary)
│   └── cli/                    # nenrin-cli (headless)
├── xtask/                      # fixture gen, packaging, bench orchestration
├── assets/
│   ├── fonts/                  # Inter, JetBrains Mono (OFL)
│   └── icons/
├── installer/nenrin.iss        # Inno Setup
├── tests/fixtures/             # generated + committed EVTX corpus
└── .github/workflows/
```

### Dependency rules

| Crate | May depend on | Must not depend on |
|-------|---------------|--------------------|
| `core` | std, serde, thiserror, jiff | gpui, rusqlite, evtx |
| `store` | core, memmap2, roaring, bytemuck | gpui, evtx |
| `query` | core, store, regex, memchr | gpui |
| `ingest` | core, evtx, csv, rusqlite | gpui, store (sink is a core trait) |
| `parser` | core, ingest | gpui |
| `app` | all of the above + gpui-kit | — |
| `cli` | core, store, query, ingest | gpui |
| `xtask` | dev-only | — |

The `ingest → store` edge is inverted through `core::EventSink`, so parsers never
know how events are stored. This is what lets the CLI, the worker, and tests
share one pipeline.

---

## 3. Canonical event model

### 3.1 Schema

One event is one row. All columns are struct-of-arrays in the store; this struct
is the logical view.

| Field | Type | Required | Notes |
|-------|------|----------|-------|
| `ts_utc_ns` | `i64` | yes* | Nanoseconds since Unix epoch, UTC. `i64::MIN` = unknown |
| `ts_precision` | `u8` | yes | 100ns, µs, ms, s, min, hour, day, unknown |
| `ts_status` | `u8` | yes | ok, out_of_range, assumed_tz, ambiguous_tz, unknown |
| `ts_raw` | text arena | no | Verbatim original timestamp string/integer |
| `tz_offset_min` | `i16` + validity | no | Only when the source states an offset |
| `source_kind` | `u8` | yes | evtx, chromium, firefox, plaso, csv |
| `source_ix` | `u16` | yes | Index into the case source table |
| `record_ordinal` | `u64` | yes | Record number, SQLite rowid, or CSV line |
| `record_offset` | `u64` | yes | Byte offset / chunk+record locator |
| `event_code` | `u32` interned | no | `"4624"`, `"chromium.visit"`, `"FILE"` |
| `provider` | `u32` interned | no | EVTX provider, Plaso source |
| `channel` | `u32` interned | no | Security, System, Sysmon, … |
| `host` | `u32` interned | no | |
| `user` | `u32` interned | no | |
| `domain` | `u32` interned | no | |
| `action` | `u32` interned | no | Normalised verb: logon, process_start, visit, … |
| `severity` | `u8` | yes | unknown/info/low/medium/high/critical |
| `src_ip` | `u32` interned | no | |
| `dst_ip` | `u32` interned | no | |
| `process` | `u32` interned | no | |
| `pid` | `u32` | no | 0 = unknown |
| `logon_type` | `u8` | no | 0 = unknown; 2/3/4/5/7/8/9/10/11 |
| `integrity` | `u8` | no | unknown/low/medium/high/system |
| `url` | arena ref | no | Browser history |
| `title` | arena ref | no | Browser history |
| `message` | arena ref | no | Rendered human-readable summary |
| `flags` | `u16` | yes | recovered, partial_parse, tz_assumed, duplicate, low_confidence |
| `ingest_run` | `u32` | yes | Monotonic per case |

\* Events with no parseable timestamp are still ingested with `ts_status=unknown`
and sort after all known timestamps. They are never silently dropped.

`arena ref` is `(offset: u32, len: u32)` into the case text arena. Empty is
`(0, 0)`. Text is UTF-8; lossy decoding sets `flags.lossy_encoding` (bit 5).

### 3.2 Why nanoseconds, and the range

- EVTX `FILETIME` is 100 ns since 1601. Nanoseconds preserve the exact tick.
- Chromium history is microseconds since 1601; Firefox is microseconds since the
  Unix epoch. Both convert exactly to ns.
- Plaso CSV is ISO-8601, often with an offset; parse to ns with `jiff`.

`i64` nanoseconds covers **1677-09-21 to 2262-04-11**. That covers every plausible
forensic timestamp. Out-of-range values (including the 1601 zero sentinel) are
**not** clamped silently: they get `ts_status=out_of_range` or `unknown`, a raw
value for display, and sort to the end. This is the compromise between the domain
requirement (microseconds are enough, but 100 ns ticks matter for ordering) and
the performance requirement (a fixed 8-byte sort key).

`f64` is banned for timestamps anywhere in the pipeline. Chromium's ~1.34×10¹⁶ µs
since 1601 exceeds `2^53`, so a JSON/JS round-trip loses seconds.

### 3.3 Timezone policy

- **Store UTC only.** There is no local-time column.
- EVTX `SystemTime` is FILETIME in UTC. The instant is exact: store
  `tz_offset_min = 0`, `tz_status = ok`, basis "UTC by format" (ADR-027). The
  host's *local* zone is a separate, optional case setting; never infer it from
  the analysis machine or the current registry key, and never apply it unless the
  analyst enables the Local display toggle. `unknown` is only for events with no
  parseable timestamp.
- Plaso rows may carry an ISO offset; preserve it in `tz_offset_min` and
  `tz_status=ok`. If the offset is absent, `unknown`.
- Browser timestamps are UTC; `tz_status=ok` with offset 0 only if the source
  schema guarantees it (it does).
- UI has a **UTC / Local** toggle. Local is a *display transform* using the
  workstation timezone; the status bar and every export state which was used.
- DST fall-back ambiguity is represented, not resolved: `tz_status=ambiguous_tz`
  and both candidate local times shown in the inspector.

### 3.4 Identity and provenance

```rust
pub struct Provenance {
    pub source_id: [u8; 16],   // first 16 bytes of the source file's SHA-256 (ADR-028)
    pub source_ix: u16,        // index into CaseSources
    pub ordinal: u64,          // record #, rowid, or line #
    pub offset: u64,           // byte offset or chunk/record locator
    pub ingest_run: u32,
    pub parser_version: u32,
    pub flags: EventFlags,
}
```

- `source_id` is content-addressed: renaming or copying evidence does not change
  identity. It is computed streaming at ingest, never from mtime alone.
- `event_uid = first 16 bytes of SHA-256(source_id ‖ ordinal)` is computed on demand for export
  and annotations. It is deterministic across re-ingest and machines.
- The locator is the forensic anchor: the inspector re-opens the source file and
  shows the exact record. For EVTX it is `(chunk_index, event_record_id)`, because
  `evtx 0.15.1` exposes record ids and chunk iteration but no per-record byte
  offset (ADR-028); confirm in the M0 EVTX spike. Offset-based locators apply to
  sources that have real offsets. The case file stores the source path and hash;
  if the file moved, the UI says "source unavailable" rather than pretending.
- Duplicate content across sources is **kept** and flagged, never collapsed.

### 3.5 Partial success

Parsing never returns "all or nothing". `SourceReport` carries:

```rust
pub struct SourceReport {
    pub source_id: [u8; 16],
    pub source_bytes: u64,        // size of the source file when it was opened
    pub records_ok: u64,
    pub records_skipped: u64,
    pub chunks_ok: u64,
    pub chunks_skipped: u64,
    pub chunks_empty: u64,        // all-zero chunk slots (wiped or never used)
    pub issues: Vec<RecordIssue>,   // capped, with counts by code
    pub issue_counts: BTreeMap<IssueCode, u64>,
    pub status: SourceStatus,       // Complete | Partial | Failed | Cancelled
}
```

`RecordIssue` is a value: severity (warn/skip-record/skip-chunk/fatal), code,
locator, and a short message. The UI shows "17 records failed" with a copyable
report; one bad chunk never discards a file.

---

## 4. Store

> **v0.1 as built (`crates/core/src/store.rs`, `filter.rs`).** The limits are `u32::MAX - 1` rows and a 4 GiB message arena, both reported as typed errors; there is no 64 KiB store-level message cap (the EVTX source cuts messages at 256 characters). The arena is one `String`. `event_code` is a plain `u32` column (`u32::MAX` is stored absent with a `PARTIAL_PARSE` flag), `level` is `u16`, and the time order is `sort_unstable` on `(is_unknown, ts, row_id)`, with unknown and out-of-range timestamps last. Filters scan the columns; there are no bitmap indexes. This section otherwise remains the long-term target.

### 4.1 Columnar layout

The store is struct-of-arrays. Fixed-width columns are contiguous `Vec<T>` (or
mmap slices) indexed by `row_id: u32`; variable text lives in one arena.

```
row_id: 0..n-1        insertion order, stable forever
ts:        [i64; n]           40 MB @ 5M
source_ix: [u16; n]           10 MB
severity:  [u8; n]             5 MB
flags:     [u16; n]           10 MB
...
event_code:[u32; n]           20 MB
host:      [u32; n]           20 MB
user:      [u32; n]           20 MB
message:   [(u32,u32); n]     40 MB + arena
order:     [u32; n]           20 MB (time sort permutation)
indexes:   roaring            30–60 MB
```

Estimated 5M-event footprint: **~0.9–1.1 GB** including a ~600 MB message arena.
The arena dominates; v1.1 introduces message templating (`template_id + args`)
for EVTX, which cuts it roughly in half. The hard cap is 2 GB; ingest refuses to
exceed it with a clear error rather than OOM-ing the analyst's laptop.

### 4.2 Strings

Two mechanisms, chosen by cardinality:

- **Interner** for categorical fields (host, user, provider, channel, event_code,
  action, IP, process). `FxHashMap<Box<str>, u32>` + `Vec<Box<str>>`, built once
  at ingest, serialized into the case file. `u32::MAX` = unknown.
- **Arena** for free text (message, URL, title, raw timestamp). One `Vec<u8>` with
  `(offset, len)` refs. No per-string allocation after ingest; no interning of
  near-unique values.

Interning makes facet bitmaps and exact-match filters O(1) lookups. The arena
makes text cheap to store and scan. Messages are capped at 64 KiB per record;
longer values are truncated with `flags.truncated` and the cap is reported.

### 4.3 Row ids, order, sorting

- `row_id` is insertion order and never changes. Indexes and annotations use it.
- The default display order is `order: Vec<u32>`, a permutation sorted by
  `(ts_utc_ns, row_id)`. It is built once at ingest with a radix sort.
- Other sorts (host, user, severity, event code) produce **new permutations**,
  cached (max 4) and invalidated when a filter changes the base set. Columns are
  never physically reordered: that would invalidate every index and cost a full
  column rewrite.
- Stable tie-break on `row_id` means equal timestamps have a deterministic order
  across runs and platforms.

### 4.4 Indexes

| Index | Structure | Purpose |
|-------|-----------|---------|
| Time | `order` + binary search | `time >= X and time < Y` → row-id range |
| Categorical | `Vec<RoaringBitmap>` per interned value | `host:WEB-01`, `event:4624`, `severity>=high` |
| Token | `FxHashMap<u32 token, RoaringBitmap>` | free-text `failed logon` |
| Facet counts | cached `(generation, facet) → Vec<(value, count)>` | sidebar counts |
| Sort orders | cached permutations | column sort |

Roaring is the right fit: 5M rows is 625 KB raw, compresses to 10–100 KB per
value, and AND/OR/NOT are SIMD-friendly. A 5M-bit intersection is ~1–3 ms.

Text tokenisation is lowercase, split on non-alphanumeric, minimum length 2,
with a stopword list only for the top ~50 English words. Substring queries fall
back to `memchr::memmem` over the **candidate set**, never a blind 5M-row scan.

### 4.5 Case file (`.nrn`)

A single file, memory-mapped read-only:

```
┌──────────────────────────────────────────────┐
│ Header (128 B)                                │
│  magic "NENRIN\0", format_version u16,        │
│  schema_version u16, flags u32,               │
│  section_count u32, section_table_off u64,    │
│  manifest_off/len, created_ns, tool_version   │
├──────────────────────────────────────────────┤
│ Section table: (id u32, off u64, len u64,     │
│                 crc32c u32, align u32) × N    │
├──────────────────────────────────────────────┤
│ COL_TS, COL_SOURCE, … (8-byte aligned)        │
│ INTERNER (length-prefixed UTF-8 table)        │
│ TEXT_ARENA                                    │
│ ORDER_TIME                                    │
│ INDEX_* (serialized roaring)                  │
│ MANIFEST_JSON (sources, hashes, parser info)  │
└──────────────────────────────────────────────┘
```

- Writer: ingest into memory in 256k-row segments, append sections to
  `case.nrn.tmp`, fsync, then atomically publish with `ReplaceFileW` on Windows
  and `rename` on Unix. A failed ingest never leaves a half-valid case.
- Reader: validate magic, version, section bounds, alignment, and CRC32C before
  casting. Any failure falls back to "re-ingest from sources", never a panic.
- `manifest.json` records source paths, BLAKE3 hashes, sizes, mtimes, parser
  versions, ingest time, and schema version. It is the provenance root.
- **Evidence is never mmapped.** Only the `.nrn` file we wrote is mapped. Evidence
  is read with `pread` into reusable buffers, so a truncated evidence file is an
  error, not SIGBUS/`EXCEPTION_IN_PAGE_ERROR`.
- Windows note: a mapping holds a file handle. Close the `Mmap` before renaming,
  deleting, or replacing the case file; the app's save flow does this explicitly.

### 4.6 Memory budget

| Component | 5M events |
|-----------|-----------|
| Fixed columns | ~350 MB |
| Text arena (messages/URLs) | ~600 MB |
| Interning table | ~30 MB |
| Time order | 20 MB |
| Roaring indexes | 30–60 MB |
| Query scratch (worst case) | 40 MB |
| Row cache (200 rows × 12 cols) | < 5 MB |
| **Total** | **~1.1 GB** |

The mmap reader means the OS can evict cold pages; RSS is not the same as file
size. The 8 GB-VM test is a release gate, not a nice-to-have.

---

## 5. Query

### 5.1 Language

A small, readable DSL. Every chip in the UI is literally text that could be
typed; the query string is the single source of truth.

```
event:4624 and host:WEB-01
user:alice and time >= 2026-11-30T02:00:00Z
severity >= high and not user:SYSTEM
message ~ "failed logon" and source:evtx
ip:10.0.0.0/8
time in last 1h
/ powershell|pwsh /i
```

Grammar (simplified):

```
query    := or
or       := and ("or" and)*
and      := not ("and" not)*
not      := ["not"] primary
primary  := "(" query ")" | predicate | free_term | regex
predicate:= field op value
field    := time|source|event|provider|channel|host|user|domain|
            severity|ip|process|pid|logon_type|message|url|tag
op       := ":"|"="|"!="|"~"|"^"|">"|"<"|">="|"<="
value    := quoted | bare | number | timestamp | duration | cidr
regex    := "/" … "/" ["i"]
```

Semantics:

- `:` is exact for interned fields, contains for text fields.
- `~` is contains; `^` is starts-with; `/…/` is regex (candidates only, capped).
- Bare terms search message + URL + title.
- `time in last 1h`, `time between A and B`, `time >= A` are first-class.
- `ip:10.0.0.0/8` uses CIDR matching on the interned IP index (v1: IPv4; v1.1:
  IPv6).
- Unknown field names are a parse error with a suggestion, not a silent free-text
  search.

### 5.2 AST and plan

```rust
pub enum Expr {
    And(Vec<Expr>),
    Or(Vec<Expr>),
    Not(Box<Expr>),
    Pred(Predicate),
    FreeText(String),
    Regex(RegexSpec),
}

pub enum RowSet {
    All,
    Range(Range<u32>),          // time order slice
    Bitmap(RoaringBitmap),
    Empty,
}
```

Planning rules:

1. Compile the AST to predicates with an estimated cardinality from index
   metadata (`bitmap.len()` or range length).
2. Evaluate AND operands in ascending cardinality; short-circuit on `Empty`.
3. Evaluate OR by union; if one operand is `All`, return `All`.
4. NOT is applied only to a materialised set, never pushed into a scan.
5. Range ∩ Bitmap uses `RoaringBitmap::range_cardinality` or a range-limited
   iterator, whichever is cheaper.
6. Free text: tokenise the term, AND token bitmaps; if no token matches, fall
   back to substring over the current candidate set.
7. Regex: compile once, scan candidates in parallel with rayon, check the
   cancellation flag every 64k rows.

### 5.3 Execution, cancellation, caching

- Queries run on a dedicated background executor, never the UI thread.
- Each query has a `generation: u64`. A newer keystroke increments it; the old
  query checks the flag and abandons. Results from a stale generation are dropped.
- Debounce text input at 150 ms (as built in v0.1, `crates/app/src/shell.rs`).
  Facet clicks and histogram brushes execute immediately (they are discrete).
- The last good `Arc<QueryResult>` stays visible at 60 % opacity until the new one
  lands (as built: `DIMMED_TABLE_OPACITY = 0.6`, `crates/app/src/theme.rs`). The
  table never blanks.
- `QueryResult` contains `Arc<RowSet>`, `Arc<Vec<u32>>` (active order), total
  count, per-facet counts, histogram buckets, and the plan for the "why is this
  slow" inspector.

### 5.4 Facets and histogram

- Facet counts: for each facet value, `filtered & value_bitmap` popcount. Only
  the top 200 values are counted; the rest are behind "show all". Cached per
  `(generation, facet)`.
- Histogram: 1024 buckets over the filtered time range. **v0.1 as built:**
  `Store::histogram` counts the buckets by binary search on the time-ordered
  known prefix (under 1 ms at 5M), `MAX_BUCKETS` is 4096, and the app asks for
  1024. `filter_with_histogram` builds the histogram of the filter *without* its
  time range, then narrows the result, so the strip always shows the whole
  distribution; the app caches that context scan, so a brush never rescans.
  Brushing writes the From and To fields of the filter bar.
- When the table is sorted by something other than time, the histogram shows a
  plain distribution with an explicit "density by time (unsorted)" label. It
  never lies about spatial correspondence.

### 5.5 Pagination

The UI asks for a page (e.g. rows 1,000–1,100). The store maps `row_ix` through
the active order and returns a `RowView` with pre-formatted `SharedString`s.
`TimelineDelegate::rows_count` is O(1) and `render_tr` is O(1); the DataTable
only asks for the visible range.

---

## 6. Ingestion

### 6.1 Pipeline

```
detect format ──> Source::open ──> next_batch ──> Normaliser ──> EventSink
      │                │                │              │             │
      │                │                │              │             └─ store builder
      │                │                │              └─ canonical Event + provenance
      │                │                └─ bounded batch (≤ 8 MiB)
      │                └─ SourceReport, progress, cancellation
      └─ magic bytes + extension + SQLite header probe
```

### 6.2 Traits

```rust
pub trait Source: Send {
    fn open(&mut self, ctx: &IngestCtx) -> Result<SourceMeta, SourceError>;
    fn next_batch(&mut self, max: usize, out: &mut Vec<RawRecord>)
        -> Result<BatchOutcome, SourceError>;
    fn report(&self) -> &SourceReport;
}

pub trait Normaliser {
    fn normalise(&self, raw: &RawRecord, out: &mut EventDraft)
        -> Result<(), RecordIssue>;
}

pub trait EventSink {
    fn accept(&mut self, batch: &[Event]) -> Result<(), SinkError>;
    fn flush(&mut self) -> Result<(), SinkError>;
}
```

`RawRecord` carries `source_id`, `ordinal`, `offset`, and a format-specific
payload (`EvtxRecord(&[u8])`, `CsvRow(ByteRecord)`, `SqlRow`). The normaliser is
stateless except for a per-source cache (date-format detection, template map).

### 6.3 EVTX

- Parse binary chunks (64 KiB) with `evtx 0.15`; never shell out to `evtx_dump`.
- Each chunk is independently validated: magic, first/last record number, record
  sizes. A corrupt chunk is skipped with a `RecordIssue`; scanning for record
  magic inside the chunk recovers what it can.
- Fields mapped: `EventID`, `Provider`, `Channel`, `Computer`, `EventRecordID`,
  `SystemTime`, `SubjectUserName`, `TargetUserName`, `LogonType`, `IpAddress`,
  `WorkstationName`, `IntegrityLevel`, `CommandLine`, `ParentProcessId`,
  `ProcessId`, `LogonId`, plus Sysmon/PowerShell fields when present.
- Raw XML is **not** stored per event. The inspector renders it on demand from
  the source file + record offset, using the same parser. This keeps the case
  file small and the provenance honest.
- Parallelism: chunks are independent. Parse up to 64 chunks in parallel with
  rayon, emit in ascending chunk order (bounded reorder buffer).

### 6.4 Chromium history

- Copy `History`, `History-wal`, and `History-journal` to a workspace temp dir
  **before** opening. A WAL-less copy loses the most recent activity.
- Open read-only with `rusqlite` (`bundled`), `PRAGMA query_only=1`,
  `SQLITE_DBCONFIG_DEFENSIVE`, `immutable=1` on our copy.
- `visits` is the source of truth, joined to `urls` and `visit_source`.
  `urls.last_visit_time` is denormalised and is not used for rows.
- Timestamps: microseconds since 1601-01-01 UTC → ns. Decode `transition`
  (core type + qualifiers) into an `action`; do not dump the integer.
- `visit_source` distinguishes synced/imported from local browsing; set a
  `low_confidence` flag for imported/synced rows.
- Firefox (`places.sqlite`) is v1.1; the same source trait with a different
  epoch and schema.

### 6.5 Plaso CSV

- `csv 1.4` with `ByteRecord`, BOM/UTF-16 detection, and hard field/record caps.
- Columns: `datetime`, `timestamp_desc`, `source`, `sourcetype`, `type`, `user`,
  `host`, `short`, `desc`, `filename`, `inode`, `notes`, `tag`, `format`.
- `datetime` is parsed with its offset preserved; `ts_raw` keeps the original.
- Plaso's super-timeline intentionally emits multiple rows per artifact (one per
  timestamp semantic). **Do not deduplicate.** Only an explicit user action may
  collapse exact `(source, inode, timestamp_desc, datetime)` matches.
- Unknown columns are preserved in the raw view, not discarded.

### 6.6 Parser worker

A separate process, `nenrin-parser`, spawned per source:

- Parent sends a length-prefixed `postcard` request (path, format, options,
  output nonce) over stdin; worker streams framed `EventBatch` / `Progress` /
  `Issue` / `Done` messages over stdout. Logs go to stderr.
- Parent validates the frame length before allocating (cap 16 MiB).
- Windows: assign the child to a Job Object with
  `JOB_OBJECT_LIMIT_PROCESS_MEMORY` (2 GiB), `JOB_OBJECT_LIMIT_ACTIVE_PROCESS=1`,
  `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`; call `SetDefaultDllDirectories` and
  `SetProcessMitigationPolicy` where available.
- Linux: `setrlimit(RLIMIT_AS)` and process-group kill.
- Cancellation = terminate the job/process. A crash marks the source
  `quarantined` with an exit code; the rest of the case continues.
- The worker is a **release blocker**, not an M1 feature. The `ParserHost` trait
  has an in-process implementation for early milestones; the UI process still
  uses `catch_unwind` + allocation caps until the worker lands.

> **v0.1 as built (`crates/core/src/ipc.rs`, `host/mod.rs`, `host/limits.rs`,
> `crates/parser/src/main.rs`).** The worker ships and the app never parses
> in-process (`ParserMode::Worker` for loads and for Raw XML).
> - Framing is hand-written, not `postcard`: magic `NENR`, version 1, a `u32`
>   little-endian length, a kind byte and the payload; `MAX_FRAME` is 16 MiB.
> - One worker serves one request (a source parse or one record's Raw XML) and
>   watches stdin for a later `Cancel`; closing the pipe ends it at once.
> - Linux: the worker lowers its own `RLIMIT_DATA` (not `RLIMIT_AS`, which would
>   count reserved address space) to 2 GiB and sets `no_new_privs` before it
>   reads input. Windows: the host puts the child in a Job Object with a
>   per-process memory limit and kill-on-close.
> - The host times out a worker that sends nothing for 60 s and one that sends
>   no `Hello` within 10 s; a cancel kills it after a 2 s grace.
> - A worker that dies leaves its source `Partial` with one counted issue; there
>   is no `quarantined` state and no in-process `ParserHost` in the shipped app.
> - Containment is crash and memory containment, not a sandbox: the worker keeps
>   the user's file and network rights.

### 6.7 Progress and cancellation

`IngestProgress { bytes_read, bytes_total, records, issues, rate, eta }` is
coalesced at 100 ms. The UI updates an `IngestStatus` entity at 10 Hz, never per
record. Cancellation is a `CancellationToken` checked at batch boundaries and
inside long scans; it is a clean `Cancelled` outcome, not a panic.

---

## 7. UI architecture

### 7.1 Dependency

```toml
gpui-kit = { version = "=0.12.0", features = ["component", "assets", "test-support"] }
```

`gpui-kit` re-exports GPUI (`gpui-pre = 0.3.15`), `gpui-base`, and
`gpui-component`, and pins the exact snapshot. We do **not** depend on the stale
`gpui 0.2.2` crate, and we do not copy Zed's unpublished table. If `gpui-kit`
disappears, the fallback is a pinned `gpui-pre` git rev plus a custom
`uniform_list` delegate; ADR-001 records the decision and the exit criteria.

### 7.2 View-model split

```
CaseController (Entity)
├── Arc<CaseFile>             mmap store
├── Arc<QueryResult>          last good result
├── QueryState (Entity)       text, AST, parse error, pending generation
├── Selection (plain Rust)    anchor, range, focused row
├── Layout (plain Rust)       facet width, inspector width, column widths
└── IngestStatus (Entity)     progress, issues, cancellation

TimelineDelegate (plain Rust, implements TableDelegate)
├── Arc<QueryResult>
├── RowCache                  pre-formatted visible page
└── theme + column config
```

Everything that can be tested without a GPU lives in plain Rust: query parsing,
selection math, scroll-to-time, column layout, filter chips. The GPUI layer is a
thin renderer plus action handlers.

### 7.3 Layout

```
┌──────────────────────────────────────────────────────────────┐
│ query bar (40 px)  [chips inline]              [saved ▾]     │
├──────────────────────────────────────────────────────────────┤
│ density histogram (72 px, time-aligned with table)           │
├──────────┬────────────────────────────────────┬──────────────┤
│ facets   │ timeline table                     │ inspector    │
│ 240 px   │ frozen: time | host | user | …     │ 380 px       │
│ (F9 rail)│                                    │ (F10)        │
├──────────┴────────────────────────────────────┴──────────────┤
│ 142,003 of 4,218,771 · filter 38 ms · 1.1 GB · UTC           │
└──────────────────────────────────────────────────────────────┘
```

The status bar always shows the same four numbers in the same order: filtered /
total, filter latency, memory, timezone mode. It is never hidden.

> **v0.1 as built (`crates/app/src/shell.rs`, `filterbar.rs`, `stripview.rs`,
> `pane.rs`).** There is no query bar and no facets rail: two filter rows sit
> above the table (message search, From, To, `Clear all`; then Level, Event ID,
> Channel, Provider, Computer, User). The histogram strip is 84 px high and
> sits between the filter rows and the table. The inspector is 380 px wide. The
> status bar adds the number of partial sources and an issues button when a
> load counted issues; memory reads `/proc/self/status` on Linux and shows a
> dash elsewhere.

### 7.4 TimelineDelegate

```rust
impl TableDelegate for TimelineDelegate {
    fn columns_count(&self, _: &App) -> usize { self.columns.len() }
    fn rows_count(&self, _: &App) -> usize { self.result.total as usize }
    fn column(&self, ix: usize, _: &App) -> Column { self.columns[ix].clone() }
    fn render_tr(&mut self, row_ix: usize, _: &mut Window, cx: &mut Context<TableState<Self>>)
        -> Stateful<Div> { self.row(row_ix, cx) }
    fn perform_sort(&mut self, col_ix: usize, sort: ColumnSort, _: &mut Window,
                    cx: &mut Context<TableState<Self>>) { /* update order */ }
}
```

- Fixed row height (24 px compact, 28 px comfortable). No variable-height rows,
  no inline expansion. Detail lives in the inspector. This is non-negotiable:
  variable heights break scroll-to-time and make 4M-row navigation lie.
- Frozen time column (`ColumnFixed::Left`), then host, user, source, event,
  severity, message (flex). Column widths are persisted per schema in the case
  settings.
- Selection: row and cell modes. Click, Ctrl+click, Shift+click range,
  Shift+↑/↓, Ctrl+A (filtered set, with a confirmation above 10k). Copy visible
  columns as TSV; copy selection as CSV/JSONL.
- Keyboard: `j/k`, `gg/G`, PgUp/PgDn, Home/End, `/` query, `Ctrl+F` find,
  `n/N` next/prev match, `t` scroll-to-time, `Esc` unwinds selection → query →
  pane, `F9` facets, `F10` inspector, `Ctrl+O` open, `Ctrl+E` export.
  **v0.1 as built** (`crates/app/src/main.rs`, `table.rs`, `stripview.rs`):
  `j`, `k`, `g g`, `shift-g` and `ctrl-c` in the table's key context; `ctrl-o`,
  `ctrl-e`, `ctrl-shift-t` (UTC/Local), `ctrl-shift-l` (theme) and `f10` on the
  window; `Escape` clears a brushed range while the strip has focus. There is
  no `F9`, no find, no scroll-to-time key and no multi-row selection.
- Hit-testing: one `on_mouse_down` per row; column is found by binary search over
  a precomputed `Vec<Pixels>` of column offsets. No per-cell handlers.
- `RowCache`: when the visible page changes, build 200 `RowRender` values with
  pre-formatted `SharedString`s (timestamp, severity glyph, truncated message).
  Reuse them across frames. Never `format!` in `render`.

### 7.5 Query bar

- A `gpui-component` text input (so IME works), plus a parse-status line.
- Autocomplete: field names, operators, and indexed values (hosts, users,
  sources, event codes) from the store. Values are fetched once per case.
- Chips are a rendered view of the AST. Clicking a facet appends a clause;
  removing a chip removes the clause. The text and the chips cannot diverge.
- Parse errors underline the token and show a suggestion; the last valid query
  stays active.
- Debounce 150 ms (as built); show the old result at 60 % opacity while pending.

### 7.6 Histogram

- `canvas` painting 1024 quads, stacked by severity using Okabe–Ito colours and
  glyphs. No per-bar `div`.
- Brush drag emits `time between …`; double-click clears the time clause.
- Viewport bracket overlay shows where the table currently sits. Clicking outside
  the brush recentres.
- When sorted non-chronologically, the label changes to "density by time
  (unsorted)" and brushing still filters by time (it does not pretend to be a
  scrollbar).

> **v0.1 as built (`crates/app/src/strip.rs`, `stripview.rs`).** One plain bar
> per bucket (no severity stacking, no viewport bracket). A drag or a click
> selects the buckets between its ends and writes From and To; `Clear range`
> and `Escape` (with the strip focused) clear them. Under the bars a line names
> the hovered bucket or the brushed range, and rows without a usable time are
> counted in words. The strip is not pixel-aligned with the table; the Time
> column is the only sort.

### 7.7 Inspector

Three tabs, not stacked accordions:

1. **Fields** — normalised, typed, per-field copy.
2. **Raw** — EVTX XML / CSV row / SQLite row, collapsible, in-pane search.
3. **Provenance** — source path, hash, record offset, parser version, ingest run,
   flags, event UID.

Context actions build filters, with the resulting count shown on hover before
commit: `±5 min`, `+ same host`, `+ same user`, `− this source`. This is the
feature that makes the tool credible in a report.

> **v0.1 as built (`crates/app/src/pane.rs`, `inspector.rs`, `pivots.rs`,
> `groups.rs`).** Four tabs: Fields, Provenance, Raw XML and Groups. Fields shows
> the UTC instant, the local instant when the toggle is on, the raw FILETIME in
> decimal and hex, the time status in words, the level word and shape, event ID,
> provider, channel, computer, user, domain, message and flags; the text fields
> carry a `Copy` button. Provenance shows the source file, its index, the locator
> (`chunk N, chunk record M`), the row id, and the size, modified time and
> SHA-256 recorded at ingest. Raw XML is re-read by the worker from the one
> chunk; when the file moved or changed the pane offers `Choose file…` and
> `Verify hash`. The four pivots are `Same computer`, `Same user`, `Same
> provider and event ID` and `Within 5 minutes`; a pivot that cannot be built
> stays visible, disabled, with its reason in words, and none shows a count
> before commit. The Groups tab counts the shown rows by Level, Event ID,
> Channel, Provider, Computer or User (top 50, then `Other` and `Without a
> value`); a click adds the value to the filter bar and a second click removes
> it.

### 7.8 Theming, fonts, DPI, IME, accessibility

- **Themes:** dark (default), light, high contrast. Severity is shape + text, not
  hue alone: critical ◆, high ▲, medium ●, low ○, info ·. Source uses a 3 px
  stripe and a token, never a full-row background.
- **Fonts:** bundle Inter (UI) and JetBrains Mono (timestamps/messages) under
  OFL; load with `cx.text_system().add_fonts`. This makes Windows/Linux metrics
  predictable and screenshot tests meaningful. Add CJK/Arabic fallbacks.
- **DPI:** all layout in logical `Pixels`; test 100/125/150/200%; bump a
  `scale_generation` on scale change to invalidate the row cache and shaped-line
  cache.
- **IME:** use `gpui-component`'s text input, which implements
  `EntityInputHandler`. Never hand-roll key handling for the query bar. Test with
  a Japanese IME on Windows in M2.
- **Accessibility:** `gpui-kit` wires AccessKit roles/names/states; set an
  accessible name on the table and expose the filter bar and inspector fully.
  Grid cell semantics are still limited upstream — we ship keyboard-complete
  operation, a "copy selection as text report" action, and a documented
  limitation. We do not claim full screen-reader grid support in v1.

> **v0.1 as built.** Two themes, dark (default) and light, switched with
> `Ctrl+Shift+L` or the title-bar button; there is no high-contrast theme. The
> histogram strip carries an `aria_label` with its range and event count; no
> other accessibility work was done.

### 7.9 Empty, loading, and error states

- First 60 seconds: header pre-pass ("4.2M events · 11 EVTX · 3.1 GB"), then a
  non-modal ingest strip with bytes, ETA, per-file rows, Cancel. Parse failures
  are a collapsible "17 records failed" panel, never a modal.
- Empty result: "0 of 4.2M — remove `user:svc_backup`?" with a one-click chip
  removal.
- Missing source: "source file moved — raw view unavailable", with the hash and
  expected path.
- Corrupt case: "case file is damaged — re-ingest from sources", with the
  manifest and source list.

---

## 8. Threading and async model

| Thread/process | Owns | Rules |
|----------------|------|-------|
| UI (GPUI main) | Entities, render, input | Never blocks on I/O, parsing, or queries |
| Query executor | `CaseFile` read access, `RowSet` | One query at a time; generation cancellation |
| Ingest coordinator | Store builder, progress | Streams batches; writes `.nrn.tmp` |
| Parser worker(s) | Source parsing | Separate process; memory-capped; killable |
| Logger | tracing subscriber | Non-blocking, rotating file |

GPUI specifics:

- `cx.background_spawn` for CPU/IO work returning `Send` futures.
- `cx.spawn` only when `AsyncApp`/entity updates are needed.
- A dropped `Task` cancels the work; the query debounce uses this instead of a
  timer service.
- Progress updates are coalesced at 10 Hz; row/filter updates at most once per
  frame.

---

## 9. Error model

- `thiserror` enums per crate: `SourceError`, `StoreError`, `QueryError`,
  `IngestError`.
- `anyhow` only at the `nenrin-app` / `nenrin-cli` boundary, where context is
  added for the user.
- No `unwrap`/`expect`/panics in parser or store hot paths; `#![deny(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]` on those crates.
- Panics are contained at the parser worker's record loop and at the in-process
  parser boundary with `catch_unwind`. `panic = "unwind"` is required (see
  ADR-016); `catch_unwind` is never used across FFI.
- A panic hook writes a redacted crash record before unwinding; a second panic
  aborts to avoid re-entrancy.

---

## 10. Observability

- `tracing` spans: `ingest.source`, `ingest.normalise`, `store.write`,
  `query.plan`, `query.execute`, `query.facet`, `render.frame`,
  `rowcache.build`.
- Slow spans (> 8 ms render, > 50 ms query) are logged with counts, never with
  record contents.
- Logs: JSON lines, rotating 10 MiB × 5, under
  `%LOCALAPPDATA%\Nenrin\logs` (Windows) or `$XDG_STATE_HOME/nenrin/logs`
  (Linux). Never `%TEMP%` (often roamed).
- Diagnostics bundle (explicit user action): version/commit, OS build, GPU
  adapter, crate list, log tail, per-source ingest stats, and **no** paths,
  usernames, SIDs, hostnames, or record contents. A golden-file test asserts the
  redaction.

---

## 11. Security architecture

The full threat model and checklist live in `07-debate.md` (Agent 9). The
architectural commitments are:

1. Evidence is opened read-only; hashes and mtimes are captured before and after
   ingest, and a test asserts they are unchanged.
2. The UI process never parses untrusted bytes; the worker does, under a memory
   cap and a job object.
3. No `mmap` of evidence; only `pread` into bounded buffers.
4. Every attacker-controlled length is checked with `checked_*`/`try_reserve`
   before allocation; per-field (1 MiB), per-record, per-file (8 GiB), and global
   (50M rows) caps.
5. SQLite is bundled, read-only, defensive, extension-disabled, and opened on a
   copy that includes WAL/SHM.
6. CSV export prefixes `= + - @ TAB CR` cells to prevent formula injection.
7. No network capability, no telemetry, no auto-update in v1. **v0.1 as
   built:** `deny.toml` has no ban list for HTTP or TLS crates; `gpui-kit`'s
   `assets` feature pulls `hyper`, `rustls`, `ring` and `tokio` into the graph
   (ADR-029 dependency note), and Nenrin calls none of it.
8. `#![deny(unsafe_code)]` in first-party crates; the only exception is a small
   `nenrin-platform` Windows module with documented `SAFETY` comments. **v0.1 as
   built:** the exception is `crates/core/src/host/limits.rs`, module `job`,
   `#[cfg(windows)]` (ADR-009).
9. Reproducible release builds (`--locked`, `SOURCE_DATE_EPOCH`, path remapping),
   SBOM, and build provenance attestation.

---

## 12. Performance model

| Path | Budget | Measurement |
|------|--------|-------------|
| Ingest EVTX, 8 threads | > 50 MB/s | `spike/evtx`, criterion |
| Normalise + store append | > 200k events/s | iai-callgrind |
| Query: one facet, 5M | < 10 ms | criterion + UI status bar |
| Query: boolean + time, 5M | < 30 ms | criterion |
| Free text, 5M | < 80 ms | criterion |
| Facet counts | < 20 ms | criterion |
| Histogram | < 20 ms | criterion |
| Row page build (200 rows) | < 2 ms | criterion |
| Render frame | < 8 ms p95 | GPUI profiler |
| Open cached 5M case | < 1 s | E2E |

Rules that protect the budget:

- No allocation in `render_tr`; `RowCache` holds `SharedString`s.
- No `format!` per frame; timestamps are formatted once per page.
- No per-cell event handlers; one row handler + binary search.
- No physical column reorder; sort permutations only.
- No blind text scans; candidates only.
- No unbounded channels; backpressure everywhere.
- No `Vec<Event>`; struct-of-arrays only.

---

## 13. Extensibility

- **New source:** implement `Source` + `Normaliser`, register in the format
  detector, add golden fixtures. No store or UI change.
- **New field:** add a column + interner/arena ref + optional index; bump schema
  version; migrate or re-ingest.
- **New query operator:** lexer → AST → planner → tests; the UI gets it for free.
- **Annotations (v1.1):** a sidecar `annotations.jsonl` keyed by `event_uid`,
  append-only, never mutating the case file. Bookmarks and tags survive
  re-ingest because the UID is deterministic.
- **Plugins:** not in v1. The crate boundaries are the extension points; a
  stable plugin ABI is a v2 decision.

---

## 14. Source tree (target)

```
crates/core/src/
  lib.rs  event.rs  time.rs  ids.rs  provenance.rs  issue.rs  schema.rs
crates/store/src/
  lib.rs  column.rs  builder.rs  reader.rs  format.rs  index.rs  rowcache.rs
crates/query/src/
  lib.rs  lexer.rs  ast.rs  parser.rs  plan.rs  exec.rs  facet.rs  hist.rs
crates/ingest/src/
  lib.rs  source.rs  detect.rs  evtx.rs  chromium.rs  plaso.rs  normalise.rs
crates/parser/src/
  main.rs  protocol.rs
crates/app/src/
  main.rs  app.rs  controller.rs  delegate.rs  timeline.rs  histogram.rs
  inspector.rs  querybar.rs  facets.rs  theme.rs  actions.rs  platform_win.rs
crates/cli/src/
  main.rs  cmd_ingest.rs  cmd_query.rs  cmd_export.rs  cmd_inspect.rs
```

Each module has a corresponding test module or `tests/` file; the mapping is in
`04-testing.md`.
