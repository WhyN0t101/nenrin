# R1b core: histogram, filter_with_histogram, group_counts at 5M

Machine: Linux 7.3.6, 16 threads, rustc 1.100.1. **Release build, announced**: built for this
measurement only. Command (under `ulimit -v 16000000`, `timeout 580`):
`cargo test -p nenrin-core --release --test store_scale r1b -- --ignored --nocapture --test-threads=1`.
Data: `security_big_sample.evtx` replicated to 5,000,000 rows (time-ordered, like a real
file; random row order was not measured). Other agent sessions were running: load average
(1 min) 2.4 to 2.7 over both runs. Three readings in ms per row, run 1 (quiet) first.

| Call | Readings run 1 (ms) | Readings run 2 (ms) | Gate | Result |
|------|--------------------|--------------------|------|--------|
| `histogram`, 1024 buckets, full result | 0.7, 0.6, 0.4 | 0.8, 0.7, 0.4 | under 1 ms | met |
| `filter`, no constraint | 21.9, 23.0, 22.1 | not shown | baseline | |
| `filter_with_histogram`, no constraint | 22.3, 22.4, 22.6 | 31.4, 31.4, 31.4 | plain + 2 ms | met in run 1 (+0.3); run 2 load-shifted, plain not printed |
| `filter`, event 4624 | 13.8, 13.9, 13.8 | not shown | baseline | |
| `filter_with_histogram`, event 4624 | 14.2, 14.2, 14.0 | 20.0, 19.7, 19.9 | plain + 2 ms | met in run 1 (+0.4) |
| `filter`, 10% time range | 2.3, 1.9, 1.7 | 3.1, 2.7, 2.4 | baseline | |
| `filter_with_histogram`, 10% time range | 22.6, 22.9, 22.7 | 33.0, 33.0, 32.8 | plain + 2 ms | **missed**, see below |
| `group_counts` Level | 11.0, 10.3, 10.2 | 15.2, 15.5, 15.0 | under 50 ms | met |
| `group_counts` EventId | 11.0, 10.8, 10.9 | 16.0, 15.9, 16.1 | under 50 ms | met |
| `group_counts` Channel | 10.7, 10.3, 10.3 | 15.4, 15.5, 15.6 | under 50 ms | met |
| `group_counts` Provider | 10.8, 10.6, 10.8 | 15.4, 15.4, 15.0 | under 50 ms | met |
| `group_counts` Computer | 10.7, 10.7, 10.7 | 14.8, 14.9, 14.8 | under 50 ms | met |
| `group_counts` User | 8.0, 8.3, 8.2 | 11.2, 11.1, 11.1 | under 50 ms | met |

Run 2 was slower across the board (same code, higher load), so compare within a run.

## The miss: a narrow brush

`filter_with_histogram` scans with `time_range` removed (brief item 2), so with a 10 percent
range it costs a full scan (about 22 ms) where plain `filter` binary-searches to the range
first (about 2 ms): +21 ms, over the +2 ms target. With no time range, or when the range does
not shorten the scan, the overhead is 0.3 to 0.4 ms. The cost is inherent to the design (the
histogram needs the whole distribution). The app can avoid paying it on every brush change by
keeping the wide result and narrowing it again; that needs a core call that narrows an
existing result. Not added: not in the brief. Orchestrator decision.

## Peak RSS (`VmHWM`, MiB), run 2

| Stage | Peak |
|-------|------|
| store built plus one full `filter` held | 1442 |
| after 3 x `histogram` | 1442 (+0) |
| after 3 x plain full `filter` (a second 5M-id result, 20 MB, already in R1) | 1461 |
| after 3 x `filter_with_histogram` | 1461 (+0 over plain `filter`) |
| after all `group_counts` and ranged filters | 1462 |

`histogram` and `group_counts` add no measurable memory (a few hundred bytes to kilobytes).
`filter_with_histogram` narrows in place and adds no peak over `filter`. Gate (growth at most
2 MiB from R1b code): met, +0 to +1. The 19 MiB step is the existing plain `filter` holding a
second result next to `all`, not R1b.
