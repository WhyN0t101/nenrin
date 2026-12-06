# r1-fu-app: time pivot in the repeated local hour (audit 8a F5)

Owner decision 2026-12-06: no new offset syntax; disable the time pivot instead.

## Change
`pivots::options` now calls `options_in(data, id, zone)`. When the window range fails `strip::is_ambiguous` in the display zone, the time pivot outcome is `Err("Repeated local hour: switch to UTC for this pivot.")`. UTC is never ambiguous, so it always works. The other three pivots are untouched. `strip::is_ambiguous` is reused as is (no change to `strip.rs`). `pane.rs` already shows any disabled reason, so no change there. Design doc: one sentence under 5.5.

## Commits
See `git log` on this branch: `FIX: disable the time pivot in a repeated local hour` (code, test, design line); report in a `DOCS:` commit.

## Tests
`pivots::tests::the_time_pivot_is_disabled_in_the_repeated_local_hour_only` (Eastern 2024 fall-back, literal instants):
- second 01:30 (06:30 UTC) in Eastern: time pivot Err with the sentence, other three Ok;
- same row in UTC: Ok;
- first 01:30 (05:30 UTC) and noon in Eastern: Ok.

## Break proofs
- Condition forced false (`false && is_ambiguous`): test fails.
- Condition inverted (`!is_ambiguous`): test fails.

## Not verified
Window run not done (agents never open windows).

## Pending window run
Local zone, open a file with an event in the repeated hour of the machine's zone (or run with `TZ=America/New_York` on 2024-11-03 data at 01:30 second reading): the Within 5 minutes button is disabled with the sentence under it; the same event in UTC is enabled.
