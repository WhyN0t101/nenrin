# 04 — Testing

The test budget follows risk, not symmetry. The two risky areas are **untrusted
binary parsers** and the **query/render path over millions of rows**. Everything
else — theme tokens, window chrome, installer text — gets smoke coverage, not a
suite.

Target shape: ~600 unit tests, ~40 property tests, ~100 snapshots, ~60
integration tests, ~20 headless UI tests, ~25 benchmarks, 6 fuzz targets. PR
suite under 20 minutes on a warm cache.

> **v0.1 as built (2026-12-06).** This document is the target test strategy.
> What exists: unit tests beside the code in `nenrin-core`, `nenrin-parser` and
> `nenrin-app`; integration tests in `crates/core/tests/` (`evtx_golden`,
> `evtx_hostile`, `evtx_out_of_range`, `evtx_throughput`, `store_filter`,
> `store_scale`, `load`, `raw_xml`, `export`, `histogram_group_pivot`) and
> `crates/parser/tests/`; `insta` snapshots for the golden EVTX output;
> `proptest` for the time conversion; `#[ignore]`d measurement tests instead of
> `criterion`. Not built: headless UI tests (the app has no `test-support`
> feature and no draw tests), fuzz targets, `iai-callgrind`, `dhat`, coverage
> gates, `cargo-nextest`, `docs/flaky.md`. CI runs `cargo test --workspace
> --locked` on Ubuntu and Windows and `cargo fmt` and `cargo clippy` on Ubuntu.
> The manual Windows checklist is `docs/windows-run-checklist.md`.

---

## 1. Principles

1. **No GPU required for the PR gate.** Core, store, query, ingest, CLI, and
   headless UI tests run on a stock `windows-latest` runner with no display.
2. **The same assertions run on Linux and Windows**, except where the platform
   is the thing under test (installer, DPI, PE resources).
3. **Golden files are contracts.** A parser change that alters a golden event
   requires an explicit review; it is never auto-accepted.
4. **Every bug gets a regression test before the fix.** Especially fuzz crashes.
5. **Performance is tested semantically and with instruction counts**, not with
   wall-clock on shared runners.

---

## 2. Layers

### 2.1 Unit tests

Live beside the code (`#[cfg(test)] mod tests`) in `core`, `store`, `query`,
`ingest`, and the plain-Rust parts of `app`.

| Area | Examples |
|------|----------|
| Time | FILETIME/WebKit/Unix conversions, 100 ns preservation, 1601 sentinel → unknown, out-of-range → flagged, DST ambiguity represented |
| IDs | SHA-256 source ID stable across rename (ADR-028); event UID deterministic across re-ingest |
| Interning | dedup, unknown sentinel, serialization round-trip |
| Store | column append, sort permutation stability, index build, section CRC validation |
| Query lexer/parser | precedence, quoting, escapes, aliases, CIDR, bad input errors with spans |
| Query eval | AND/OR/NOT against a naive scan oracle; range ∩ bitmap; facet counts |
| Normalisers | EVTX field mapping, Chromium transition decode, Plaso multi-row preservation |
| Row cache | page rebuild on scroll, `SharedString` reuse, truncation at grapheme boundary |
| Selection | anchor/range math, Ctrl+A filtered count, shift-extend across pages |

Unit tests must be pure: no `Local::now()`, no network, no real user profile.

### 2.2 Property tests (`proptest`)

The highest-value layer for parsers and query semantics.

| Property | Invariant |
|----------|-----------|
| `parse(bytes)` never panics | Arbitrary `Vec<u8>` into every parser; returns `Err`/issues |
| Query round-trip | `parse(format(ast)) == ast` for generated ASTs |
| Query eval oracle | Bitmap plan == naive row scan for random predicates and data |
| Sort stability | Shuffling input yields identical `(ts, row_id)` order |
| Normalise idempotent | Re-normalising a record yields the same event |
| Merge sorted streams | Output sorted and total; no duplicates/losses |
| Path sanitisation | `..`, absolute, drive letters, `CON`, ADS all stay under workspace |
| CSV export safety | Every dangerous leading char is prefixed |
| Time conversion | Round-trip ns ↔ source units within declared precision |

Local config: 256 cases. Nightly: `PROPTEST_CASES=1024`. Commit
`proptest-regressions/`.

### 2.3 Snapshot tests (`insta`)

Text contracts, not pixels:

