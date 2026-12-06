# R1 fix round, core: worker silence and group cardinality

Machine: Linux 7.3.6, 16 threads, rustc 1.100.1. Other agent sessions were running (load average
1.2 to 3.4). Test harness runs under `ulimit -v` and `timeout`.

## Worker silence (W7)

Measured with a temporary counter in `host::run` (removed afterwards, not committed): the longest
wait between two messages from a real worker, and the whole run, on `security_big_sample.evtx`
(30 MB, 62,031 events, hashing of the whole file included). Command:
`cargo test -p nenrin-parser --test load_gate -- load_gate_timing --ignored --nocapture`
(dev profile of this workspace, which is optimised).

| Reading | Longest gap | Whole run |
|---------|-------------|-----------|
| 12 runs | 21.0 to 22.1 ms | 0.70 to 0.72 s |

Small fixtures: 0.6 to 0.9 ms. Chosen limits (`host::HELLO_TIMEOUT`, `host::SILENCE_TIMEOUT`):
**Hello 10 s, silence 60 s**; silence is about 2,700 times the measured worst case, and a Hello arrives within a millisecond of the start. Both are fields
of `HostConfig`, so a test can shorten them.

## `group_counts` with high cardinality (8a F12)

**Release build, announced**: built for this measurement only. Command (under `ulimit -v 16000000`,
`timeout 580`): `cargo test -p nenrin-core --release --test store_scale r1_fix_cardinality -- --ignored --nocapture --test-threads=1`.
Data: 5,000,000 rows, 100,000 distinct users (`userN`) and 100,000 distinct computers, `limit`
50. "Shuffled" means the time order is a permutation of the row order, so the display order
reads the columns at random. Three readings in ms, load average 1.2 to 2.0.

| Call | Time-ordered (ms) | Shuffled (ms) | Gate 50 ms |
|------|-------------------|---------------|-----------|
| `group_counts` User | 39.3, 37.8, 36.2 | 92.5, 94.2, 94.6 | ordered met (tight), **shuffled missed by about 2x** |
| `group_counts` Computer | 37.3, 37.3, 37.3 | 98.3, 98.7, 98.9 | same |
| `histogram` 1024 buckets | 0.9, 0.7, 0.4 | 1.0, 0.9, 0.3 | met |

Peak RSS 1,114 MiB (ordered store) and 1,211 MiB (shuffled store, both stores alive in
sequence). The cost is the random reads of the user and computer columns in display order
(`FilterResult::ids` is in display order, not row order), not the hash map. No code change was
made (not requested); see the report for the owner decision.
