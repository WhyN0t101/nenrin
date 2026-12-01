# M2a: polished table and window shell (slices U0, U1)

Machine: Intel Core i7-1260P (Iris Xe), Omarchy, Hyprland, `gpui-kit =0.12.0`, release build.
Window runs used the **headless output `HEADLESS-2`** (1920x1080, scale 1.25), because the
owner's screen was not available. The active workspace on that output was **11**, not 3
(`hyprctl monitors`, `hyprctl workspaces`); runs were launched with
`hl.dsp.exec_cmd("sh -c '...'", {workspace = "11 silent"})` (this Hyprland uses the Lua config,
so the `[workspace 3 silent]` rule syntax of `AGENTS.md` is rejected) and captured with
`grim -o HEADLESS-2`.

## Descender check (brief item 3)

Same rows, same window, before and after. Row height 24 px in both. After: 13 px
JetBrains Mono, 18 px line height, zero vertical cell padding (plan section 3.1).

| Before (M0 spike, commit 5f6b8e1) | After (this branch) |
|-----------------------------------|---------------------|
| ![before](m2a-descender-before.png) | ![after](m2a-descender-after.png) |

Before: the tails of `p` in `svc-backup` and of `j` in `jdoe` are cut off at the row edge.
After: `p`, `j`, `,` are whole in every visible row. The images are 2x nearest-neighbour
crops of `grim` screenshots at scale 1.25. Read by eye only; no pixel measurement.

## Frame numbers

Command (three runs, one after another, window on `HEADLESS-2`):

```
hyprctl dispatch "hl.dsp.exec_cmd(\"sh -c 'timeout 90 $CARGO_TARGET_DIR/release/nenrin --bench --out FILE'\", {workspace = \"11 silent\"})"
```

Load average before the runs: 2.7 (a release build had just finished; the 15-minute figure was 7).

| Run | First paint | Frame p50 | p95 | p99 | Peak RSS |
|-----|-------------|-----------|-----|-----|----------|
| 1 | 0.265 s | 38.34 ms | 47.08 ms | 48.75 ms | 96 MiB |
| 2 | 0.232 s | 37.30 ms | 41.85 ms | 44.68 ms | 96 MiB |
| 3 | 0.268 s | 38.07 ms | 42.06 ms | 47.18 ms | 96 MiB |

Control, same output and session, one run of the M0 spike binary (commit 5f6b8e1):
first paint 0.080 s, p50 46.41 ms, p95 48.79 ms, p99 49.18 ms, peak RSS 88 MiB.

**Reading.** First paint (under 2 s) and peak RSS (under 1.5 GB) pass. The frame interval
does **not** show the display rate here: the headless output delivered frames at about
38 to 46 ms for both the polished table and the M0 spike, while the M0 spike measured
16.66 ms on the physical 60 Hz screen (`m0-table.md`). So the polished table is not slower
than the spike on the same output, but the "within 1.5x the refresh interval" target is
**not measured**. It needs a run on the physical screen (pending below).

## Pending window run (needs the owner's screen or input focus)

These could not be done: there is no safe way to send keys (`wtype` writes to whichever
window the compositor has focused, which is the owner's), and the physical output is the
owner's.

1. Frame target on the physical screen, three runs, workspace visible:
   `hyprctl dispatch "hl.dsp.exec_cmd(\"sh -c 'timeout 90 $CARGO_TARGET_DIR/release/nenrin --bench --out /tmp/nenrin-bench.txt'\", {workspace = \"3 silent\"})"`
   with workspace 3 on a visible output; expect p50 near 16.67 ms and p95 under 25 ms.
2. Keys with the table focused: `j`, `k`, `g g`, `G`, `PageUp`, `PageDown`, `Home`, `End`,
   `Esc` (clear selection), `Ctrl+C` (clipboard holds 8 tab-separated fields). Launch:
   `nenrin --synthetic`.
3. Selection: click a row; the 2 px amber bar and the selected background show on that row only.
4. Tooltip: hover a truncated Provider or User cell for 500 ms; none on the Time column.
5. Time sort: click the Time header; the first row becomes the last synthetic row, unknown
   times (none in synthetic data) are not relevant yet.
6. Theme switch button in the title bar, then a screenshot of the light theme
   (`Nenrin Light` palette, plan section 6.2).
7. Window controls: the title bar draws none on this headless Hyprland session (tiled); check
   on the owner's session whether Hyprland answers client side and the drag area works.
8. Text keys do not fire inside a text input: no input exists yet (slice U3).

## Known defect

The **Message column header is not drawn** (the 560 px cell is blank). `render_th(7)` runs in
the first renders and is absent from the last one, so the toolkit's header virtualisation
drops the last column in the settled layout. Tried and not effective: one extra frame after
the first, and a notify after window resize (both removed). Cause not found; the body cells
of the column are fine. Next step: read `calculate_visible_leaf_col_range` against a logged
`bounds`, or draw the header ourselves.
