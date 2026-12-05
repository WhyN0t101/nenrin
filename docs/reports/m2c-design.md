# M2c design report

## Commits
- 8fb1a17 `FIX: raise dark control line to 3:1 and add filter bar tokens`: closes F11 / audit 4 item 16; adds the tokens items 2 needs; design sections 6.2, 6.3 updated.

## Item 1: dark control line
Dark `control_line` `#7a6a53` -> `#908068`. WCAG 1.4.11 threshold 3:1.

| Surface | Before | After |
|---------|--------|-------|
| raised `#2b251e` | 2.90 | 3.95 |
| hover `#2a231c` | 2.96 | 4.04 |
| selected `#43331d` | 2.32 | 3.16 |
| base / chrome | 3.37 / 3.10 | 4.60 / 4.22 |

Light control line (unchanged) is 4.21 / 3.33 / 3.53 on raised / hover / selected; already passes.
Test: `control_lines_pass_3_on_raised_hover_and_selected` (threshold literal 3.0). Before the fix it failed: `Nenrin Dark 2b251e: 2.90`. After: passes.

## Item 2: tokens
Added to `theme.rs`: `Palette::field_underline` (dark `#e8b04b`, light `#7d4f12`), `Palette::error_border` (dark `#ff7b6b`, light `#b3261e`), `DIMMED_TABLE_OPACITY = 0.6`. Recorded in design section 6.2; ratios in 6.3 (all >= 3.16 on every surface incl. selected).
Test: `field_underline_and_error_border_pass_3_on_every_surface`. Break proof: dark `error_border` set to `#4b4238` -> failed (`Nenrin Dark error on 1c1814: 1.79`); reverted.

## For the orchestrator
- The new tokens are unread until the app agent wires them; they carry `#[allow(dead_code, reason = ...)]`. Remove those attributes when the filter bar uses them.
- The app agent should read `Palette::for_mode(dark).field_underline` / `.error_border` and `DIMMED_TABLE_OPACITY`; no other file was touched.

## Checks
fmt, clippy `--workspace --all-targets -D warnings`, `cargo test -p nenrin-app` (53 passed) pass.

## Unverified
- Contrast of the dimmed (0.6) table text over base: not computed.
- No window run; the new control line colour has not been seen on screen. Pending window run: `cargo run -p nenrin-app` on workspace 3, look at input/button borders on raised surfaces and the selected row.
