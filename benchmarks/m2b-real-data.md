# M2b: real data in the window (slice U2)

Machine: Intel Core i7-1260P, Omarchy, Hyprland, release build. The window runs below were
done on the headless output `HEADLESS-2` (workspace 11 was the active one there) before the
owner withdrew it; no window was opened after that.

## Seen (screenshots in this folder)

| File | What it shows |
|------|---------------|
| `m2b-empty.png` | Empty state, dark theme, enabled Open button, status bar `No file open · memory … · UTC`. |
| `m2b-loading-status.png` | `security_big_sample.evtx` mid-load: `Loading 19 MB of 31 MB · 38,953 events · 0 issues` and Cancel. |
| `m2b-loaded-top.png` | `security.evtx`: title `security.evtx · 2,261 events`, eight headers incl. Message, rows from the store. |
| `m2b-two-files-top.png`, `m2b-two-files-status.png` | `security.evtx` + `Application_no_crc32.evtx`: `security.evtx +1 · 2,278 events`, `2,278 of 2,278 · memory 103 MB · UTC`, `1 issue`. |
| `m2b-header-before.png`, `m2b-header-after.png` | Message header blank (synthetic table created at start) and present after the fix. |

Counts seen: `security.evtx` 2,261 events, memory 89 MB; `security_big_sample.evtx` 62,031
events, memory 108 MB; both showed 1 issue. All Level cells read `Unknown`: Security-log
events carry EVTX level 0.

## Header defect, cause

`gpui-component` `table/state.rs:2285-2330` draws only the header columns that fit the table
bounds of an earlier frame. The synthetic table is created before the window reaches its
final size and shows no Message header; the same table created 300 ms later, and every table
created after a load, shows it. Re-rendering the table for four frames at start and after each
window resize (`refresh_header`) fixed it (`m2b-header-after.png`). A single extra notify did not.
The exact numbers inside the toolkit were not logged (private fields). A headless draw test
(`gpui-kit` `test-support`) drew all eight headers with and without the fix, so it was dropped.

## Not measured, pending window run

First paint and frame numbers for real data (three runs, report load average):

```
hyprctl eval 'hl.dispatch(hl.dsp.exec_cmd("sh -c \"timeout 90 '$CARGO_TARGET_DIR'/release/nenrin tests/samples/security.evtx --bench --out /tmp/nenrin-m2b-bench.txt\"", { workspace = "3 silent" }))'
```

`first_paint_s` there is time to the first frame after the table appears (load included);
target under 2 s. Frame intervals on the physical display should sit near 16.7 ms.

> Audit 5 note (2026-12-01): the `security_big_sample.evtx` figures (62,031 events, RSS) and the statement that two files showed 1 issue were seen in the agent's session; no screenshot or file backs them, and the issues panel screenshot does not exist yet. Treat them as unverified until the pending window runs are done.

## Orchestrator run on the owner's screen (2026-12-01, workspace 3, `eDP-1` at 60 Hz, scale 1.25)

Merged head `e12de1c` built in release; windows launched on workspace 3 and screenshotted with `grim`; the owner was watching that workspace. Load average 1.5. Interactive checks (keys, clicks, `Ctrl+O`, resize) were not run by the orchestrator; see "Still pending".

| Check | Result | Artifact |
|---|---|---|
| `nenrin security.evtx` | Title `security.evtx · 2,261 events`; all eight headers incl. Message; ascending time with the sort arrow; status bar `2,261 of 2,261 · memory 104 MB · UTC` and `1 issue` | `m2b-owner-security.png` |
| Two files (`security.evtx` and `sample_with_a_bad_chunk_magic.evtx`) | `security.evtx +1 · 2,562 events`, `8 issues`; 2,262 = 2,261 + 301 matches the core report for the bad-chunk file | `m2b-owner-twofiles.png` |
| Relative path that does not resolve (app does not start in the repo folder) | Empty state kept, red status message `Could not open: cannot read tests/samples/security.evtx: No such file or directory (os error 2)`, Dismiss button | `m2b-owner-open-error.png` |
| `--bench` with `security.evtx`, 3 runs | first paint 0.362, 0.349, 0.350 s; frame interval p50 16.67 ms, p95 16.99, 17.02, 17.02 ms, p99 17.17 to 17.37 ms; 1,200 frames; peak RSS 101 to 102 MiB; backend Wayland | `/tmp` output files (numbers copied here) |

The frame interval equals the 60 Hz refresh interval (16.67 ms) with at most 0.4 ms jitter: no dropped frames. Render cost per frame is not measured separately. Release binary size: 238 MB (plan target under 60 MB; open in `docs/findings.md`).

Observed and already tracked: Level reads `Unknown` for every Security event (level 0; audit 5 finding 14); the User column shows group names for events 4731 and 4735 (ADR-032, M2c).

## Still pending (owner or later)

Keys `j`, `k`, `g g`, `G`, `Ctrl+C`; row click and the amber bar; click the Time header and see the same event keep the bar; the issues panel (click `1 issue`); `Ctrl+O` and the Open button prompt; Cancel during `security_big_sample.evtx`; the Message header after a manual window resize; a file whose name is not UTF-8.
