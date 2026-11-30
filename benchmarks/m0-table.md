# M0 Part A: GPUI table spike

Machine: Intel Core i7-1260P (Iris Xe), 16 threads, 15 GiB RAM, Omarchy (Arch), Hyprland,
one 1920x1200@60 Hz monitor, scale 1.25. Toolchain 1.100.1, `gpui-kit =0.12.0`.
Table: `DataTable` + `TableDelegate`, 5,000,000 rows generated from the row index
(`crates/app/src/rows.rs`), 24 px rows, 6 columns, time column frozen left.

## Commands

```
export CARGO_TARGET_DIR="$HOME/.cache/nenrin-target-app"
cargo build --release -p nenrin-app
$CARGO_TARGET_DIR/release/nenrin --bench      # same for .../debug/nenrin
```

`--bench` scrolls 1000 rows per frame for 1200 measured frames (60 warm-up frames
dropped; about 21 s per run), prints the percentiles, `VmRSS`/`VmHWM` from
`/proc/self/status`, and exits. The window must be on a visible workspace, or
Wayland sends no frame callbacks and the run never finishes.

## Gate

| Metric | Gate | Release (5 warm runs) | Debug (2 warm runs) | Verdict |
|--------|------|-----------------------|---------------------|---------|
| First paint (process start to first frame) | < 2 s | 0.10, 0.10, 0.10, 0.10, 0.11 s | 0.14, 0.14 s | pass |
| Frame interval p50 | n/a | 16.66 to 16.67 ms | 16.66 ms | = 60 Hz vsync |
| Frame interval p95 | < 16 ms | 17.0 to 17.1 ms | 17.06, 17.09 ms | see note |
| Frame interval p99 | n/a | 17.1 to 17.4 ms | 17.24, 17.28 ms | |
| Peak RSS (`VmHWM`) | < 1.5 GB | 89 MiB | 97 to 98 MiB | pass, 17x headroom |

Note on p95: the monitor runs at 60 Hz, so the frame interval cannot go below
16.67 ms. Every warm run sits on vsync with at most 0.4 ms jitter, which means no
frame was dropped. Read literally, p95 < 16 ms fails by about 1 ms, but the
number measures the display, not the table. Per-frame CPU/GPU cost was not
measured; it is below 16.7 ms because no frame missed vsync. The gate needs a
rewording (for example "p95 frame interval within 1.5x the refresh interval" or a
render-cost counter) before M1.

Cold first run: the first `--bench` after each build gave p50 33.8 ms / p95 47 ms
(release, twice) and p50 17.4 / p95 41 ms (debug); every later run was on vsync.
Cause not investigated (shader or disk-cache warm-up is a guess). It is a one-off
per build in this data, but it affects "first scroll after install".

## Native Wayland

- Compositor backend reported by GPUI (`App::compositor_name`): `Wayland`, printed by `--bench`.
- `hyprctl clients -j` while the window was open: title `Nenrin`, `xwayland: false`, `mapped: true`.
- `WAYLAND_DISPLAY=wayland-1` and `DISPLAY=:0` were both set, so the check is the
  client list, not the environment.
- Not checked: client-side decorations look, fractional-scale sharpness, GPU driver
  name (ADR-026 items). Only the XWayland question is answered.

## Build

| Item | Value |
|------|-------|
| Clean debug build (`cargo build -p nenrin-app`, sources already downloaded) | 428 s |
| Clean release build | 410 s |
| `nenrin-target-app` after debug build | 3.3 GB |
| `nenrin-target-app/release` after release build | 2.9 GB |
| System packages needed | none (`cmake`, `clang`, `pkg-config` were already installed) |

Single readings for build times and sizes. The debug size grows to about 4.4 GB once
`clippy` and `test` artifacts are added.

## Not verified

- Windows (build or run), 150% DPI, X11 backend.
- Interactive scrolling by hand, selection, column resize.
- Per-frame render cost independent of vsync.
