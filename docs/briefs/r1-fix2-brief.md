# R1 fix round 2 brief (window-run findings)

Status: written 2026-12-06 after the workspace 3 window run on `integrate/r1`. Rules in `AGENTS.md` and "Rules for this round" of `docs/briefs/r1-release-brief.md` apply. One app agent, branch `feat/r1-fix2-app`. Files: `crates/app/**` except `theme.rs`, `docs/reports/r1-fix2-app.md`. Not `crates/core/**`. The agent does not open a window; every window check is listed as **pending window run** with its command and what to look for.

## Task 1: Groups tab Level label disagrees with the table

Seen in the window: with the Groups tab on Level, a row is labelled "Unknown" where the table shows "Information" for the same events.

- Cause to confirm first. The table word comes from `Severity::from_evtx_level` (`crates/core/src/model.rs`) through `severity::label`. The Groups word comes from `form::level_word`, used by `groups::row_label` and by the Level pick list in `filterbar.rs`. The inspector shows "Information (LogAlways)" for level 0 (`inspector.rs`). Reproduce the mismatch with a pure test on the store data (which raw level numbers occur in the sample, and what each path prints) before changing anything. Say in the report which level number caused it.
- Fix: one source of truth for the word of a raw level, so the table, the Groups rows, the Level pick list and the active-filter chips print the same word for the same number. Keep the inspector's "(LogAlways)" suffix. Do not change `crates/core`; if the fix needs it, send the orchestrator a one-line request.
- Test: for every raw level 0 to 5 and one out-of-range value, the Groups row word equals the table word. Expected words are literals from plan section 6.4, not read from the code.

## Task 2: zone toggle moves the time range by the offset

Seen in the window: with From and To typed, toggling UTC and Local keeps the typed digits and reads them in the other zone, so the filtered range moves by the zone offset (`FilterBar::set_zone` in `filterbar.rs`, comment "The typed text keeps its digits").

Owner decision (recommended option): the toggle keeps the same instants. On a zone switch, parse From and To in the old zone, re-render them in the new zone, and write the text back. The filter does not change, so no refilter is needed, but the displayed table and strip still switch zone as they do now.

- Rules: a field that is empty stays empty. A field that does not parse in the old zone stays as typed and keeps its error mark; do not guess. Use the `tz` helpers and the wall-time shift that saturates; never `f64`. A wall time that is ambiguous or missing in the new zone (daylight-saving gap or repeated hour) must render as a time that parses back to the same instant, or the toggle keeps the text and says so in words; the report states which.
- The comment in `set_zone` and the "N3" remark must be updated to match.
- Tests, literal expected values: UTC to Local and back is the identity on both fields; a range typed in UTC and shown in a fixed +02:00 test provider reads the same two instants after the toggle (`Filter::time_range` equal before and after); an invalid field is left untouched; an empty field stays empty; a repeated local hour case.

## Break proofs and gates

Break each fix (return the old word path; restore the keep-digits behaviour), confirm the new tests fail, revert. Run new tests under `timeout` and `ulimit -v`. Done when `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass with `CARGO_TARGET_DIR="$HOME/.cache/nenrin-target"`. Commit only to your own branch, `TYPE: summary`, one logical change each, no trailers, no push.

## Pending window run (list in the report)

1. Groups tab on Level over the 8-copy sample: every row word equals the table's word. Light and dark.
2. Type From and To in UTC, toggle to Local with `Ctrl+Shift+T`: the fields show the same instants in local time, the row count does not change, toggle back returns the original text.

## Report

`docs/reports/r1-fix2-app.md`: commits with reasons, tests added, break proofs, the level number behind task 1, the daylight-saving choice for task 2, what was skipped or not verified. Reply with three lines and the path.
