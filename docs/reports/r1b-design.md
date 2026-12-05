# R1b design report

Branch `feat/r1b-design` (worktree `claude/feat-r1b-design-4cb5b8`). Files: `crates/app/src/theme.rs`, `docs/design/v0.1-ui.md`, this report.

## Tokens (fields on `Palette`, read as `Palette::for_mode(dark).<field>`)

| Token | Dark | Light | Use |
|-------|------|-------|-----|
| `strip_bar` | `#9c8664` | `#7d6a4c` | strip bars |
| `brush_fill` | `#43331d` | `#f1dca6` | fill behind brushed range |
| `brush_edge` | `#e8b04b` | `#7d4f12` | 2 px lines at both ends of the range |
| `unknown_time_text` | `#b09f86` | `#6f5b40` | "N events without a usable time" |
| `group_bar` | `#9c8664` | `#7d6a4c` | count bar of a group row (beside the text, never behind) |
| `group_row_hover` | `#3a2f22` | `#e8dcc3` | hovered or focused group row, on the raised panel |

All six carry `#[allow(dead_code)]` with a reason until the app agent reads them; remove the attribute when wired. Not added: a JSON theme key (the strip and panel are drawn by the app from `Palette`, like `selection_bar`).

## Contrast (WCAG 2.x, computed by the tests from the palette values)

Order: base / chrome / raised / stripe / hover / brush fill.

| Pair | Dark | Light | Need |
|------|------|-------|------|
| `strip_bar` | 5.05 / 4.63 / 4.33 / 4.83 / 4.43 / 3.47 | 4.83 / 4.20 / 5.12 / 4.50 / 4.04 / 3.85 | 3 |
| `brush_edge` | 9.03 / 8.29 / 7.75 / 8.64 / 7.92 / 6.21 | 6.50 / 5.65 / 6.89 / 6.06 / 5.44 / 5.18 | 3 |
| `unknown_time_text` | 6.85 / 6.29 / 5.88 / 6.56 / 6.01 / 4.71 | 6.01 / 5.22 / 6.36 / 5.60 / 5.03 / 4.78 | 4.5 |
| `group_bar` on raised / row hover | 4.33 / 3.73 | 5.12 / 3.83 | 3 |
| text / text-2 / muted on row hover | 10.66 / 6.32 / 5.06 | 11.63 / 6.57 / 4.76 | 4.5 |

`brush_fill` has no contrast requirement (the edge carries the state; fill is a secondary cue). Its test only asserts it differs from base and chrome. Weakest pairs: dark `strip_bar` on brush fill 3.47, light muted on row hover 4.76.

## Tests added (`theme.rs`)

- `strip_bar_and_brush_edge_pass_3_on_every_surface_and_the_brush_fill`
- `brush_fill_differs_from_the_strip_surface`
- `unknown_time_text_passes_4_5_on_every_surface_and_the_brush_fill`
- `group_bar_passes_3_on_the_panel_and_its_hovered_row`
- `panel_text_passes_4_5_on_the_hovered_group_row`

Thresholds are the WCAG literals 3.0 and 4.5. Contrast figures above were recomputed with an independent python script, not from the code.

## Break proofs

Each change made in `theme.rs`, test run, change reverted.

| Change | Failed |
|--------|--------|
| LIGHT `strip_bar` `#7d6a4c` -> `#c9b99a` | strip bar and brush edge test |
| LIGHT `brush_edge` `#7d4f12` -> `#e8b04b` | strip bar and brush edge test |
| DARK `brush_fill` `#43331d` -> `#9c8664` | strip/edge test and unknown-time test |
| LIGHT `unknown_time_text` `#6f5b40` -> `#9a8a70` | unknown-time test |
| DARK `group_bar` `#9c8664` -> `#3a2f22` | group bar test |
| LIGHT `group_row_hover` `#e8dcc3` -> `#c9b99a` | group bar test and panel text test |
| LIGHT `brush_fill` `#f1dca6` -> `#efe6d4` (= chrome) | `brush_fill_differs_...` |

No test still passed after its break.

## Design doc (`docs/design/v0.1-ui.md`)

New: 2.1 layout (strip row) and 2.2 height; 4.4 strip and brush (layout, context-not-result, interaction, state table: no file, loading, filtering, empty result, no usable time, one instant, unknown-time line, brush active, brush with empty result; keyboard path through the From and To fields plus a strip focus stop); 4.5 pivots write into the filter bar; 5.5 pivots; 5.6 Groups tab; 6.2 token rows (both themes); 6.3 contrast rows.

Decisions I took that the orchestrator may overrule: strip is 64 px tall and spans the table column only; groups is a fourth inspector tab; pivots live under "Find related" in the Fields tab; strip keys (Left/Right/Shift/Enter/Esc) are a proposal for the app agent; "Clear range" button wording.

## Checks

- `cargo fmt --all -- --check`, `cargo clippy -p nenrin-app --all-targets -- -D warnings`, `cargo test -p nenrin-app theme`: all pass (13 theme tests, clippy clean, fmt clean), run with the local loader.rs patch described below.
- The base commit does not compile the app: `loader.rs:99` calls `load_evtx` with 3 args, core now takes 4 (`ParserMode`). Not my file; I patched it locally to run the checks and reverted it, nothing from it is committed. The app agent's branch must carry that fix.

## Not verified

Nothing rendered; no window opened. Dimmed (60%) strip contrast not computed. Antialiased 2 px edge contrast not measured.

## Pending window run (owner on workspace 3)

After the app agent wires the tokens: `cargo run -p nenrin-app`, open a sample, both themes (Ctrl+Shift+L). Look at: bars visible on chrome and base, brush edge clearly visible against the bars, unknown-time line readable, group row hover readable, bar not mistaken for text.
