# core-evtx M1 report (Part A)

Branch claude/core-evtx-646d22, merged integrate/m1 first (clean). Not pushed. nenrin-app not built. New deps: rustc-hash 2, memchr 2 only.
Green: fmt --check, clippy -p nenrin-core --all-targets -D warnings, cargo test -p nenrin-core (tests run: 43 -> 60 = 36 unit + 6 golden + 13 hostile + 5 store_filter, plus 2 ignored benches). Note: clippy run per crate.

## Commits
1. e2623fd FIX: report truncated files as partial and zero empty chunks on bad header (brief item 1, in one commit with the script fix).
   - New codes TruncatedChunk (SkipChunk, file ends inside a chunk; counted in chunks_skipped) and TruncatedFile (Warn, header declares more chunks than the file holds). Either makes status Partial.
   - chunks_empty = 0 when the header is rejected. fetch-samples.sh deletes the old copy on mismatch (rm "$out").
   - Tests (security.evtx cut): mid-chunk, chunk boundary, header only, untouched = Complete, garbage header => chunks_empty 0.
   - REVERT PROOFS: check_truncation call disabled -> 3 tests FAILED; `chunks_empty` guard removed -> rejected_header test FAILED. fetch-samples.sh change NOT tested (needs a network mismatch run; one-line change).
   - Caught my own clippy error (is_multiple_of) and amended before moving on.
2. 13826bc ADD: struct-of-arrays event store with interner and time order. store.rs: Vec columns by u32 row id (ts, ts_raw, status, precision, source_ix, chunk_index, record id, event_code, level(u16, so 255 is a real level), severity, flags), FxHashMap interners for provider/channel/host/user/domain (ABSENT=u32::MAX), one String arena + (offset,len) u32. `StoreBuilder::push(&Event)` -> row id, `build()` sorts `order` by (is_unknown, ts, row); RowView accessors return &str. event_code == u32::MAX cannot be represented: stored absent + PARTIAL_PARSE flag. REVERT PROOF: order key changed -> order test FAILED.
3. 34e753e ADD: scan-based store filters with oracle test (brief items 3+4 in one commit, tests are in one file). Filter {time_range inclusive, event_codes, channels, providers, hosts, levels, text}; AND across, OR within; empty = no constraint. Time range uses binary search on `order` (known prefix), other checks scan that slice; strings interned once per filter; an unseen value => empty result. FilterResult: count(), ids(dir), rows(dir, range) clamped; Desc is the same permutation reversed (so unknown timestamps come FIRST in descending).
   - Oracle: 4000 seeded events (ties, unknown/out-of-range ts, absent fields, non-ASCII text), 2000 random filters incl. inverted ranges and unseen values, asc + desc, 0 differences (empty>50, nonempty>500 asserted).
   - REVERT PROOFS: range upper bound `<=` -> `<` => oracle FAILED; text path not using lowercased buffer => 2 FAILED.
   - Case-insensitive text trade-off chosen: lowercase each surviving message into a reused buffer + memchr::memmem. No extra memory (a lowercased arena copy would add ~600 MB at 5M); cost is CPU per row. Tried an ASCII memchr2 variant: SLOWER (131 vs 88 ms @1M), reverted.
4. c03b2ab ADD: ignored 1M/5M store benchmarks and pre-sized builder. tests/store_scale.rs (test-only code): parses security_big_sample once (62,031 events), replicates with source_ix = copy index and ts shifted by one sample span per copy. `StoreBuilder::with_capacity(rows, arena_bytes)` avoids column doubling.

## Numbers (release, i7-1260P, `cargo test -p nenrin-core --release --test store_scale -- --ignored --nocapture`)
Load average at start: 1.85 (first run), 2.03 (second). Brief wants < 2; the second run and throughput runs started at 1.8-2.5 (agent builds in other sessions), so treat as near-quiet, not idle.
Run 1 (no reserve), then Run 2 (reserve), then Run 3 (NO_RESERVE=1, load 3.1) — ms, 3 readings each:
- 1M build 293-310 ms, peak RSS 338-343 MiB.
- 1M one facet (event 4624, 58,786 hits): 3.9 / 4.0 / 3.9 (gate 60 ms: MET)
- 1M facets + time range (6,205 hits): 0.5 / 0.5 / 0.4 (MET)
- 1M text 'administrator' (12,108 hits): 88.5 / 88.5 / 88.7 (run 1); 131-135 in runs 2-3 at higher load and with an experimental variant in run 2, 132 in run 3 with the shipped code at load 3.1. Full-arena scan, no cheaper check first. Not within 60 ms; the brief's gate is facet + time range, but text is the slow path.
- 5M build 1.35-1.45 s; peak RSS 1,582 MiB without reserve, 1,498 MiB with reserve (target < 1.5 GB: borderline met only with reserve; includes the 62k base events, the 16-byte-padded sort key vector ~120 MB transient, and ~750 MB arena).
- 5M one facet 19.5 / 19.5 / 19.8; facets + time range 2.3 / 2.2 / 2.2; text 444 / 444 / 455 ms (run 1 shipped code). Runs 2-3 text 660-666 ms at higher load.
Verdict: facet and time-range gates met by a wide margin without indexes. Text search is the weak spot (linear 88 ns/row); candidates if it matters: lowercased arena copy (+600 MB), token index, or rayon (ask first).

## Throughput re-run (step 6)
`cargo test -p nenrin-core --release --test evtx_throughput -- --ignored --nocapture`, 8 readings, load 1.8-3.6: 34.2-35.3 MiB/s (0.85-0.88 s, ~71k events/s, RSS ~4.9 MiB, CPU time = wall time). M0 reported 44-57 MiB/s. I rebuilt the M0 commit (bb8e411) in a temporary worktree and measured it today: 34.4-34.7 MiB/s. So no regression from round 2; today's machine is simply slower than the M0 readings (the M0 readings were three, load unrecorded). Target 50 MiB/s NOT met on today's numbers. A tried tweak (O(1) length check in build_message) gave +1.5%, reverted. Parallel chunk parse (rayon) is the lever; asked-first item.

## Not done / not verified
- AGENTS.md layout row for core still lists modules without `store`, `filter` (not my file): please add.
- Per-event-id user heuristic, panic-guard trigger test, stronger fuzz: not in this brief's Part A list; not done.
- fetch-samples.sh mismatch deletion not exercised. Windows not run. Descending order puts unknown timestamps first (same permutation reversed, as briefed): the UI may want unknown-last in both directions.
- Memory figure for 5M is process peak (VmHWM) including the test's own base data, not the store alone.
