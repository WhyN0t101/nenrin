# P1 core report (Part A)

Branch `claude/p1-core-96f803` from `c7818ec`. Not pushed. Files touched: `crates/core/**`, `benchmarks/p1-core.md`, this report, and `Cargo.lock` (rayon entry). `nenrin-app` was not built or changed. New dependency: `rayon 1.12` (owner-approved 2026-12-04). Every commit passed `cargo fmt --all -- --check`, `cargo clippy -p nenrin-core --all-targets -- -D warnings` and `cargo test -p nenrin-core` (8 test binaries green; 3 new tests in `store_filter`). Release builds were used only for the measurements below. All numbers, loads and commands are in `benchmarks/p1-core.md`; this report gives the summary.

## Results

Loaded machine: load average 1.5 to 4.6 during the kept runs (7 to 20 during discarded ones). Cells give the range of three readings; the best reading is its lower bound.

| Step | Gate | Before (5M unless noted) | After | Status |
|---|---|---|---|---|
| 1 Baseline | load under 2 | see below | committed | recorded at load 3.2 to 4.6 (see "Could not verify") |
| 2 Text search | under 50 ms at 5M, same results | 1,079 to 1,181 ms (1M: 218 to 243) | 36.3 to 39.0 ms (1M: 7.5 to 9.2) | met |
| 3 Parallel parse | 50 MiB/s | 63.0 to 64.7 MiB/s on one thread | unchanged | not done: target already met |
| 4 Position of one row | under 16 ms at 5M | 6.2 to 7.6 ms + 20 MB (app's allocate-and-scan) | under 0.05 ms, no allocation | met |
| 5 Peak RSS, no pre-sizing | under 1,536 MiB at 5M | 1,578 to 1,597 MiB | 1,487 to 1,515 MiB | met (21 to 49 MiB spare) |
| Facet / facet + range | keep | 10.2 to 11.9 ms / 1.1 to 1.4 ms | 12.6 to 13.4 ms / 1.3 to 1.5 ms | about 15 % slower, still far under the 60 ms filter gate; see note |

Note on facets: the facet path is the same sequential predicate as before, now a named closure beside the parallel text branch. Every after run (load 1.5 to 2.9) is 1 to 2 ms slower at 5M than the baseline (load 4.2 to 4.6), so this is a real small regression, not noise. Its cause was not isolated (likely code generation of the restructured function); 13 ms at 5M is under a frame.

## Commits

1. `327a2aa` DOCS: record P1 core baseline measurements. Baseline in `benchmarks/p1-core.md`.
2. `f6f0b2a` UPDATE: search text in place and in parallel. Text search was 23 times over the gate. Three changes, each measured:
   - ASCII message with ASCII needle: search in place with `memchr2` on both cases of the needle's rarest byte (letters ranked by English frequency), then `eq_ignore_ascii_case` on the window. No copy. A non-ASCII needle cannot occur in an ASCII message (its lowercase is ASCII), so it returns false.
   - Other messages: `lowercase_into` lowercases ASCII runs in bulk and decodes only non-ASCII characters; output is byte-identical to the old per-`char` `to_lowercase`.
   - The text scan runs on the rayon pool in 4,096-row chunks, collected in chunk order. Filters without text keep the old sequential iterator (rayon made them slower; see "Rejected").
   Hit counts identical at 1M and 5M (12,108 and 59,296). The unchanged oracle and Unicode tests pass.
3. `43dba1c` ADD: Store::position_of for the sort flip. Binary search on the filter result; benchmark rows added to `store_scale`.
4. `1ef2742` UPDATE: sort the time order in place without a key vector. `build()` dropped the 80 MB `(bool, i64, u32)` key vector; `order` is sorted in place with keys read from the columns. Same order (existing order tests and the oracle pass unchanged).
5. This report.

## Final API of the position method

```rust
impl Store {
    /// Display position of row `id` within `result` for `dir`, or `None` when `result` does not
    /// hold it. `result` must come from this store's [`Store::filter`]. Binary search on the
    /// display keys, so it allocates nothing and costs O(log n).
    pub fn position_of(&self, result: &FilterResult, id: u32, dir: SortDir) -> Option<usize>;
}
```

It takes the `FilterResult` because the app's flip (`crates/app/src/data.rs`, `Dataset::position_of`) works on the filtered result, not the whole store. The app can replace its body with `self.loaded.store.position_of(&self.result, id, dir)`. No existing public API changed.

## New and changed tests

All in `crates/core/tests/store_filter.rs`. Expected values come from the naive reference already in that file (`naive_ids`, `lower(m).contains(lower(q))`) or from `FilterResult::ids` plus `position`.

| Test | Covers | Break applied | Result |
|---|---|---|---|
| `parallel_scan_matches_the_naive_scan_on_a_large_store` (60k rows, 40 filters) | ordering across parallel chunks; the old oracle has 4,000 rows, below one chunk | chunk results concatenated in reverse order | **only this test failed** |
| `text_search_agrees_with_the_naive_scan_on_edge_cases` (12 messages × 15 queries: window cut by either end, failing first anchor, Kelvin sign, dotted İ, ß) | ASCII anchored search and bulk lowercase | (a) only the first anchor hit checked; (b) uppercase anchor dropped; (c) ASCII runs not lowercased in non-ASCII messages | failed in all three (with the oracle; (c) also the Unicode test) |
| `position_of_matches_the_index_in_the_display_list` (3,000 rows, 31 filters, both directions, every id plus 2 out of range) | `Store::position_of` | (a) row-id tiebreak removed from the key; (b) `known` offset dropped for undated rows; (c) `Desc` returns the `Asc` index | failed in all three |

Step 5 has no new test: behaviour is unchanged and existing tests guard it. Breaks: `!known` flipped (2 store unit tests failed); row-id tiebreak removed (oracle, large-store and position tests failed); `known` count inverted (2 store unit tests failed).

Changed test: `crates/core/tests/store_scale.rs` (ignored benchmark) gained two timing rows (`position_of`, old allocate-and-scan). No expectation of any existing test changed.

Survivors: none. Every break above failed at least one test.

## Tried and rejected

| Attempt | Numbers | Why rejected |
|---|---|---|
| Token index over lowercase words (owner's first choice) | sized on the sample: 26.4 distinct tokens per row, 1.63M postings for 62k rows, so about 132M postings = **527 MB** at 5M with `u32` ids | baseline peak is already 1,500 MiB pre-sized; the index cannot fit the 1.5 GiB gate without changing the store format. Not built; sized with a throwaway test. |
| Lowercased message copy (owner's second choice) | 215 bytes per message, **about 1.08 GB** at 5M | same reason, twice as large |
| rayon over the old per-row lowercase copy | 5M text 117 to 127 ms at load under 2 | missed the gate; the per-row copy was the cost (in-place case-sensitive `memmem` floor: 22 ms) |
| `make_ascii_lowercase` on the copy | no change (218 to 380 ms at load 10) | memory bound on the copy, not the loop |
| Row-order text pass into a bitmap, then the time-ordered scan tests bits | 44 to 58 ms with, 44 to 59 ms without (load 6 to 13), after the in-place search landed | no measurable gain; removed |
| All filters through rayon (`map_init` + `flatten`) | one facet 16 to 17 ms at 5M (baseline 10 to 12); forced to one piece: 46 to 54 ms | slower; facet path kept sequential |

## Could not verify / skipped

- **Load under 2 for the baseline.** The app agent's builds kept the load at 7 to 20 for long stretches. Readings at that load were discarded. The kept baseline started at 1-minute load 3.2 to 4.6, which includes this agent's own release build of the baseline commit just before; the after runs for steps 2 and 4 were at 2.1 to 2.9 and step 5 at 1.46 to 1.55. Text and memory changes are far larger than this noise; the facet cells are not.
- **Step 3 (parallel chunk parsing) not implemented.** The baseline on this commit parses at 63.0 to 64.7 MiB/s single-threaded (CPU time equals wall time), above the 50 MiB/s target; the 34 MiB/s starting figure was measured under load in M1. Parallelising would risk event order, locators, issue counts, the panic guard, cancel and progress for no gated gain. If the orchestrator still wants it (for example for larger files or the app load target), it is a separate change.
- The 21 MiB margin on the 5M no-reserve peak depends on allocator growth and transparent huge pages (`always` on this machine); another machine or a different THP setting may land on the other side. Pre-sized peak is 1,429 to 1,431 MiB.
- Text search speed depends on the query: the anchor heuristic picks the rarest letter of the needle; a needle of only common letters or spaces anchors more often. Only `administrator` is benchmarked.
- Nothing was run on Windows or macOS; CI is the gate.
- The app's sort flip was not switched to the new method (app agent's file).
