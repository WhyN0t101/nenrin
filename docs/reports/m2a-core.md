# M2a core report

Branch `claude/core-m2a-d37eef`, cut from `integrate/m2a`, merged with `main` first (clean merge). Nothing pushed. `fmt`, `clippy -D warnings` and `cargo test -p nenrin-core` pass at every commit. `nenrin-app` not built, no window run.

## Commits

| Commit | Why |
|--------|-----|
| `9140b78` FIX: list unknown timestamps last in descending order | F1. `FilterResult` stores `known`; `rows`/`ids` reverse only the known prefix, the rest stays in row order. Oracle (`naive_desc`) and page test updated; page straddling the boundary added. |
| `400dc59` TEST: guard partial_tail and TruncatedFile condition | F2. Cut at `HEADER + 30*CHUNK + 29_824` gives `chunks_ok=26, chunks_skipped=1, chunks_empty=4`. Second test reads the declared chunk count from the header and checks `declared-1` whole chunks plus a partial tail gives no `TruncatedFile`, `declared-2` does. |
| `41b5560` FIX: lowercase text search per char so final sigma matches | F3. `simple_lowercase` (`char::to_lowercase`) for query and message; `Filter::text` doc says simple Unicode lowercase, not case folding. Test: `ΑΣ` finds `ΑΣΤΡΟ`, `ας` does not. Oracle uses an independent per-char lowercase. |
| `1b458de` FIX: make store limits builder parameters and reservation fallible | F4, F5, F9. `StoreLimits {max_rows, max_arena_bytes, max_strings}` (defaults = old format limits), `StoreBuilder::with_limits`. New `StoreError::TooManyStrings` (interner) and `OutOfMemory`. `with_capacity` returns `Result` via `try_reserve_exact`. `message()` uses `checked_add`. The old `TooManyRows` text claimed `u32::MAX - 1` rows; it is now generic. |
| `2ae0126` FIX: sort and range on has_instant, not status Ok | F6. `TsStatus::has_instant()` (false only for `Unknown`/`OutOfRange`) used by `build` and `FilterResult`. Tests with `AssumedTz`/`AmbiguousTz` rows. |
| `3c69fa2` ADD: load module that ingests several EVTX files into one store | Item 6. See API below. Adds `ingest_path_with` and `IngestTick` to `evtx_source` and `SourceError::Cancelled`; `ingest_path` is unchanged for callers. |

## Tests

Before 60 (36 lib, 6 + 13 + 5 integration). After 77 passed, 2 ignored (unchanged ignores). Added 17: F1 0 new functions (existing tests changed, boundary-page assertions added), 2 (F2), 1 (F3), 5 (F4/F5/F9), 2 (F6), 7 (load).

## Revert proofs (each seen failing, then restored)

- F1: new oracle/page assertions failed before the implementation (3 tests failed).
- F2: removed `partial_tail` subtraction fails `partial_tail_is_not_counted_as_an_empty_slot`; `declared > whole` (no partial term) fails `truncated_file_ignores_the_partial_tail...`.
- F3: reverting to `to_lowercase` fails `text_search_has_no_final_sigma_context_rule` (`(0,1,1,0)` instead of `(1,1,1,0)`).
- F4/F9: removing the row limit, the arena limit, the interner limit, or `try_reserve_exact` each fails its test.
- F6: `has_instant` as `self == Ok` fails `assumed_and_ambiguous_timezones_sort_among_known_rows` and `assumed_timezone_rows_are_ranged_and_ordered_like_known_ones`.
- Loader: ignoring the cancel flag fails both cancel tests; removing `guard.verify()` fails the changed-file test; wrong progress bytes fails the two-file test.
- Not provable: F5 (`checked_add` in `message()`). On 64-bit `start + len` cannot overflow, so no test fails on revert. `message_accessor_survives_a_corrupt_offset` only checks the out-of-bounds path.

## Loader API (`nenrin_core::load`)

```rust
pub fn load_evtx<P: AsRef<Path>>(
    paths: &[P],
    cancel: &AtomicBool,
    progress: &(dyn Fn(Progress) + Sync),
) -> Result<Loaded, LoadError>;

pub struct Progress { pub bytes_read: u64, pub bytes_total: u64, pub events: u64, pub issues: u64 }
pub struct Loaded { pub store: Store, pub reports: Vec<SourceReport>, pub issues: Vec<LoadIssue> }
pub struct LoadIssue { pub source_ix: u16, pub issue: RecordIssue }
pub enum LoadError {
    Cancelled,
    Io { path, source },
    Source { source_ix, path, source: SourceError },   // includes guard "evidence changed"
    TooManySources,
    Store(StoreError),
}
```

`source_ix` is the index in `paths`. The cancel flag and `progress` are served before each chunk and `progress` once more after each file, on the calling thread. Chunks are walked in record order, so `bytes_read` is header plus chunks fetched times 64 KiB (capped at file size), not a file offset; it reaches `bytes_total` exactly when all files finish. A cancelled, failed or changed-file load returns `Err`; no partial store. A non-EVTX file is not an error: it yields a `Failed` report and issues. `Store`, `Filter`, `FilterResult`, `SourceReport`, `RecordIssue`, `Loaded`, `LoadError`, `Progress`, `RowView` are asserted `Send + Sync` at compile time (`tests/load.rs`).

## Skipped / not verified

- Cancel latency is one chunk; a single huge chunk cannot be interrupted.
- Fixtures are one-chunk files, so mid-file cancel and per-chunk progress monotonicity are tested with at most one chunk per file; multi-chunk behaviour was not exercised in `load` tests (the `security.evtx` sample would, but I did not add a sample-dependent loader test).
- No timing or memory measurement of the loader; `ingest_path` throughput not re-measured after the tick hook.
- Interner limit only checks per-interner distinct strings; the real 4 GiB limits were not reached.
- F7, F8 left as the audit recommends (accept / UI layer).
- Needed outside my files: nothing. `AGENTS.md` layout row for `core` modules should add `load` (orchestrator).
- Note: I once used `git stash push -- <path>` for a revert check, applied it by SHA and dropped it; the shared stash is clean of my entry.