- Canonical event → NDJSON (golden fixtures).
- Query AST → plan dump (`EXPLAIN`-style) for representative queries.
- Parser error messages and issue codes.
- CSV/JSONL export bytes (with volatile paths filtered).
- Diagnostics bundle file list and redaction (asserts no `C:\Users\`, SIDs,
  hostnames, record contents).
- CLI `--help` and error output.

`insta` settings filter absolute paths and normalize `\` → `/` and CRLF → LF.
Review with `cargo insta review`; CI fails on unreviewed snapshots.

### 2.4 Integration tests

`tests/` per crate, plus a top-level `tests/e2e.rs`:

```
fixture file → detect → ingest → .nrn → query → exact ordered rows
```

One test per fixture × one per query class. Assert on ordered `Vec<Row>` and on
the query plan containing the expected index (guards index regressions). Run the
same fixtures on Linux and Windows.

Key scenarios:

- EVTX with a corrupt chunk: partial success, recovered rows, issue report.
- Chromium `History` + `-wal`: latest visits present; locked DB copied first.
- Plaso CSV with multiple rows per artifact: no dedup; all rows preserved.
- Re-ingest same source: stable UIDs, duplicate flagged, no duplicate rows.
- Case reopen via mmap: identical query results to the fresh ingest.
- Export: manifest contains filters, versions, source hashes, timezone.
- Evidence unchanged: SHA-256 and mtime identical before/after ingest.

### 2.5 Headless UI tests

`gpui-kit`'s `test-support` feature provides GPUI's deterministic test harness
and Kit UI helpers. We use:

- `#[gpui::test]` + `TestAppContext` with `cx.run_until_parked()`.
- `simulate_keystrokes`, `simulate_click`, `dispatch_action`.
- Entity/window inspection via `cx.update`.

Assertions are behavioural, not pixel-based:

- Typing in the query bar updates `QueryState`, debounces, and issues exactly one
  query; stale generations are dropped.
- `Ctrl+F` focuses search; `/` focuses the query bar; `Esc` unwinds focus.
- `j/k`, PgUp/PgDn, Home/End move selection and request the right row range.
- Clicking a facet appends a chip and the query text contains the same clause.
- Removing a chip removes the clause; the AST and text never diverge.
- Sorting by host updates the delegate order and keeps selection on the same
  event UID.
- Inspector tabs switch and render fields/provenance for the selected row.
- Empty result shows the culprit chip and a one-click removal.

The delegate and view-model are plain Rust, so most interaction logic is tested
without GPUI at all (~40 unit tests). The ~20 headless UI tests cover the wiring.

### 2.6 Rendering tests (non-blocking)

`gpui-kit`'s `rendering` test needs a real renderer (Metal on macOS, WGPU on
Linux). Windows CI has no GPU; **do not gate PRs on it**. Options:

- Linux nightly with `mesa-vulkan-drivers` + lavapipe, `--test rendering`.
- Windows-only screenshot harness behind `--screenshot <path>`: launch the app,
  render a fixed case at a fixed size/theme, save PNG, compare per-OS baselines
  with a tolerance. Non-blocking, reviewed manually.
- Never compare Linux and Windows screenshots: font rasterisation differs.

### 2.7 Manual Windows smoke checklist

**v0.1 as built:** the checklist that exists is `docs/windows-run-checklist.md`
(18 steps: download, hash check, launch, load, filter, inspector, Raw XML,
export, light theme, kill the worker mid-load, reload, close during load, Job
Object checks, and what to record). It has not been run. The list below is the
target checklist for a v1 with an installer.

Run before every release on a clean Windows 11 VM (no Rust, no VC redist):

1. Installer installs per-user, launches, uninstalls cleanly.
2. Open a 1M-event case; filter; scroll; sort; export.
3. 150% and 200% DPI; move window between monitors with different scaling.
4. Japanese IME composition in the query bar; commit, cancel, and paste.
5. RDP session / WARP: launch with and without `--safe-mode`.
6. CJK and emoji host/user names render (no tofu).
7. A 300-character path and a UNC evidence path produce clear behaviour.
8. High-contrast mode is readable; keyboard-only task works.
9. Kill the parser worker mid-ingest: UI survives, source marked partial.
10. Diagnostics bundle contains no paths, usernames, or record contents.

---

## 3. Cross-platform determinism

