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
