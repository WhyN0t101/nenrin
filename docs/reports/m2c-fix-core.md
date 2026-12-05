# M2c fix round: core report

Item F4 only (audit 7). Branch `claude/m2c-core-364c02`, after `git merge integrate/m2c`. Nothing pushed.

- Commit: `TEST: truncated file gives ChunkOutOfRange in raw_xml`.
- Test added: `chunk_cut_by_one_byte_is_out_of_range` in `crates/core/tests/raw_xml.rs`. A temp copy of `new-user-security.evtx` loses its last byte (size 69,631, asserted as a literal); the fingerprint is taken from the copy (new size, real mtime); `raw_xml` must return `ChunkOutOfRange { chunk_index: 0 }`.
- Break proof: `end > meta.len()` widened to `end > meta.len() + 1_000_000` in `raw_xml.rs`; the new test failed; reverted (`git status` shows only the test file).
- Checks: `cargo fmt --all -- --check` and `cargo clippy -p nenrin-core --all-targets -- -D warnings` pass; `raw_xml` suite 12/12 on 24 runs.
- Unverified: the first run after adding the test showed `verify_names_the_difference` failing once; it did not reproduce in 23 later runs and the panic text was not captured. Treat as a possible flake. Full `cargo test --workspace` was not run by me (core only).
