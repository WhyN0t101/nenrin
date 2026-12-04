# P1 app: load path and memory (no window)

Machine: the owner's workstation, release profile, shared target `~/.cache/nenrin-target`.
Other agents were building on the same machine; the load average is given per reading.
Release builds were used for every number here (announced in `docs/reports/p1-app.md`).

Harness: `crates/app/src/loader.rs`, module `tests::perf` (ignored tests).

```
export CARGO_TARGET_DIR="$HOME/.cache/nenrin-target"
cargo test -p nenrin-app --release perf_ -- --ignored --nocapture --test-threads=1
```

Data: `tests/samples/security_big_sample.evtx` (62,031 events, 30.1 MiB) and the "1M set",
the same file passed 17 times to `load_evtx` (1,054,527 rows, distinct `source_ix`).

## Load: `load_evtx` start to table-ready `Dataset`

The timer starts before `loader::spawn` and stops when a `Dataset` (store plus full-result
order) exists. The poll loop of the harness sleeps 1 ms; the shell polls every 100 ms
(`LOAD_POLL`), which is unchanged.

| Set | Before (`c7818ec`) | Load avg (1 min) | After (`12c0643`) | Load avg (1 min) |
|-----|--------------------|------------------|-------------------|------------------|
| big sample | 645, 615, 608 ms | 8.06 | 502, 498, 479 ms | 4.14 |
| 1M set | 8,084, 7,965, 7,798 ms | 7.13, 6.64, 5.77 | 8,448, 8,133, 8,405 ms | 3.74, 3.60, 3.20 |

Of that, the step on the UI thread (`Dataset::new`, a copy of the full time order):

| Set | Before: UI thread | After: UI thread |
|-----|-------------------|------------------|
| big sample | 1.1, 0.7, 0.7 ms | none (built on the loader thread) |
| 1M set | 8.3, 9.3, 6.4 ms | none (built on the loader thread) |

Reading: the total is the core loader (parse and store build), more than 99 % of it; the
before/after totals differ by machine load, not by the change. The change removes the only
app work between the loader and the table from the UI thread, which at 1M rows was half a
60 Hz frame. No other copy exists on the path: the store moves through the channel inside an
`Arc<Dataset>` and the table holds a clone of that `Arc`.

## Memory: VmRSS from `/proc/self/status`

Same harness, 1M set. "Second open" keeps the first dataset alive until the second one
arrives, then drops it, as the shell does. The cancel fires 500 ms into a third load.

| Step | Default glibc | `GLIBC_TUNABLES=glibc.malloc.mmap_threshold=131072` |
|------|---------------|------------------------------------------------------|
| start | 4 MiB | 4 MiB |
| after open | 330 MiB | 311 MiB |
| after second open | 371 MiB | 301 MiB |
| after cancelled open | 371 MiB | 301 MiB |
| after opens 3, 4, 5, 6 | 494, 535, 559, 559 MiB | 311, 302, 310, 301 MiB |
| after close (dataset dropped) | 289 MiB | 6 MiB |

Load average 3.38 (default run) and 2.89 (tunable run). A second default run read 323, 380,
381, 492, 482, 546, 563 and 244 MiB for the same steps.

Reading: no growth comes from the app. With a fixed mmap threshold every open returns to
about 305 MiB and closing returns to 6 MiB, so every byte is freed. With glibc defaults the
first free of a large mmapped block raises the dynamic mmap threshold, later large vectors
then live in the heap arenas, and freed arena memory is kept by the allocator: RSS climbs to a
plateau of about 560 MiB at 1M rows (about 1.8 times one dataset) and stays there. A cancelled
open adds nothing measurable.

The fix is outside what this round may do alone: either one `mallopt(M_MMAP_THRESHOLD, ...)`
call at start (needs an `unsafe` FFI exception; the crate forbids `unsafe`) or the tunable in
the launcher environment. Accepted by the owner (2026-12-04): no `mallopt`, the plateau stays.

## Sort flip: selected row's new position, 1M rows

`TimelineDelegate::set_dir` on a 1,000,000-row dataset with a selection, timed over a
Desc and back to Asc flip, halved. Release build.

```
cargo test -p nenrin-app --release perf_flip -- --ignored --nocapture
```

| | Readings | Load avg (1 min) |
|-|----------|------------------|
| Before (full-order copy and linear scan) | 1.438, 0.923, 0.885 ms | 0.56 |
| After (`Store::position_of`, binary search) | 1.55, 0.17, 0.15 µs | 2.82 |

The first reading of each includes a cold cache. 5M was not measured: the app test
dataset is built through `StoreBuilder` and the core benchmark (`benchmarks/p1-core.md`)
covers the method at scale.
