# Report: gpui-spike, M2a Part B (U0 shell and theme, U1 table polish)

Branch `claude/gpui-spike-0f9d6d`, merged from `integrate/m2a` first. Nothing pushed.

## Commits
- 821bed7 DOCS: restore M0 GPUI spike report (verbatim from my earlier write; `docs/reports/m0-gpui-spike.md`).
- 380dd3c ADD: bundle JetBrains Mono, Inter, logos and severity shapes. Fonts are OFL-1.1 from the upstream archives (JetBrains Mono v2.304, Inter v4.1; licence files read, tags, archive and file SHA-256 in `crates/app/assets/fonts/MANIFEST.toml`). Regular, Medium, Bold only. Six small severity SVGs, both logos.
- 0e07977 ADD: window shell, themes and polished table (U0, U1). `assets.rs` (embedded files, fonts), `theme.rs` (both palettes as toolkit theme JSON, install, toggle), `shell.rs` (TitleBar, empty state with logo, status bar frame), `severity.rs`, `table.rs` (columns of plan 3.2, 24 px rows, 13 px / 18 px line, zero vertical padding, amber selection bar, Time sort, tooltips, keys), `rows.rs` (plan columns, 27-char time, core `Severity`), `bench.rs` (60 s no-frame watchdog, `--out FILE`), `main.rs` (app id `nenrin`, 1000x640 minimum, args).
- b3b0abb FIX: widen Level column and draw 12 px medium headers. A screenshot showed `Information` cut at 112 px.
- 7954ca4 DOCS: record M2a table check and pending window runs (`benchmarks/m2a-table.md`, before/after PNGs).
- 16bcacc TEST: Level column holds the widest word with its shape (revert proven: fails at 112 px, passes at 120 px).

## Results
- fmt, clippy `-D warnings`, 34 tests pass (`cargo test -p nenrin-app`). Tests added: both palettes meet the plan's contrast thresholds (4.5 text and severity on every surface and the selected row, 3 for ring and control lines, WCAG method), theme JSON content, asset loading, severity words and shapes, row generator, source index and sort direction, exact truncation arithmetic, `⏎` first line, tooltip cut, TSV copy, column widths, Level fit, args, bench percentiles, warm-up and run length, thousands grouping.
- Window runs happened on the headless output `HEADLESS-2` (a headless output existed when I checked). Seen in screenshots: empty state in dark with the logo, title bar, status bar frame; the table with the eight columns, bundled fonts, severity shapes, stripes, frozen Time column and the sort icon. Descenders were clipped before and are whole after (`benchmarks/m2a-descender-*.png`).
- Bench (3 runs, headless output): first paint 0.23 to 0.27 s, peak RSS 96 MiB. Frame interval p50 37 to 38 ms. The headless output is slow for the M0 spike too (46 ms on the same output; 16.66 ms on the physical screen), so the frame target is **not measured**; see pending run 1.

## Deviations from the plan (report only, nothing in the plan was changed)
- Level column 120 px, not 112: the plan width assumed the UI font; the word is in JetBrains Mono.
- Header is 12 px Medium, not SemiBold (only Regular, Medium, Bold are bundled per the brief).
- Row cells are one cached row, not a 200-row page cache; `rows::row` builds strings per visible row. The real cache comes with U2.
- `--synthetic` flag shows the table until files open (U2); default launch is the empty state. `--bench` implies the table.
- Empty-state copy follows the plan ("Ctrl+O, or File > Open") although neither exists until U2; the Open button is disabled.
- Keys implemented: `j`, `k`, `g g`, `G`, `Ctrl+C` plus the toolkit's built-ins, all scoped to the `DataTable` context. `/`, F10, Ctrl+O, Ctrl+Shift+T belong to later slices.
- Theme switch is a text button in the title bar ("Light theme" / "Dark theme").
- `WindowBorder` is not placed by hand: `gpui_kit::open_window` wraps content in `Root`, which already applies `window_border()` (`gpui-component root.rs:802`).
- The plan's `[workspace 3 silent]` launch is rejected by this Hyprland (Lua config); I used `hl.dsp.exec_cmd("...", {workspace = "11 silent"})`, because the headless output's active workspace was 11, not 3.

## Open defect
Message column header is not drawn (cell blank, body fine). `render_th(7)` is absent from the last render; two frame-refresh workarounds did not help and were removed. Cause not found. Details in `benchmarks/m2a-table.md`.

## Pending window run
Listed with commands in `benchmarks/m2a-table.md`: physical-screen frame target, keys, selection bar, tooltip, sort click, theme switch and light screenshot, window controls under Hyprland. I did not use `wtype`: it types into whatever the compositor has focused, which is the owner's window.

## Requests to the orchestrator (files I do not own)
- `AGENTS.md` layout table: `crates/app` now has `assets.rs`, `theme.rs`, `shell.rs`, `table.rs`, `severity.rs`, `rows.rs`, `bench.rs` and `assets/` (fonts, logos, severity shapes).
- `NOTICE`: add JetBrains Mono (OFL-1.1, "Copyright 2020 The JetBrains Mono Project Authors") and Inter (OFL-1.1, "Copyright (c) 2016 The Inter Project Authors"); licence texts are in `crates/app/assets/fonts/`.
- `AGENTS.md` "Running the app window": the launch line does not parse on this Hyprland; use the `hl.dsp.exec_cmd` form above.

## Not verified
Windows (build, run, DPI), the physical-screen frame rate, all keyboard behaviour, tooltips, selection bar, sort click, theme switch and light theme appearance, and whether the title bar shows window controls on the owner's session. Build dir `~/.cache/nenrin-target-app` is now about 9.6 GB (debug, release, clippy, tests); scratch files in `~/.cache` were removed.
