# M2c fix round: core report

Item F4 only (audit 7). Branch `claude/m2c-core-364c02`, after `git merge integrate/m2c`. Nothing pushed.

- Commit: `TEST: truncated file gives ChunkOutOfRange in raw_xml`.
- Test added: `chunk_cut_by_one_byte_is_out_of_range` in `crates/core/tests/raw_xml.rs`. A temp copy of `new-user-security.evtx` loses its last byte (size 69,631, asserted as a literal); the fingerprint is taken from the copy (new size, real mtime); `raw_xml` must return `ChunkOutOfRange { chunk_index: 0 }`.
- Break proof: `end > meta.len()` widened to `end > meta.len() + 1_000_000` in `raw_xml.rs`; the new test failed; reverted (`git status` shows only the test file).
- Checks: `cargo fmt --all -- --check` and `cargo clippy -p nenrin-core --all-targets -- -D warnings` pass; `raw_xml` suite 12/12 on 24 runs.
- Unverified: the first run after adding the test showed `verify_names_the_difference` failing once; it did not reproduce in 23 later runs and the panic text was not captured. Treat as a possible flake. Full `cargo test --workspace` was not run by me (core only).

## Out-of-range time fixture (orchestrator request)

- Commit `ADD: out-of-range time fixture and test`. Fixture `tests/fixtures/evtx/out-of-range-time.evtx` (69,632 bytes, SHA-256 `d17893650bdd6145e8db49cccfcceb052cb72c473cc947e64b5225de746f9108`, verified with `sha256sum` before use; generator copied to `scripts/gen-out-of-range-fixture.py`); `MANIFEST.toml` entry says how it was made.
- Test `out_of_range_times_are_flagged_with_the_sentinel_and_the_others_stay_ok` (`crates/core/tests/evtx_out_of_range.rs`): 4 events, no issues, status Complete; records 1 and 2 are `OutOfRange` with `ts_raw` 1000 and 220582656000000000 and `ts_utc_ns = i64::MIN` (the sentinel `UNKNOWN_NS` named in `time.rs`; ADR-027 itself gives no literal for it); records 3 and 4 are `Ok` with the snapshot's literals.
- `committed_fixtures_match_the_manifest` count changed 2 to 3 (one more manifest entry).
- Break proof: `filetime_to_instant` made to return a clamped `Ok` instead of `OutOfRange`; the test failed; reverted.
- Not verified: `cargo test --workspace` (core only run).
