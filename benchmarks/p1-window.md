# P1 window runs (owner screen, workspace 3)

Date: 2026-12-05. Commit `8e8eb60` on `integrate/p1`, release build (`cargo build -p nenrin-app --release`, 1 m 28 s). Hyprland, Wayland, 60 Hz, Intel i7-1260P. Launched by the orchestrator with `hyprctl eval "hl.dispatch(hl.dsp.exec_cmd('timeout N <bin> <absolute paths> --bench --out <file>', { workspace = '3 silent' }))"` after the owner confirmed workspace 3. Load average (1 min) recorded before each run.

## `--bench` runs

| Run | Rows | Load | first_paint_s | p50 ms | p95 ms | p99 ms | RSS MiB |
|---|---|---|---|---|---|---|---|
| big 1 | 62,031 | 7.16 | 0.318 | 16.66 | 17.03 | 17.20 | 121 |
| big 2 | 62,031 | 5.17 | 0.171 | 16.66 | 17.00 | 17.18 | 114 |
| big 3 | 62,031 | 3.61 | 0.173 | 16.67 | 17.00 | 17.23 | 115 |
| 1M 1 | 1,054,527 | 2.97 | 0.175 | 16.66 | 16.96 | 17.12 | 400 |
| 1M 2 | 1,054,527 | 2.36 | 0.169 | 16.67 | 16.95 | 17.11 | 397 |
| 1M 3 | 1,054,527 | 1.87 | 0.186 | 16.67 | 16.91 | 17.04 | 400 |
| 5M 1 | 5,272,635 (requested) | 1.48 | 0.175 | 16.67 | 16.83 | 16.91 | 838 (load not finished) |

1M is `security_big_sample.evtx` passed 17 times; 5M is the same file 85 times.

Reading:

- Frame pacing holds 60 Hz at every size: p99 at most 17.23 ms, no frame near 33 ms.
- `first_paint_s` is the first frame of the window, not of the loaded table: `--bench` starts measuring at once and does not wait for the load. At 5M the 1,200 frames (20 s) ended before the load did, so its RSS (838 MiB) is mid-load. The 1M and big-sample frames mix loading and table frames. Load to first table frame is therefore **not measured** (new finding P1-W1).

## Level 0 wording

`benchmarks/p1-window/level0-tooltip.png`: Security events show "Information"; hovering the Level cell shows "Information (EVTX level 0, LogAlways)". Status bar: 62,031 of 62,031, memory 117 MB, UTC, 1 issue.

## Not run

- RSS after reopen with the window (pending run 4): needs the owner to drive Ctrl+O and Cancel; the no-window figures are in `benchmarks/p1-app.md` and the plateau is owner-accepted.
- 5M table frames and load to first table frame: blocked by P1-W1.
