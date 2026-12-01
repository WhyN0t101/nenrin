# Report: gpui-spike (M0 Part A), branch claude/gpui-spike-0f9d6d

## Commits
- 0e3bf50 ADD: GPUI DataTable spike with 5M synthetic rows and --bench mode
  (crates/app: gpui-kit dep, rows.rs deterministic generator + 5 tests, bench.rs, main.rs; Cargo.lock updated)
- 5f6b8e1 DOCS: record M0 GPUI table spike measurements (benchmarks/m0-table.md)

## Results (full method and commands in benchmarks/m0-table.md)
- Native Wayland: GPUI backend "Wayland"; hyprctl clients: xwayland false.
- First paint: 0.10 s release (5 runs), 0.14 s debug. PASS.
- Peak RSS: 89 MiB release, 97-98 MiB debug. PASS.
- Frame interval p95: 17.0-17.1 ms release, on 60 Hz vsync (p50 16.66). Literal gate <16 ms
  "fails" by ~1 ms but is unreachable at 60 Hz; no frame dropped. Real render cost not measured.
  Gate wording needs fixing.
- Cold first run after each build: p50 33.8 / p95 47 ms (release x2), 17.4/41 (debug). Cause unknown.
- Build: clean debug 428 s, clean release 410 s; target dir debug 3.3 GB (4.4 GB after clippy/test), release 2.9 GB.
- System packages needed: none.

## Skipped / not verified
- Windows, 150% DPI, X11 backend, manual scrolling/selection, CSD look, fractional scale, GPU driver name.
- Render cost independent of vsync. Cause of cold-run slowness.
- Single reading for build times and sizes.

## Notes
- --bench takes ~21 s and needs the window on a visible workspace (no frame callbacks otherwise, runs forever; no watchdog added).
- nenrin-core is used only to print VERSION in --bench (avoids unused-dependency warning).
- Cargo.lock changed (allowed by brief).