| Hazard | Rule |
|--------|------|
| Line endings | `.gitattributes`: `* text=auto eol=lf`; `*.evtx binary`, `*.nrn binary`; snapshots normalize CRLF |
| Paths | Normalize separators at boundaries; canonicalise without `\\?\` prefixes on Windows; never snapshot `\\?\`; test spaces/non-ASCII |
| Case sensitivity | Treat Windows paths case-insensitively for identity; test `Report.csv` vs `report.csv` |
| Locale | CI sets `TZ=UTC`, `LC_ALL=C.UTF-8`; no locale-dependent formatting in core |
| Time | UTC only in tests; ban `Local::now()` in non-UI code via clippy `disallowed-methods` |
| SQLite | `rusqlite` `bundled`; test `sqlite3_libversion()` equals a constant |
| Ordering | Explicit `ORDER BY`; sort input paths; never iterate a `HashMap` into output |
| Floats | Never snapshot `f64` with `{}`; format fixed precision or use `ryu` |
| Fonts | Bundle Inter/JetBrains Mono; screenshots are per-OS only |
| Newlines in CSV | Emit `\n` only; assert exact bytes in golden export |
| File permissions | Windows ACLs vs Unix modes: tests assert readability, not mode bits |

`TZ=UTC` on Windows is honoured by `jiff` when `TZ` is set; add one test that
asserts `jiff::Zoned::now().offset()` is UTC under the CI env, so a future
regression is caught.

---

## 4. Test data

### 4.1 Generated, not committed (most fixtures)

`xtask fixtures` (and a `tests/fixtures/gen.rs` helper) produces deterministic
data from a fixed `ChaCha8Rng` seed into `target/fixtures`:

- Plaso CSV: normal, missing columns, quoted newlines, invalid UTF-8, 10 MiB
  field, unclosed quote, duplicate timestamp semantics.
- Chromium/Firefox SQLite: built with `rusqlite` from the documented schema;
  includes WAL, deleted rows, imported/synced `visit_source`.
- Synthetic event store: 100k for integration, 5M for perf/memory (nightly).
- Query corpus: 10k generated ASTs + 10k malformed strings.

Generated fixtures are byte-identical on Linux and Windows (LF, UTF-8, no BOM).

### 4.2 Committed binaries (small, licensed)

> **Superseded by ADR-031.** EVTX fixtures come from public samples fetched at pinned
> commits and verified against `tests/samples.lock`; see `09-review-and-v0.1-scope.md` §7.
> Only small files are committed. Windows-generated fixtures remain an option for gaps.

Only where writing a generator is disproportionate:

- EVTX: ~10 files, each < 100 KiB, total < 2 MiB, in `tests/fixtures/evtx/`,
  with `MANIFEST.toml` (SHA-256, provenance, license).
- Generated on `windows-latest` by `scripts/gen_evtx.ps1` (`New-WinEvent` /
  `wevtutil epl`), uploaded as an artifact and refreshed by a bot PR. Self-
  generated means clean licensing.
- If a public sample is used, its license is verified and recorded per file;
  ambiguous sources are rejected.

### 4.3 Golden format

```
# golden v1 source=evtx parser=evtx-0.15.1
{"ts_utc_ns":...,"source":"evtx","event_code":"4624",...}
{"ts_utc_ns":...,...}
```

One canonical event per line, sorted by `(ts, ordinal)`, volatile fields
(absolute paths, ingest run, machine-specific IDs) masked. Diffed with `insta`.
A parser bump that changes a golden line requires a reviewed explanation in the
PR.

---

## 5. Test matrix

| Suite | Linux PR | Windows PR | Nightly | Release |
|-------|----------|------------|---------|---------|
| fmt + clippy | yes | no (nightly) | yes | yes |
| Unit | yes | yes | yes | yes |
| Property (256) | yes | yes | 1024 | yes |
| Snapshots | yes | yes | yes | yes |
| Integration | yes | yes | yes | yes |
| Headless UI | yes | yes | yes | yes |
| Rendering | no | no | Linux | manual |
| Fuzz | no | corpus replay | 300 s/target | 24 h |
| iai-callgrind | yes (hot paths) | no | yes | yes |
| Criterion | no | no | trend | trend |
| Coverage | yes | yes | yes | yes |
| Installer | no | `main`/tag | canary | clean VM |
| DPI/IME/RDP | no | manual | no | manual |

`cargo nextest` profiles:

```toml
[profile.ci]
retries = 0
slow-timeout = { period = "60s", terminate-after = 3 }
fail-fast = false

