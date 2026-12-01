# M1: store and filter measurements

Source: the core agent's report (2026-12-01). **Agent-reported, not re-run by the orchestrator** (the orchestrator re-ran only fmt, clippy and the 60 default tests). Machine: Intel i7-1260P, 16 threads, Omarchy, release build. Load average 1.85 to 3.1 during the runs (other agent sessions were building), so the numbers are near-quiet, not idle.

Command: `cargo test -p nenrin-core --release --test store_scale -- --ignored --nocapture`. The dataset replicates `security_big_sample.evtx` (62,031 events) to 1M and 5M rows with distinct `source_ix` and shifted timestamps. Three readings per cell.

| Metric | 1M rows | 5M rows | Gate |
|---|---|---|---|
| Build | 293 to 310 ms | 1.35 to 1.45 s | none |
| Peak RSS (`VmHWM`, whole process) | 338 to 343 MiB | 1,498 to 1,582 MiB (1.46 to 1.54 GiB) | 1.5 GiB at 5M: met only with `with_capacity`, missed without it |
| One facet (event 4624, 58,786 hits at 1M) | 3.9 to 4.0 ms | 19.5 to 19.8 ms | under 60 ms at 1M: met |
| Facets plus time range | 0.4 to 0.5 ms | 2.2 to 2.3 ms | under 60 ms at 1M: met |
| Text search `administrator` | 88.5 ms (up to 135 ms under load) | 444 to 455 ms (up to 666 ms under load) | not in the gate; slow path |

Notes:

- Facet filters use the time-sorted order for the range and scan the rest. No bitmap indexes were needed.
- Text search lowercases each surviving message into a reused buffer and runs `memchr::memmem`. A lowercased copy of the arena would add about 600 MB at 5M. An ASCII `memchr2` variant was slower (131 against 88 ms) and was reverted. Options if text search matters: a token index, a lowercased arena, or `rayon` (ask first).
- The 5M peak includes the test's own 62k base events and a transient 16-byte-per-row sort key vector (about 80 MB at 5M); it is not the store alone.
- EVTX parse throughput on the same machine today: 34.2 to 35.3 MiB/s (about 71k events/s, RSS about 4.9 MiB). The M0 commit rebuilt and measured today gives 34.4 to 34.7 MiB/s, so there is no regression; the M0 readings of 44 to 57 MiB/s were taken on a quieter machine. The 50 MiB/s target is not met today. Parallel chunk parsing (`rayon`) is the lever.
- Descending order is the same permutation reversed, so unknown timestamps come first when descending. The UI may want them last in both directions.

The orchestrator-independent audit (2026-12-01) re-measured the 1M cells and got matching hit counts and times: build 297 ms, RSS 337 MiB, one facet 3.9 to 4.1 ms, facets plus range 0.4 to 0.5 ms, text 81.6 to 82.7 ms. The 5M cells and the throughput figures remain agent-reported.
