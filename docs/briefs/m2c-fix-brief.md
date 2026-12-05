# M2c fix round brief

Status: owner approved on 2026-12-05. Start state: `integrate/m2c` at the merge of audit 7. Rules in `AGENTS.md` apply. Source of truth for each item is `docs/audits/audit-7-m2c.md`; read the finding before you start it. The audit found no blocker; this round closes seven minor findings and nothing else.

Before you start: in your worktree run `git merge integrate/m2c` (fast, no conflicts expected), then `export CARGO_TARGET_DIR="$HOME/.cache/nenrin-target"`.

## Scope: only these items

**Core agent** (files: `crates/core/**` tests only, `docs/reports/m2c-fix-core.md`):

1. **F4.** Add a test in `crates/core/tests/raw_xml.rs`: truncate a temp copy of the fixture by one byte, give `raw_xml` a fingerprint with the new size and the copy's real mtime, expect `ChunkOutOfRange`. Break proof: widen the range check by 1,000,000, the test must fail; revert.

**App agent** (files: `crates/app/**`, `docs/design/v0.1-ui.md` only if section 6 text changes, `docs/reports/m2c-fix-app.md`; for this round you may edit `crates/app/src/theme.rs`):

2. **F1.** When the form is invalid, `run_filter` must also clear `filtering`, so the table is not dimmed and "Filtering" is not shown. Pull the generation and `filtering` transitions into a small pure type or function so a unit test can drive: slow scan running, invalid input, stale result arrives, `filtering` is false.
3. **F7.** In `tz.rs` `parse_in_zone` use `checked_mul` and `checked_add`; overflow returns `None`. Test at the limit (`2262-04-11 23:00:00` west of UTC) with a literal expected result.
4. **F8.** The Time cell shows `out of range` for status `OutOfRange` and `unknown time` for `Unknown`. Test both in `data.rs`; update the cell wording nowhere else.
5. **F9.** Use `Palette::field_underline`, `Palette::error_border` and `DIMMED_TABLE_OPACITY` where the `AMBER` constant and the literal `0.6` are used now, and delete the stale `#[allow(dead_code, ...)]`. No colour values change.
6. **N6.** Give the event id range cap an internal `max` parameter (the public parse keeps the 10,000 cap). Rewrite `a_huge_range_is_refused_before_it_allocates` to use `max = 10` and a range of `1-11`, so a broken cap fails by assertion, not by memory. Break proof: replace the cap check with `if false {`; the test must fail fast. Run that break only as `ulimit -v 4000000; timeout 60 cargo test ...`.
7. **F5.** In `rawxml.rs` `map_error`, an I/O error such as permission denied must not read "Source file not found". Show `RawXml::Failed` with the OS error text. Test that the state differs from the moved state.

## Out of scope (do not touch)

F2, F3, F6, N1 to N3, F10, F11, any core code outside the one test, the issues panel, new dependencies, the GPUI pin, `TWEAK:` lines, `AGENTS.md` and `docs/09` (the orchestrator updates them in the merge).

## Rules

- Every fix has a test that fails without it: break the code, see it fail, revert, say so in the report. Expected values are literals from the audit or the spec.
- Allocation or size guard breaks run only under `ulimit -v 4000000` and `timeout`.
- Commit only to your own branch, your files only, `git status` first, one commit per item, format `TYPE: summary`, no trailers. Never push.
- Stop and ask the orchestrator before: touching a file outside your list, adding a dependency, changing a public core API, deleting a test.
- Do not end your turn while a build or test runs. After each item print one line: `done <item>: <test name>`.
- No window, no `hyprctl`. Window checks stay in the pending list of `docs/reports/m2c-app.md`; add F1 and F8 to it (filter dimming clears after an invalid entry; out-of-range row cell).

## Done when

fmt, clippy `-D warnings` and `cargo test --workspace` pass; each item has its test and break proof in `docs/reports/m2c-fix-<agent>.md` (commits, tests, anything skipped or unverified); the report is committed. Final reply: three lines plus the report path.