[profile.quarantine]
retries = 1
```

Only tests listed in `docs/flaky.md` may use the quarantine profile.

---

## 6. Performance testing

### 6.1 Deterministic gate: `iai-callgrind` (Linux)

Instruction counts and cache misses are stable across machines. Baselines live in
`benchmarks/iai/`. Gate PRs at **+5% instructions** on:

- `ingest::normalise_evtx_record`
- `store::append_batch`
- `store::build_time_order`
- `query::eval_intersection`
- `query::token_lookup`
- `rowcache::build_page`
- `format::timestamp`

Run with `cargo bench --bench iai` on Linux; skip on Windows (Valgrind absent).

### 6.2 Trend: `criterion` (nightly)

Wall-clock on shared runners is ±20–30% noisy. Run nightly, save baselines, and
alert at >2× median-of-5. Never fail a PR on wall-clock. Use
`criterion --sample-size 20` for expensive 5M-row benches.

### 6.3 Semantic performance tests (PR)

Cheap, deterministic, and they catch the real regressions:

- Ingest 100k synthetic events; assert < 5 s and memory < 200 MB.
- Query `event:4624 and host:WEB-01`; assert the plan uses the time order or the
  event bitmap and scans < 200k rows.
- Free-text query; assert the token index is used, not a full scan.
- Row page build; assert < 2 ms for 200 rows.
- Facet counts; assert < 20 ms.

### 6.4 Memory

`dhat` in a `#[ignore]` 5M-event test (nightly and local): assert peak heap
< 1.5 GB and no leak after drop. Run the same binary on an 8 GB Windows VM
before release; watch for paging, not just allocation success.

### 6.5 Frame timing

GPUI's `profiler` feature records frame histograms. A `--bench` mode
scrolls a 5M-row case for 10 seconds and reports p50/p95/p99. Run on a real
Windows machine (or VM with WARP) at 1080p and 150% DPI; the gate is p95 < 16 ms,
with a hard fail at 33 ms. This is a release check, not a CI gate.

**v0.1 as built:** the flag is `--bench` (`crates/app/src/bench.rs`): it waits
for the loaded table, scrolls 1,200 frames after 60 warm-up frames, prints
nearest-rank frame percentiles and, on Linux, the current and peak RSS, and can
write the report to a file with `--out`. With files it also prints the load time
and the time from the finished load to the first table frame.

---

## 7. Fuzzing

Targets (`fuzz/fuzz_targets/`):

| Target | Asserts |
|--------|---------|
| `evtx_chunk` | No panic; bounded allocation; partial recovery |
| `evtx_record` | Field decoding, binxml depth cap |
| `csv_record` | Field/record caps, invalid UTF-8, quoting |
| `sqlite_header` | Page size, cell count, malformed schema |
| `filetime` | i128→i64 conversion, out-of-range flag |
| `query_parse` | No panic; round-trip on success |
| `path_sanitize` | Traversal/ADS/reserved names stay contained |

- `cargo-fuzz` on nightly Linux; ASAN is the default.
- PR: corpus replay only (fast). Nightly: 300 s per target, `-rss_limit_mb=2048`.
  Weekly: 3600 s per target.
- Corpus committed under `fuzz/corpus/<target>/`, seeded from fixtures.
- Every crash becomes a test in `tests/regressions/` before the fix merges.
- Windows: replay the crash corpus as normal tests (no libFuzzer), so a
  Windows-only panic is still caught.

---

## 8. Coverage, flakiness, naming

### Coverage

- `cargo llvm-cov --workspace --lcov` on Linux **and** Windows.
- Gate **diff coverage ≥ 80%**; report total as a trend, not a gate.
- Exclude GPUI render modules and generated code; they are covered by the
  headless UI layer and manual smoke.

### Flaky tests

- Never retry blindly. A flaky test is quarantined the same day:
  `#[ignore = "flaky: #1234"]`, an issue, and an entry in `docs/flaky.md`.
- 14-day SLA to fix or delete. A test that fails twice in 30 days without a code
  change is quarantined automatically by a script over JUnit history.
- `nextest` retries are allowed only for the quarantine profile.

### Naming

- Unit: `fn_scenario_expectation` (`parse_truncated_chunk_returns_issue`).
- Integration files: `tests/<area>_<behavior>.rs`.
- Snapshots: `snapshots/<crate>__<module>__<test>.snap`.
- Benches: `<area>_<op>` (`query_intersection_5m`).

---

## 9. What "tested" means for a PR

- New parser path: a golden fixture, a malformed-input test, and a property test.
- New query syntax: lexer/parser tests, an eval test against the naive oracle,
  and a plan snapshot.
- New UI action: a view-model test and, if it crosses GPUI, a headless UI test.
- Hot-path change: an iai baseline update with a before/after number.
- Bug fix: a regression test that fails on the parent commit.

A PR that cannot meet this states why in the description and adds the missing
test to the milestone backlog; it does not merge silently.
