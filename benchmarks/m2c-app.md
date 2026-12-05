# M2c app measurements

Release build, announced: `cargo test -p nenrin-app --release perf_load_to_dataset --no-run` (33 s, shared target folder). Machine: owner's, other agent sessions running; load average at each reading is printed in the table. Nothing here needed a window.

## A6-04: 1M load, two identical runs back to back

Command: `cargo test -p nenrin-app --release perf_load_to_dataset -- --ignored --nocapture --test-threads=1`, run twice in a row on the same binary, load average 1.57 to 1.75 (under 2, the audit's condition).

| Set | Run 1 (ms) | Run 2 (ms) |
|-----|-----------|-----------|
| Big sample, 62,031 rows | 449, 459, 443 | 491, 488, 485 |
| 1M set, 1,054,527 rows | 7,718, 7,879, 7,950 | 8,644, 8,925, 8,724 |

Reading: within one run the three readings differ by 3 % at 1M; between two runs of the same binary at the same low load they differ by 10 to 12 %. The P1 before/after delta (8,133 to 8,448 against 7,798 to 8,084 ms, about 4 to 5 %) is smaller than this run-to-run spread, so it cannot be told apart from noise with these tools. A6-04 stays **unexplained, not caused by the change** rather than "explained by machine load": the two commits were not built and compared back to back (not done, two extra release builds), and load was 1.6 to 1.8 in both runs, so load alone does not explain the 10 % gap either.

## `--bench` first frame (P1-W1)

Not measured: it needs a window. See "Pending window runs" in `docs/reports/m2c-app.md`. The report now prints `load_to_table_s` (process start to the table existing, which is the end of the load) and `table_to_first_frame_ms`, next to the existing `first_paint_s` and frame count.
