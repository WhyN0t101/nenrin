# R1b app measurements

Not measured. The strip, brush and groups panel are only observable in a window, and agents
open none. Core numbers are in `benchmarks/r1b-core.md`.

What the app does differently from the core measurement: a brush change reuses the cached
histogram and runs `Store::filter_cancellable` with the range, which scans only the rows inside
the range (core `rows_in_range`), not the whole store. Any other filter change runs
`filter_with_histogram` once (plain filter cost plus about 0.4 ms for the histogram).

Pending window run (see `docs/reports/r1b-app.md`): status bar `filter N ms` while dragging at
62k and 1M must stay near the plain-filter figure of `benchmarks/r1b-core.md`; Groups tab
counting at 1M must not freeze the window; RSS in the status bar at 1M within 2 MiB of the same
set before this branch (the cache holds one `Histogram`, 1,024 `u64`).
