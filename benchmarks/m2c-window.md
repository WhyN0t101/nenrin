# M2c window runs (owner screen, workspace 3)

Date: 2026-12-05. Release build of `integrate/m2c` at `1f1b99b` (`cargo build --release -p nenrin-app`, 1 m 27 s), Hyprland, Wayland, 60 Hz, Intel i7-1260P, host zone `Europe/Lisbon`. The owner was present on workspace 3; the orchestrator launched with absolute paths. Data: `tests/samples/security_big_sample.evtx` (62,031 events) and 17 copies of it (1,054,527 events); fixtures `new-user-security.evtx` and `out-of-range-time.evtx`.

## Corrected `--bench` (after the bench fix, `3efb396`)

| Run | Rows | load_s | table_to_first_frame_ms | first_paint_s | frames | p50 / p95 / p99 ms | RSS MiB |
|---|---|---|---|---|---|---|---|
| 62k | 62,031 | 0.601 | 38.9 | 0.640 | 1200 | 16.67 / 16.99 / 17.17 | 116 |
| 1M | 1,054,527 | 8.052 | 25.3 | 8.077 | 1200 | 16.66 / 16.94 / 17.10 | 405 |

- 1M load (8.05 s) agrees with the library measurement of `perf_load_to_dataset` (7.7 to 8.9 s, A6-04), as it must.
- The "under 2 s to the first table" target holds for the 62k file (0.60 s); the 1M set takes 8 s to load. Frames stay at 60 Hz with p99 under 17.2 ms on the real data.
- **Earlier bench numbers were wrong.** Before `3efb396` the bench started on a synthetic 5M-row table while the loader still ran, so `load_to_table_s` (0.164 s, 0.438 s) and the frame counts of the first M2c bench runs were over synthetic rows. The same reading applies to the "Load" and frame columns of the 1M rows in `benchmarks/p1-window.md`, which were taken with the same bench code; treat them as not measured on real data.

## Interactive runs

| # | Check | Result |
|---|---|---|
| 1 | Filter at 1M: Event ID `4624`, text `logon`, Channel `Security` | 62,016, 223,635 and 1,054,527 rows; `filter 7 ms`, `12 ms`, `9 ms` (target under 60 ms); no freeze |
| 2 | Inspector and Raw XML on `new-user-security.evtx` | Fields, Provenance (path, 69,632 bytes, mtime, SHA-256 equal to `sha256sum`, "Evidence unchanged"), Raw XML (`Rendered from chunk 0, record 1`) correct; moved file shows "Source file not found" with expected path, size, SHA-256, Choose file and Verify hash |
| 3 | Window closed during the 1M load (T13) | process gone in the same 50 ms poll as the window |
| 5 | Local time (Ctrl+Shift+T) | header `Time (Local)`, +1 h shift, inspector `Local time ... (+01:00)`; 2013-10-23 is summer time in `Europe/Lisbon`, so the offset is DST-correct |
| 6 | Non-EVTX open (Ctrl+O, a PDF) | table, selection and inspector kept; red status line `... is not a readable EVTX file`, Dismiss button |
| 7 | F1: invalid Event ID `x` | message `"x" is not an event id`, table at full brightness, no "Filtering" (the slow-scan case cannot be reproduced: scans take under 15 ms; covered by unit tests) |
| 8 | F8: `out-of-range-time.evtx` | two rows show `out of range`, sorted after the valid rows; inspector: `No usable time`, `FILETIME 1000`, `Out of range: before 1677-09-21` |

## Defects found by these runs (all fixed before this file, each with a test and break proof)

1. The 150 ms slow timer set "Filtering" after a fast scan had finished (status stuck, no `filter N ms`): `0dfc87a`.
2. Raw XML stayed on "Reading the record..." after a row change with the tab open: `cb55df2`.
3. `--bench` timing over synthetic rows: `3efb396`.

## Not run or not verified

- A slow filter (over 150 ms) with dimming: no data set here is slow enough.
- Wayland only; no Windows run (planned for v0.1, U7).
- Raw XML "Choose file" on a copy was not completed by the owner (the picker opened).

## Minor items noticed (next round)

- Provenance prints `69,632 bytes (0 MB)`; the "0 MB" adds nothing for small files.
- The locator label "record N" is the chunk-internal record number; the XML's `<EventRecordID>` can differ (fixture: 1 against 111). The label should say which one it is.
- After "Verify hash" on a missing file, the pane shows a red error and loses the expected path, size and SHA-256.
