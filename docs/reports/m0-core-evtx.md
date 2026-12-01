> Restored by the orchestrator on 2026-12-01 from the report text it read on 2026-11-30 (the scratchpad copy was cleaned).

# core-evtx report (M0 Part B)

Branch: `claude/core-evtx-646d22` (worktree branch; `feat/core-evtx` did not exist). Base 614923e = integrate/m0. Nothing pushed.

## Commits
1. c0a1db1 ADD: FILETIME to ns UTC conversion with property tests — step 1; also adds all deps to crates/core/Cargo.toml (+ Cargo.lock).
2. 4b50e7d ADD: streaming SHA-256 and EvidenceGuard — step 2.
3. 9341554 ADD: EVTX event model, provenance and issue types — step 3.
4. 1cebf50 ADD: EVTX source with per-chunk panic guard and golden tests — step 4 (+ insta snapshots, read-only/locator tests).
5. 5fc58c0 TEST: hostile EVTX samples and file-header issues — step 5 (adds FileDirty / FileHeaderChecksum warnings).
6. abba30e ADD: EVTX fixtures, manifest and hashes in samples lock — step 6.
7. bb8e411 ADD: ignored EVTX throughput test with RSS and CPU time — step 7.

## Tests
Before: 1 (`version_is_set`). After: 41 (28 unit + 5 golden + 7 hostile, +1 `#[ignore]` throughput) — 40 run by default.
fmt, `clippy --workspace --all-targets -D warnings`, `cargo test -p nenrin-core` green at every commit. Clippy prints one manifest warning ("unused dependency") for `evtx`/`sha2` at commits 1-2 only.

## Locator answer (step 4)
YES. `evtx 0.15.1` gives the chunk index, but not on the record: `EvtxRecord` has none. Use `EvtxChunkData::number: Option<u64>` from `EvtxParser::chunks()` (set for every chunk read; failed chunks carry it in `EvtxError::FailedToParseChunk{chunk_id}`). Pitfall: `chunks()` iterates in record order from the oldest chunk, so enumerate index != file chunk number. Locator `(chunk_index, event_record_id)`; no byte offset exists (`binxml_offset` is chunk-relative). Documented in `evtx_source.rs`. Test: `locator_chunk_index_is_the_file_chunk_number`.

## Throughput (step 7)
Command: `cargo test -p nenrin-core --release --test evtx_throughput -- --ignored --nocapture` on security_big_sample.evtx (31,526,912 B, 62,031 events, 0 skipped). Single thread, includes both SHA-256 passes (~0.05-0.08 s each), events dropped by the sink. Intel i7-1260P, 16 threads.
- Early runs, machine less loaded: 0.657 s / 0.532 s / 0.688 s = 45.8 / 56.5 / 43.7 MiB/s (94k / 117k / 90k events/s).
- Later runs: machine load average 11-22 (agent A building GPUI), numbers collapsed to 5.5-17 MiB/s wall, CPU time also inflated. NOT representative.
- Peak RSS (VmHWM): 4.8-5.0 MiB in all 14 runs.
Verdict: around the 50 MiB/s target when quiet (only 3 clean readings, load not recorded for them). Re-run on an idle machine before trusting. Parallel chunk parse (rayon) is the obvious lever; not done.

## SHA-256 in tests/samples.lock (all @ 93fd7e0451, MIT-OR-Apache-2.0)
- new-user-security 6f9fe51d0a5dec63dc68f819e23bc14da5db0b75db4a68dfdf6b39f02868a379
- security 5f29a03cf8c1b4bfbd82c4074ccc81ecfe85d7ee15375afc352ed5025c9a4d8d
- sysmon e1817fd7241ad2b5b9660e179adec878d157f1fa25333e52aef263c69bcd970b
- sample_with_a_bad_chunk_magic 456d7645be38a8f72e9c9eb6c4fe42eac9c83d6ad34a9d039616af205e3bdc6f
- Application_no_crc32 2b128dc61812123a34ab2808502c6d48a0db6018e6b21bfb4f0be12d6dad2596
- security_big_sample b3f8498d8a99740f7381518fd332cbb67c0bfed0a5b4320d407e485b3ee682fb
- 2-system-Security-dirty 0d4b19d89a5cba2766d6ac7e008c0673087a8e2dc731f7969345cc4d45277c76 (added; 12.6 MB)
- security_bad_string_cache 68defed16bd81d2042abcf304b797c4076aa38449a0f16a5498d7b868338b309 (added)
- sample-with-zero-data-size-event bf700b55dc45c81063c078b95b9c5af6a74e2434b0707aeefeef5405813e0fdd (added)
Hashes are trust-on-first-use as designed; `fetch-samples.sh` re-run shows all `ok`.
Committed fixtures (<100 KB): new-user-security.evtx, Application_no_crc32.evtx (69,632 B each), with MANIFEST.toml; a test checks their hashes.

## Hostile-sample results (asserted in tests)
- bad_chunk_magic: 301 ok, 2 chunks skipped (6, 10), 1 record skipped, status Partial.
- dirty: 14,621 ok, 183 chunks, FileDirty warning, Complete.
- no_crc32: 17 ok, Complete. bad_string_cache: 2,261 ok, 1 ChunkChecksum warning.
- zero_data_size: 449 ok, 1 record skipped (data size 0), Partial.
- Empty file, 100 KB garbage, 5 truncations, 40 rounds x 64 byte flips: no panic, no Err.

## Skipped / deviations
- Samples were fetched and the lock filled before step 6 (needed for tests in step 4); lock committed in step 6.
- Cargo.lock committed with my deps (brief allows it; orchestrator merges).
- `evtx` built with `default-features=false, features=["multithreading"]` (drops clap/simplelog/etc.); `serde_json` with `preserve_order` (evtx already enables it; explicit so message field order is stable).
- No `jiff` dependency (not needed; `evtx::Timestamp` methods used directly). No rayon use.
- `catch_unwind` per chunk (and around chunk fetch); never triggered by any sample, so that path is untested with a real panic.
- Checksums: parsed with validation off, bad chunk checksum = Warn issue (so no_crc32/bad cache still yield events).
- Record with unparseable header timestamp is a counted skipped record (evtx errors there), not an event with `ts_status=unknown` as 02 §3.1 wants. Limitation, documented.
- User heuristic: TargetUserName, else SubjectUserName, else Sysmon `User` split on `\`. Message = first informative `key=value` pairs, 256 chars. Both are my choices, easy to change.
- `sysmon.evtx` gives Partial (8 trailing garbage chunks skipped); `sample_with_a_bad_chunk_magic` iterates only 6 of its 16 chunks (parser's chunk_count logic). Not investigated.
- AGENTS.md layout table not updated (not my file): needs a line for `crates/core` modules (`time`, `hash`, `model`, `evtx_source`) — orchestrator request.

## Could not verify
- Windows build/tests (Linux only). Throughput on an idle machine. Real panic recovery. Behaviour on other mdecrevoisier samples (not fetched). `cargo deny` not run.
