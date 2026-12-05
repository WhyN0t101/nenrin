# R1 fix round brief (audits 8a and 8b)

Status: owner chose "everything including deferred items" on 2026-12-05. `integrate/r1` holds R1 and R1b plus both audit reports. Rules in `AGENTS.md` and "Rules for this round" of `docs/briefs/r1-release-brief.md` apply. Read your findings in full first: `docs/audits/audit-8a-r1b.md` (F1 to F12) and `docs/audits/audit-8b-r1.md` (W1 to W12, N1 to N6). Evidence and suggested fixes are there; judge them, do not copy blindly. Every fix gets a test that fails without it and a break proof; every finding gets a line in your report: fixed (commit), not fixed (reason), or needs an owner decision.

Verdicts so far: no proven blocker. Conditional blocker 8a F1 (second full scan after load, +19 MiB at 5M against a 2 MiB growth gate; app-side 5M peak 1,526 MiB against the 1,536 MiB gate). Majors: 8a F2, 8b W1.

## Core agent (`feat/r1-fix-core`)

Files: `crates/core/**`, `crates/parser/**`, `docs/reports/r1-fix-core.md`, `benchmarks/r1-fix-core.md`. Not `crates/app/**`.

1. **W1 (major):** `Drop for Worker` must not hang when the reader thread is blocked in `send` on a full channel (drop the receiver first, or drain, then join). Test with a fake worker that sends an unexpected message and then at least 64 more frames, under a timeout.
2. **W2:** bound every untrusted count by `bytes left / smallest element size`, not by bytes left. Test: a 16 MiB `Done` frame claiming 16.7 M issues is a typed error without a large allocation (run under `ulimit -v`).
3. **W4:** test that a Hello with another `parser_version` is `WorkerProtocol` (fake worker script).
4. **W5:** the overwrite rule must hold at the rename: create the output with an exclusive-create (or re-check immediately before the rename and rename without replacing), and with `overwrite: true` never delete the old output before the new one is in place. Tests for both orders.
5. **W6:** the manifest records per source status and issue counts, so a partial source is visible in the export. Literal-expected test with a partial source.
6. **W7:** a wall-clock bound on the worker: no Hello within a stated time, or no message for a stated time during a request, kills the worker and reports a typed issue (new `IssueCode`, plain-words `Display`). Pick the times by measurement (the slowest legitimate chunk) and state them. Also set no-new-privileges on Linux if the approved `rustix` feature set allows it without a new dependency or feature; otherwise record it as not done with the reason.
7. **W9:** `partial()` honours the cancel flag and does not turn a missing file into a failed load; a growing file does not make the read endless.
8. **N1:** make the memory-cap test deterministic (2 MiB cap or a script that allocates on purpose); keep SIGABRT mapping but say in the issue detail when the cause is only inferred.
9. **N2:** an unparsable or missing `--memory-limit=` makes the worker exit with `EXIT_LIMIT`. **N3:** the host clamps worker strings to `MAX_MESSAGE_CHARS`. **N4:** strip U+200E, U+200F, U+202A to U+202E and U+2066 to U+2069 in CSV only; JSONL keeps the raw value (ADR-018 amendment line goes in your report for the orchestrator; do not edit the ADR).
10. **W12:** add the distribution-group ids 4744 to 4753 and 4760 to 4764 to the ADR-032 table with one literal test per id; take the field names from the Microsoft event definitions and name the source in the report.
11. **8a F10:** make documentation and code agree on the order of rows without an instant (by row or by `(ts, row)`); add a test with `i64::MIN` and `i64::MAX` sentinels. **8a F12:** benchmark `group_counts` with 100k distinct users and shuffled time order; report the numbers.
12. **8a F9 and F5 (core side):** only if a fix belongs in core; otherwise say so.

## App agent (`feat/r1-fix-app`)

Files: `crates/app/**` except `theme.rs`, `docs/reports/r1-fix-app.md`, `benchmarks/r1-fix-app.md`. Not `crates/core/**`.

1. **F1 (conditional blocker):** one scan after load. Build the first result through the histogram path (or drop the default result before the extra scan); keep one 20 MB result alive at 5M. Prove it: extend the 5M app-side measurement so the peak after load is measured with the real call order, three readings, release build announced; the gate is no more than 2 MiB over the R1 core figure and total under 1,536 MiB with margin stated. If the app cannot be measured without a window, measure the same core calls in the same order and say so.
2. **F2 (major):** "Clear" and "Clear all" refilter: emit `Changed` explicitly when the form changed, as `set_form` does, with a pure test that fails without it.
3. **F3:** reset `group_track` and stop a running group count on `show_loaded`. **F4:** a scan in flight when the zone toggles must not rebuild the dataset with the old zone or sort flag. Tests for both.
4. **F6:** a test that pins the inclusive end of the brush marker (a span of a few nanoseconds). **W3:** a test that `rawxml::load` uses `ParserMode::Worker` (a `host_config` whose worker path does not exist must give the worker-not-found sentence).
5. **F11:** a result arriving mid-drag does not cancel the drag; the empty strip state offers "Clear range" when a range is set.
6. **F5:** the repeated fall-back hour: decide with evidence whether the brush can name the second instant without a design change; if not, state the limit in the strip words when a brush falls in a repeated hour. If a design change is needed, stop and ask.
7. Window checks that the fixes add go into **pending window run** with command and what to look for (Clear all refilters; reopen during a group count; zone toggle during a scan).

## Release agent (`feat/r1-fix-release`)

Files: `.github/workflows/release.yml`, `.github/workflows/perf.yml`, `scripts/**`, `docs/windows-run-checklist.md`, `docs/reports/r1-fix-release.md`.

1. **W10:** make the checksum step fail when `dist/` holds a file that `SHA256SUMS` does not list, and make a re-run of only the `sums` job safe (the earlier `nenrin-SHA256SUMS` artifact must not be hashed into itself). Show the logic with a local dry run of the shell part on a scratch directory.
2. Add to `docs/windows-run-checklist.md` the Job Object checks that audit 8b W8 says cannot be proven by reading: stray worker after closing the app, worker killed in Task Manager, the window between spawn and assign (record, do not fix).
Pinning actions by SHA (N6) is done by the orchestrator after this merge; do not touch the `uses:` lines.

## Orchestrator (not an agent)

W11 stale text (README, docs/09 §3, ADR-025 body), 8a F7 (ADR amendment recording R1b), 8a F8 (`theme.rs` dead-code allows), N6 SHA pins, ADR-018 and ADR-032 lines from the core report, the findings ledger, merge, CI dispatch.

## Done when

fmt, clippy `-D warnings` and `cargo test --workspace` pass on the merged result; every finding has a line in a report; every new test has a break proof; the 5M memory gate is measured and met; no new dependency; reports committed. Commit format `TYPE: summary`, no trailers; never push; do not end your turn while a build, test or benchmark runs; run new tests under `ulimit -v` and `timeout`; never wait with `pgrep -f`.
