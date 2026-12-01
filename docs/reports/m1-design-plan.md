# Report: design-plan (M1 Part B)

Branch `claude/design-plan-8ab0cc`. No push, no build, no window, nothing outside `docs/design/**` and `docs/logo-small.svg`.

## Commits
- `c2982a3` ADD: small logo mark for 16 to 32 px sizes. `docs/logo-small.svg`: 4 circles (3 wood, 1 amber) on the `#1c1814` tile. `xmllint --noout` ok; rendered at 16/32/64 px into scratchpad, rings distinguishable at 16 px.
- `290047e` ADD: v0.1 UI design plan for owner approval. `docs/design/v0.1-ui.md`, all 10 items, 12 sections.

## Contrast (WCAG 2.x, python3 script in scratchpad `contrast.py`; every text/marker pair >= 4.5:1)
Dark, on base `#1c1814` / selected `#43331d`: text `#f3e7d1` 14.42 / 9.92; text-2 `#cdb089` 8.54 / 5.88; muted `#b09f86` 6.85 / 4.71; accent `#e8b04b` 9.03 / 6.21; Critical `#ff7b6b` 6.97 / 4.80; Error `#f09a55` 7.95 / 5.47; Warning `#d9c25a` 9.93 / 6.83; Information `#7fb3d5` 7.82 / 5.38.
Light, on base `#fbf6ec` / selected `#f7e8c4`: text `#2a2118` 14.67 / 13.01; muted `#6f5b40` 6.01 / 5.33; accent `#7d4f12` 6.50 / 5.77; Critical `#b3261e` 6.07 / 5.38; Error `#964200` 6.34 / 5.62; Warning `#6e5600` 6.51 / 5.78; Information `#1f5f8b` 6.35 / 5.64.
Full 6-surface tables are in the document. Control borders 3.10 to 3.98 (>= 3). First draft failed (muted on selected 3.98); palette adjusted.

## Reuse findings
`gpui-component` already has DataTable/TableDelegate/Column (frozen, resizable, sortable), Input, Combobox (multiple, searchable), DatePicker (range, seconds only), TabBar, h_resizable, TitleBar (34 px, client-decorated Linux only), WindowBorder, StatusBar, Tooltip, Spinner, Progress, Empty, themes loadable from JSON. Missing: severity shape cell, inspector panes, Raw XML view (no XML highlighter found), j/k/g/`/` bindings, nanosecond time input. No architectural toolkit change needed. Each item has file:line in section 1.
Descender clip: derived (not measured) from line height phi=1.618 (`gpui-pre style.rs:494`) + 4 px cell padding (`sizing.rs:89`) + overflow_hidden cell (`table/state.rs:1806`). Fix: 13 px JetBrains Mono, explicit 18 px line, 0 vertical padding, 24 px row (2.9 px clearance, derived).

## Open decisions (recommendation first; D1 to D12 in section 11)
D1 row 24 px (vs 28); D2 custom TitleBar+WindowBorder (vs none); D3 JetBrains Mono + Inter, gated on licence read (vs Noto Sans / mono only); D4 single-row selection; D5 EVTX severity words; D6 Windows icon crate needs approval; D7 plain Raw XML; D8 eight default columns; D9 no layout persistence; D10 text time fields; D11 dark default + light second; D12 inspector auto-open.

## Could not verify
No window/build run: clipping amounts are derived; spike's inherited font size (14 vs 16) unknown. Inter licence and metrics not on disk; JetBrains Mono only as the Nerd Fonts patched build (OFL.txt on disk); Noto Sans Arch pkg says Apache-2.0 vs upstream OFL. Glyph coverage of shapes. Key scoping and `g g` sequences, resizable collapse, Combobox virtualisation, no flex column found. Hyprland/Windows look, 150% DPI, IME, snap layouts, rfd portal. `.ico` command not run.
