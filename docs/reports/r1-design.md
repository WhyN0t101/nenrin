# R1 design report

## Commits
- `FIX: add light-safe selection bar token and test ring on all surfaces` (theme.rs, design doc section 6, this report).

## Finding
`LIGHT` already passed every existing test (text 4.5:1, control line 3:1 on raised, hover, selected). The gap: the selected-row bar uses the `AMBER` constant (`crates/app/src/table.rs:439`), which is 1.52 to 1.92:1 on the light surfaces. WCAG 1.4.11 (3:1) applies to a state marker, so light failed. Fix: new token `Palette::selection_bar` (dark `#e8b04b`, light `#7d4f12`, the ring brown).

## For the orchestrator (one line)
`table.rs:439` must read `Palette::for_mode(dark).selection_bar` instead of `AMBER` (file not mine); then remove the `#[allow(dead_code)]` on `selection_bar` in `theme.rs`. `AMBER` stays for the primary button.

## Tests (`crates/app/src/theme.rs`)
Thresholds are WCAG literals (4.5 text, 3.0 non-text), ratios computed from palette values with the WCAG luminance formula.
- New: `ring_and_selection_bar_pass_3_on_every_surface_and_the_selected_row` (ring was only checked on base and chrome before; the old test is kept).
- Existing and covering light: `text_and_severity_pass_4_5_on_every_surface_and_the_selected_row`, `control_lines_pass_3_on_base_and_chrome`, `control_lines_pass_3_on_raised_hover_and_selected`, `field_underline_and_error_border_pass_3_on_every_surface`, `ring_passes_3_on_base_and_chrome`.

### Break proofs (each reverted; final run 8 passed)
| Change to LIGHT | Failed |
|-----------------|--------|
| `selection_bar` `#7d4f12` -> `#e8b04b` | `ring_and_selection_bar_...` |
| `control_line` `#8c775a` -> `#a89878` | both control line tests |
| `muted` `#6f5b40` -> `#9a8a70` | `text_and_severity_pass_4_5_...` |
| `ring` `#7d4f12` -> `#c9a36b` | `ring_passes_3_...` and `ring_and_selection_bar_...` |
No test still passed after its break.

## Contrast table (light)
Full text, marker and control tables: `docs/design/v0.1-ui.md` section 6.3, recomputed by the tests. New rows: selection bar `#7d4f12` on base / chrome / raised / stripe / hover / selected = 6.50 / 5.65 / 6.89 / 6.06 / 5.44 / 5.77; old amber bar on the same = 1.81 / 1.58 / 1.92 / 1.69 / 1.52 / 1.61. Lowest light text pair: muted on hover 5.03. Lowest light non-text pair: control line on hover 3.33.

## Toggle decision
Ctrl+Shift+L, default dark, no persistence. Recorded in section 6.2. Wiring is the app agent's.

## Severity not by colour alone
By design (6.4): word plus a distinct shape (`severity.rs` `label`, `icon_path`). No test added: `severity.rs` is not mine. Not verified in the light theme on screen.

## Checks
fmt, `cargo clippy -p nenrin-app --all-targets -D warnings`, `cargo test -p nenrin-app theme` (8 passed). Full `cargo test -p nenrin-app`: 102 passed, 3 ignored.

## Pending window run (owner on workspace 3)
Command: `cargo run -p nenrin-app` after the toggle is wired, press Ctrl+Shift+L. Look at, in light:
1. Empty state and logo on parchment.
2. Title bar, status bar, filter rows (underline and error border visible, field text readable).
3. Table: stripes, hover, selected row and its bar (must be clearly visible), Level word and shape for all six severities.
4. Inspector Fields, Provenance, Raw XML.
5. Empty-result view and busy (dimmed) table.
6. Focus ring on Tab through controls; primary button amber with dark text.
7. Toggle back to dark; a restart is dark again.
Not computed: contrast of the dimmed (0.6) table text.
