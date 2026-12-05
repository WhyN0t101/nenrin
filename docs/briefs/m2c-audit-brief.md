# M2c audit brief (audit 7)

Status: `integrate/m2c` at `5db40de` holds the merged M2c work (core, design, app). Rules in `AGENTS.md` apply. The audit is read-only for code: you change no file under `crates/`, `tests/` or `docs/` except your own report. Window runs are not yours: you open no window.

## Goal

Find defects, spec drift and weak tests in the M2c change (`70969ae..5db40de`) before it goes to `main`. Judge against `docs/briefs/m2c-brief.md`, ADR-027, ADR-028, ADR-032, `docs/design/v0.1-ui.md` sections 3.6, 4, 5, 6 and `docs/09-review-and-v0.1-scope.md`.

## Checklist (cover each, report "nothing found" explicitly)

1. **Brief compliance:** every in scope item is done; nothing out of scope slipped in (issues panel, light theme, Windows, export).
2. **ADR-032:** the per-event-id table matches the Windows event definitions for 4624, 4625, 4634, 4647, 4648 (Target) and 4728, 4732, 4756 (actor in `user`, member in message); the fallback is unchanged; check the `new_user_security` snapshot against an independent source and say which.
3. **Evidence safety (hard rule 1):** Raw XML source and file verification never open a file for writing; size, mtime and SHA-256 are compared as ADR-028 says; the "source file moved" and "changed" states are correct.
4. **Hostile input (hard rule 3):** Raw XML source with a bad chunk, unknown record id, truncated file; filter form parsing (time range, event id list); no `unwrap`, `expect` or panicking index in parser, store and the new parsing code.
5. **Time (hard rule 2):** Local zone is display only; stored values stay `i64` UTC ns; DST edges; unknown and out-of-range times show `ts_raw` and words, never a clamped date.
6. **Filter correctness:** AND across fields, OR within a field, empty means none; `users` field; `FilterResult::get` against the old accessors in both directions; stale filter results never replace a newer one.
7. **Concurrency and lifecycle:** `Drop for LoadHandle` cancel; non-EVTX open keeps the previous dataset, filter and selection; a second open during a load.
8. **Dependency:** `chrono` in `crates/app` only; `Cargo.lock` adds no crate; `nenrin-core` has no GPUI or chrono dependency.
9. **Tests:** each new logic path has a test that fails without it. Pick the 10 most important new tests, break the code under test, confirm they fail, revert. Report any that still pass. Check that expected values are literals from the spec, not copied from output.
10. **Contrast and tokens:** the 3:1 test uses the WCAG threshold, not a value read from code.
11. **Docs:** `AGENTS.md` layout table, `docs/09` status table and the design doc match the code.
12. **TWEAK:** run `grep -rn "TWEAK:" crates/`; the expected result is none; report what you found.
13. **Open ledger items:** state which of audit 5 and 6 open items M2c closed (items 3 and 6 of audit 5, T1, T5, T13, T16, F11) and which stay open, with evidence.

## Method

Read the diff `git diff 70969ae..5db40de`. Run fmt, clippy `-D warnings` and `cargo test --workspace` with `export CARGO_TARGET_DIR="$HOME/.cache/nenrin-target"`. Do not fix anything; for each finding give file and line, severity (blocker, major, minor, note), evidence and a suggested fix. Never claim a result you did not see.

## Output

Write `docs/audits/audit-7-m2c.md` and commit it to your own branch (`audit/m2c`), nothing else. Findings table with severity and a verdict line: "no blocker" or the list of blockers. Reply with three lines plus the path. Do not end your turn while a build or test runs.
