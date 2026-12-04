# P1: core performance measurements

Agent-reported (core agent, 2026-12-04). Machine: Intel i7-1260P, 16 threads, 15 GiB, Omarchy, release profile (`[optimized + debuginfo]`), shared build folder. Load is the 1/5/15-minute average read just before each run. The app agent was building in parallel, so the load was 7 to 20 for long stretches; readings taken at that load were discarded and the runs repeated once it fell. The 1-minute load still includes this agent's own release build of the code under test, which finished about a minute before each run.

Commands:

- Store: `cargo test -p nenrin-core --release --test store_scale -- --ignored --nocapture` (each run prints three readings per filter; three runs per table).
- Store without pre-sizing: the same with `NO_RESERVE=1`.
- Parse: `cargo test -p nenrin-core --release --test evtx_throughput -- --ignored --nocapture`.

Dataset: `security_big_sample.evtx` (62,031 events, 31,526,912 bytes) replicated to 1M and 5M rows, as in `benchmarks/m1-store.md`.

## Baseline (`c7818ec`)

Store, three runs (load 4.64, 4.42, 4.23):

| Metric | 1M rows | 5M rows |
|---|---|---|
| Build (pre-sized) | 170 to 187 ms | 823 to 933 ms |
| Peak RSS, pre-sized (`VmHWM`, whole process) | 336 to 338 MiB | 1,498 to 1,500 MiB |
| One facet (event 4624; 58,786 / 293,992 hits) | 2.1 to 2.4 ms | 10.2 to 11.9 ms |
| Facets plus time range (6,205 / 29,542 hits) | 0.2 to 0.3 ms | 1.1 to 1.4 ms |
| Text `administrator` (12,108 / 59,296 hits) | 218 to 243 ms | 1,079 to 1,181 ms |

Store without pre-sizing, three runs (load 3.97, 3.73, 3.51): build 175 to 181 ms and 864 to 901 ms; peak RSS 342 to 345 MiB at 1M and **1,578 to 1,597 MiB at 5M** (gate 1.5 GiB = 1,536 MiB: missed).

Parse, three runs (load 3.20 each): **63.0, 64.7, 64.6 MiB/s** (about 130k to 134k events/s, 0.47 CPU-seconds, peak RSS 4.8 to 5.0 MiB, single thread).

Differences from the starting table, both real and both measured on this commit:

- Text search is 2.7 times slower than the M1 figure (82 ms at 1M). Messages became longer when M2 rendered the event data (215 bytes per message on average in this sample); the scan cost follows the bytes.
- Parse is 63 to 65 MiB/s, not 34. The M1 figure was taken under load; the 50 MiB/s target is already met on one thread.

## Step 2: text search

Commit "UPDATE: search text in place and in parallel". Three runs (load 2.76, 2.86, 2.86):

| Metric | Baseline 1M | After 1M | Baseline 5M | After 5M |
|---|---|---|---|---|
| Text `administrator` | 218 to 243 ms | 7.5 to 8.6 ms | 1,079 to 1,181 ms | **36.3 to 37.7 ms** |
| One facet | 2.1 to 2.4 ms | 2.4 to 2.8 ms | 10.2 to 11.9 ms | 12.6 to 13.4 ms |
| Facets plus time range | 0.2 to 0.3 ms | 0.3 ms | 1.1 to 1.4 ms | 1.3 to 1.5 ms |
| Peak RSS (pre-sized) | 336 to 338 MiB | 336 to 337 MiB | 1,498 to 1,500 MiB | 1,499 MiB |

Hit counts are identical. Gate (under 50 ms at 5M): met.

## Step 4: display position of one row

Commit "ADD: Store::position_of for the sort flip". `store_scale` now also times `Store::position_of(&all, id, Desc)` for the middle row of the unfiltered result against the old app path (`ids(Desc)` then `position`). Three runs (load 2.08, 2.08, 2.08; 5-minute 3.6):

| Metric | 1M rows | 5M rows |
|---|---|---|
| `position_of` | under 0.05 ms (prints 0.0) | under 0.05 ms (prints 0.0) |
| Allocate and scan (old flip) | 0.9 to 2.1 ms | 6.2 to 7.3 ms, plus a 20 MB transient vector |

Gate (under 16 ms at 5M): met. The other cells of these runs match step 2 (text 36.0 to 37.0 ms at 5M).

## Step 3: parallel chunk parsing

Not done. The baseline parse rate on this commit is 63.0 to 64.7 MiB/s on one thread, above the 50 MiB/s target, so the change would serve no missed target while putting event order, locators, issue counts, cancel and progress at risk. See `docs/reports/p1-core.md`.

## Step 5: 5M peak without pre-sizing

Commit "UPDATE: sort the time order in place without a key vector". `build()` sorted a 16-byte `(unknown, ts, row)` key per row (80 MB at 5M) next to the finished columns, then copied the row ids out. It now sorts the row-id vector in place, reading the keys from the columns.

Where the peak was (instrumented run, not committed): without pre-sizing the store holds 1,503 MiB before `build()` (1,423 MiB pre-sized; the difference is growth slack touched under transparent huge pages, which are `always` on this machine), and `build()` added about 95 MiB.

`NO_RESERVE=1`, three runs (load 1.55, 1.55, 1.50):

| Metric | Baseline 1M | After 1M | Baseline 5M | After 5M |
|---|---|---|---|---|
| Peak RSS, no pre-sizing | 342 to 345 MiB | 323 to 329 MiB | 1,578 to 1,597 MiB | **1,487 to 1,515 MiB** |
| Build | 175 to 181 ms | 187 to 198 ms | 864 to 901 ms | 920 to 940 ms |

Pre-sized, three runs (load 1.50, 1.50, 1.46): peak 321 to 323 MiB at 1M and 1,429 to 1,431 MiB at 5M (baseline 1,498 to 1,500); build 910 to 965 ms at 5M; text 37.9 to 39.0 ms, one facet 12.8 to 13.4 ms, facets plus range 1.3 to 1.4 ms, `position_of` under 0.05 ms.

Gate (under 1.5 GiB = 1,536 MiB at 5M without pre-sizing): met, with 21 to 49 MiB to spare. The build is 5 to 7 % slower: the sort reads its keys from two columns instead of one packed vector.
