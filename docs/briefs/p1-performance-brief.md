# P1 brief: performance round

Status: approved for work (owner, 2026-12-04: decisions 1 to 3 as recommended: `rayon` allowed; text search measured both ways, token index first; level 0 reads "Information" with "LogAlways" in the tooltip). `main` (`0d0cd73`) holds M0 to M2b plus the lean pass. Rules in `AGENTS.md` apply, including Testing rules, the shared build folder and "Running the app window".

## Goal

Make the existing features faster and lighter, measured before and after, without changing behaviour. No new features. Every change starts from a number and ends with a before/after table; a gain that cannot be measured is reported as a negative result and not committed.

## Measured starting points

| Area | Now | Target | Source |
|---|---|---|---|
| Text search | 82 ms at 1M, 444 ms at 5M | under 50 ms at 5M (filter gate) | `benchmarks/m1-store.md`, audit 3 |
| EVTX parse | 34 MiB/s, single thread | 50 MiB/s | `docs/reports/m1-core-store.md` |
| Facet and time filters | 4 ms and 0.5 ms at 1M; 20 ms and 2 ms at 5M | keep | `benchmarks/m1-store.md` |
| Peak RSS at 5M | 1.46 to 1.54 GiB (whole test process) | under 1.5 GiB without pre-sizing | `benchmarks/m1-store.md` |
| Sort flip (`position_of`) | allocates and scans all rows; not measured | under one frame (16 ms) at 5M | audit 5 finding 8 |
| App load of `security_big_sample.evtx` (62k events) | not measured | under 2 s to the first table | brief M2b |
| App first paint, frames, RSS | 0.35 s, 60 Hz with no drops, 101 MiB (2,261 events) | keep; measure at 1M and 5M | `benchmarks/m2b-real-data.md` |

## Decisions needed from the owner before work starts

1. **`rayon` for parallel EVTX chunk parsing** (one new dependency, already in the lock through other crates). Recommended: yes, behind the same per-chunk panic guard, with ordered output.
2. **Text search strategy.** Recommended: a lowercased message copy built at load (about 600 MB more at 5M, so it must fit the 1.5 GiB gate) only if the cheaper option fails: a token index over lowercase words with a substring fallback on candidates. The agent measures both on the 1M and 5M sets and the owner picks.
3. **Level 0 wording** (all Security events show `Unknown` today). Recommended: "Information", with "LogAlways" in the tooltip, as Windows Event Viewer shows. This is a one-line app change and can ride in this round.

## Part A: core performance (core agent)

Files: `crates/core/**`, `crates/core/tests/**`, `benchmarks/p1-core.md`, `docs/reports/p1-core.md`.

1. Baseline: run `store_scale` (1M and 5M) and `evtx_throughput` three times each on a quiet machine (load under 2, recorded) and commit the numbers.
2. Text search to the gate, per decision 2.
3. Parallel chunk parsing, per decision 1, keeping event order, locators, issue counts and the panic guard identical (the golden and hostile tests must pass unchanged).
4. A store method that returns the display position of one row id without allocating all rows (for the sort flip).
5. Memory: find the 5M peak without pre-sizing; cut copies and transient vectors.

## Part B: app performance (app agent)

Files: `crates/app/**`, `benchmarks/p1-app.md`, `docs/reports/p1-app.md`.

1. Use the new core position method for the sort flip; measure the flip at 1M and 5M in a unit benchmark.
2. Load path: time from file open to the first table frame for `security_big_sample.evtx` and a replicated 1M set; remove copies between the loader thread and the table.
3. Memory after open, after a second open, and after cancel (audit 5 finding 13).
4. Level 0 wording, if approved.
5. Every window measurement is listed as a pending window run; the orchestrator runs them on workspace 3 with the owner present.

## Rules for this round

- Three readings per number, with the load average; same machine, same build profile (release), same data.
- Behaviour must not change: the oracle, golden and hostile tests pass unchanged; any changed test needs a break proof.
- One shared build folder (`~/.cache/nenrin-target`); release builds only for measurements, announced in the report.

## Done when

Every row of the starting table has an after value or a reason; the gates hold; reports and benchmark files are committed; a comprehensive audit finds no blocker; CI is green on both platforms.
