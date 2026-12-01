> Restored by the orchestrator on 2026-12-01 from the report text it read on 2026-11-30 (the scratchpad copy was cleaned).

# core-evtx round 2 report

Merged integrate/m0 first (clean). Branch claude/core-evtx-646d22. Nothing pushed. Env: CARGO_TARGET_DIR=~/.cache/nenrin-target-core; nenrin-app not built.
fmt, clippy -p nenrin-core --all-targets -D warnings, cargo test -p nenrin-core all green after each commit. Tests: 40 run -> 43 run (+1 ignored). (clippy run per crate, not --workspace, to avoid building the app.)

Commits (one per item, in order):
1. 8f831b8 TEST: cover evidence guard failure at ingest level. Sink appends a byte to the temp copy; asserts Err(Guard(Changed[Size,Sha256])). Doc on `ingest_path`: on Err the caller must discard events already received. REVERT PROOF: `guard.verify()?` replaced by no-op -> test FAILED (got Ok(report)).
2. afc9ab5 TEST: pin locator to file chunk number on a wrapped log. bad_chunk_magic: chunk set == {0,7,8,9}, first event chunk 8, last event chunk 7. REVERT PROOF: using chunks_ok+chunks_skipped as index -> FAILED (left {0,1,3,5}, right {0,7,8,9}).
3. 8ad2f1c FIX: apply checksum setting through the parser configuration. `parser_settings()` now goes through `EvtxParser::with_configuration` (the old setting had no effect) and the comment says so. Existing test bad_string_cache_warns_but_keeps_every_record now guards it. REVERT PROOF: validate_checksums(true) -> FAILED (2170 vs 2261 records). Note: before the fix the setting was dead, so this is the first time it is actually applied (value false, same behaviour as the crate default; no output change).
4. 1db0912 CHORE: deny panicking constructs in non-test core code. `#![cfg_attr(not(test), deny(clippy::unwrap_used, expect_used, indexing_slicing, panic))]` in lib.rs. Reported nothing to fix in current code. PROOF: temporary `v[0]` in lib.rs -> "indexing may panic" error. Not covered: integration-test crates (tests only), arithmetic overflow.
5. 379ca8f ADD: count all-zero chunk slots in SourceReport. `chunks_empty` = (file size - 4096)/65536 - chunks_ok - chunks_skipped. Asserted: bad_chunk_magic 10 (16 slots = 4 ok + 2 bad + 10 zero), dirty 10 (first draft assumed 0; real value 10, fixed by amending before the commit landed). REVERT PROOF: field forced to 0 -> FAILED (left 0, right 10). Caveat: a slot the parser never yields for another reason would also count as empty.
6. 4c2aa42 FIX: cap event-data nesting depth and stop message build early. MAX_TEXT_DEPTH=8, scalar_text returns None beyond it; build_message breaks once > 256 chars. Unit test nesting at depth 8 vs 9. REVERT PROOF (cap raised to 1000) -> FAILED. The early-stop in build_message has NO failing test: output is identical with or without it (only work is saved), so that half is unproven by test. Golden snapshots unchanged.
7. 538572d REFACTOR: rename SourceReport.bytes_read to source_bytes (+ doc line). Compiler-checked rename; the golden test asserts the field. No other users in crates/ or benchmarks.

Not done / unverified: Windows; deferred items per brief (user heuristic, panic-guard trigger test, stronger fuzz). Snapshot for new-user-security remains provisional.
