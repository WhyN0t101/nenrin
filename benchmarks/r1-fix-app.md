# R1 fix round: app memory (audit 8a F1)

Date: 2026-12-06. Release build (`cargo build --release -p nenrin-parser`, `cargo test -p nenrin-app --release --no-run`, announced), Linux, under `ulimit -v 12000000` and `timeout 400`. Data: 81 copies of `security_big_sample.evtx`, 5,024,511 rows.

Command (three separate processes): `cargo test -p nenrin-app --release perf_peak_rss_5m_worker -- --ignored --nocapture --test-threads=1`

The harness calls the real loader. The loader now ends in `Dataset::first`: one `filter_with_histogram` scan that makes the default result and the strip histogram together. The shell takes that histogram and starts no scan after the load (`show_loaded` no longer calls `request_filter`; the controls reset by `clear_all` ask for the filter already shown, which `strip::already_shown` answers without a scan). So the harness covers the whole post-load call order.

| Reading | Load s | UI peak MiB | Worker peak MiB | Sum MiB | Load avg (1 min) |
|---|---|---|---|---|---|
| 1 | 48.2 | 1,407 | 5 | 1,412 | 3.43 |
| 2 | 52.7 | 1,407 | 5 | 1,412 | 6.83 |
| 3 | 58.5 | 1,407 | 5 | 1,412 | 5.72 |

Gate 1,536 MiB: met with 124 MiB margin. Against the R1 figure (1,526 MiB, `benchmarks/r1-app.md`): 114 MiB lower; the gate "no more than 2 MiB over R1" is met. Caveats: the figures come from a different build than the R1 reading (other agents' changes in core), so the 114 MiB is not all this fix; the load average was above 2 (memory does not depend on it). The old order (default result, then a second scan) was not re-measured in the app harness, because the second scan lived in the shell, which no harness drives; the audit's core simulation gave +19 MiB for it. A window run (`--bench` on a 5M set, `peak_rss_mib`) is pending.
