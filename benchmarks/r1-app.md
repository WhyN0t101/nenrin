# R1 app measurements (A6-04, A6-07)

Date: 2026-12-05. Release build (`cargo build --release -p nenrin-parser`, `cargo test -p nenrin-app --release --no-run`, 47 s), Linux, i7-1260P, other agent sessions were running (load average in each line). Every load goes through the `nenrin-parser` worker (one worker per source file). Data: `tests/samples/security_big_sample.evtx` (62,031 events), 17 copies (1,054,527 rows), 81 copies (5,024,511 rows).

Command: `cargo test -p nenrin-app --release perf_ -- --ignored --nocapture --test-threads=1`, under `ulimit -v 12000000` and `timeout`.

## A6-04: load to table-ready dataset, back to back, load average under 2

| Set | Reading | ms | Load average (1, 5, 15 min) |
|---|---|---|---|
| 62k | 1 | 461 | 1.44 2.30 1.87 |
| 62k | 2 | 454 | 1.57 2.31 1.87 |
| 62k | 3 | 464 | 1.57 2.31 1.87 |
| 1M | 1 | 7,997 | 1.60 2.30 1.88 |
| 1M | 2 | 8,460 | 1.59 2.28 1.87 |
| 1M | 3 | 8,666 | 1.58 2.25 1.87 |

Result: the 1M readings rise 8.0, 8.5, 8.7 s while the load average stays at 1.6. The spread (0.7 s, 8 percent) is the same size as the 7.7 to 8.9 s of the in-process readings in audit 6, so "machine load" does not explain it: the load did not change between readings. Cause not found (candidates: CPU frequency or thermal state, allocator state across the three loads in one process). **A6-04 stays unexplained**; the worker path is not slower than the in-process range at 1M (8.0 to 8.7 against 7.7 to 8.9 s). The core agent's gate numbers (worker against in-process, same build) are in `benchmarks/r1-core.md`.

## A6-07: 5M peak memory with the worker path

`perf_peak_rss_5m_worker` (new, ignored): loads 81 copies, then reads `VmHWM` of the test process and, sampled every 2 ms through `HostConfig::pid_sink`, `VmHWM` of the running worker.

| Rows | Load s | UI process peak MiB | Largest worker peak MiB | Sum MiB | Load average |
|---|---|---|---|---|---|
| 5,024,511 | 45.8 | 1,522 | 5 | 1,526 | 2.36 |

Gate: 1,536 MiB. The sum is 10 MiB under it, the earlier in-process readings were 1,487 to 1,515 MiB. The worker adds almost nothing (it streams one chunk at a time and runs one file at a time), but the margin stays thin. The figure is the test binary's, which also holds the test harness, so the real app is a little lower. The sampler may miss a worker peak between two samples (2 ms), so the worker value is a lower bound; it cannot change the finding, since the UI process is 99 percent of the sum. The load average was 2.36 in this run (not under 2); the memory figure does not depend on load. CI and Windows readings are the release agent's `perf.yml` (pending CI run).
