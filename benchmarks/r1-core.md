# R1 core: load gate and worker limit measurements

Machine: Linux 7.3.6, 16 threads, rustc 1.100.1. Release build (`--release`, announced: built for
this measurement only). Harness: `crates/parser/tests/load_gate.rs`, run with
`cargo test -p nenrin-parser --release --test load_gate -- --ignored --nocapture --test-threads=1`.
Sample: `security_big_sample.evtx` (62,031 events); the 1M set is 17 copies (1,054,527 rows), the
5M set 80 copies (4,962,480 rows). Load time is `load_evtx_with` to a complete store (no UI).

## Timing, three readings each, load average printed at each reading

| Set | Mode | Readings (s) | Mean (s) | Load avg (1 min) |
|-----|------|--------------|----------|------------------|
| 62k | in-process | 0.50, 0.49, 0.48 | 0.49 | 2.12 |
| 62k | worker | 0.52, 0.51, 0.51 | 0.51 | 2.12 |
| 1M | in-process | 8.40, 8.35, 8.39 | 8.38 | 2.19 to 2.26 |
| 1M | worker | 8.79, 8.89, 8.95 | 8.88 | 2.17 to 2.62 |

Gates: 62k under 2 s: met (0.51 s). 1M worker slowdown at most 25 percent: met, +6.0 percent
(8.88 against 8.38). The load average was a little above the "under 2" target (2.1 to 2.6)
because other agent sessions were running; both modes ran back to back under the same load.
The worker is not slower by more than the noise at 62k (0.02 s).

## Peak memory at 5M (worker path)

One reading: 4,962,480 rows in 40.7 s, load avg 1.54. UI process peak (`VmHWM`) 1,368 MiB,
worker peak 4 MiB (sampled every 20 ms from `/proc/<pid>/status`), sum 1,373 MiB. Gate 1.5 GiB
(1,536 MiB): met, 163 MiB of headroom. The worker holds no dataset, so the UI process is the
whole cost.

## Choice of limit: `RLIMIT_DATA`

`RLIMIT_AS` counts reserved address space (thread stacks, allocator arenas, mapped code), which
can pass 2 GiB with little real use once the parser uses threads. `RLIMIT_DATA` counts the heap and
private writable mappings, which is what the cap is meant to bound. Measured on the worker with
the 62k sample (output 24 MB, full run):

| Limit | Result |
|-------|--------|
| `ulimit -v` (AS) 64 MiB to 2 GiB | completes |
| data 3 MiB | abort at start (exit 134) |
| data 4 MiB | abort near the end (exit 134, 24,156,642 of 24,156,833 bytes written) |
| data 8 MiB and above | completes |

So the worker needs roughly 4 to 8 MiB of heap for this file; the 2 GiB cap leaves a factor of
over 250. A failed allocation aborts the Rust worker with SIGABRT; the host reports SIGABRT as
a memory-limit kill (see the report for the caveat). `a_worker_over_its_memory_cap_is_reported_as_a_memory_limit`
uses the 4 MiB cap on this file.
