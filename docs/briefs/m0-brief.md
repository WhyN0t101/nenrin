# M0 brief: GPUI table spike and EVTX core

Status: approved for work. `main` holds the scaffold (workspace, CI, rules). Rules in `AGENTS.md` apply to everything here. Scope contract: `docs/09-review-and-v0.1-scope.md`.

## Goal

Two independent pieces run in parallel: (A) prove that GPUI through `gpui-kit` can show 5,000,000 rows smoothly on native Wayland under Hyprland, and (B) build the pure-Rust core that turns EVTX files into normalised, provenance-bearing events. Nothing else is in scope: no filters UI, no store indexes, no query language, no export, no CLI.

## Decisions (made by the owner on 2026-11-30)

1. **UI framework: `gpui-kit = "=0.12.0"`, exact pin.** Fallback only if gate A fails by more than 2x (ADR-029).
2. **Licence: proprietary.** Nothing is published.
3. **Test data: public samples** pinned in `tests/samples.lock` (ADR-031).
4. **No co-author trailers in commits.**
5. **Defaults the owner can overturn:** no dependency beyond the lists in Parts A and B; one extra system package is installed only if a build proves it is needed, and the owner installs it.

## Ground rules

- Measure before claiming. Every number has the command, the machine (Intel Iris Xe, Omarchy, Hyprland), and at least three readings.
- Work only inside your file list. Dependency versions go in your own crate's `Cargo.toml`; do not edit the root `Cargo.toml`, `AGENTS.md`, `.github/`, or `deny.toml`. `Cargo.lock` may change in both branches; the orchestrator resolves it at merge.
- Use your own target directory, set in every shell: agent A uses `~/.cache/nenrin-target-app`, agent B uses `~/.cache/nenrin-target-core`. Never create `target/` inside the repository.
- If a build needs a system package (for example `cmake`, `clang`, `vulkan-headers`), stop, report the exact error and package name to the orchestrator, and wait. Do not run `sudo` or `pacman`.
- Commits go to your own branch only. Never push.

## Part A: GPUI table spike (agent `gpui-spike`)

Files owned: `crates/app/**`, `benchmarks/**`.

1. Add `gpui-kit = { version = "=0.12.0", default-features = false, features = ["gpui-pre", "component", "assets", "x11"] }` to `crates/app/Cargo.toml`. Wayland is enabled through `gpui-pre-platform`.
2. Open a native window titled "Nenrin" with a `DataTable` (a `TableDelegate`) of 5,000,000 synthetic rows. Columns: time (frozen left), host, user, event id, level, message. Rows are generated on demand from the row index with a seeded deterministic function; do not store 5M strings. Fixed row height of 24 px.
3. Add a `--bench` mode that scrolls programmatically and prints frame-time p50, p95, p99 and the resident memory (read `/proc/self/status`), then exits. Also print the window's backend.
4. Confirm the window is native Wayland and not XWayland. Record how you checked (for example `hyprctl clients` showing `xwayland: 0`, or `WAYLAND_DISPLAY` and the absence of `DISPLAY` use).
5. Record, in `benchmarks/m0-table.md`: gate numbers (first paint, scroll frame time, peak RSS), the size of `~/.cache/nenrin-target-app` after a debug build and after a release build, the clean build time, and any system package that was needed.
6. Gate: first paint under 2 s; scroll frame p95 under 16 ms; peak RSS under 1.5 GB. Report plainly if the gate fails and by how much; do not tune beyond a cheap fix.
7. Keep windows short-lived: `--bench` must exit by itself. Do not leave the app running.

Allowed new dependencies: `gpui-kit` as above, nothing else except `rand_chacha` if you need the seeded generator (or write a small hash function instead and avoid it).

## Part B: EVTX core (agent `core-evtx`)

Files owned: `crates/core/**`, `tests/fixtures/**`, `tests/samples.lock`, `scripts/**`, `NOTICE`.

Do these in order, one logical change per commit, test first.

1. **Time (S2).** `time` module: FILETIME (100 ns ticks since 1601) to `i64` ns UTC with exact arithmetic, the 1601 zero sentinel mapped to unknown, out-of-range values flagged (never clamped), precision and status enums as in `docs/02-architecture.md` §3.1 and ADR-003/027. Property tests with `proptest`: round-trip within precision, no panic for any `u64`. A golden test that 1.34e16 microseconds converts exactly.
2. **Hash and evidence guard (S2).** `hash` module: streaming SHA-256 of a file, `source_id` as the first 16 bytes (ADR-028). An `EvidenceGuard` that records size, mtime and SHA-256 before parsing and verifies them after. Open files read-only. A test proving the file is unchanged after an ingest.
3. **Model (S2).** `model` module: the EVTX subset of the event in `docs/02-architecture.md` §3.1 plus `Provenance` with locator `(chunk_index, event_record_id)` and flags (including `recovered`), and `RecordIssue` with severity, code, locator and message. Use plain structs for now; the struct-of-arrays store is a later round.
4. **EVTX source (S3).** `evtx_source` module on `evtx = "0.15.1"`: iterate chunks and records, normalise to the model (event id, provider, channel, computer, level, user fields, a short message built from the event data, timestamp per ADR-027). Confirm and document in the module whether `evtx 0.15.1` gives a usable chunk index per record; if not, report the exact alternative. Golden NDJSON tests with `insta` on the small samples.
5. **Hostile files (S4).** Tests on `sample_with_a_bad_chunk_magic.evtx`, `2-system-Security-dirty.evtx`, `Application_no_crc32.evtx`, `security_bad_string_cache.evtx`, `sample-with-zero-data-size-event.evtx`: no panic (use `catch_unwind` per chunk), partial success with counted issues, assertion on the counts.
6. **Samples.** Run `scripts/fetch-samples.sh`; add the extra hostile samples above to `tests/samples.lock`, record the SHA-256 values it prints, and commit the lock. Commit only files under 100 KB into `tests/fixtures/evtx/` with a `MANIFEST.toml` (origin, commit, licence) and update `NOTICE`. Tests that need a missing sample skip locally with a visible message.
7. **Throughput.** A `#[ignore]` test or example that parses `security_big_sample.evtx` and prints events, seconds, MB/s and peak RSS. Report the numbers; the target is above 50 MB/s but it is only a target.

Allowed new dependencies: `evtx` (0.15.1), `sha2` (0.11), `serde` and `serde_json`, `thiserror`, `jiff` (1.0, only if you need civil-time display; time storage does not need it), dev: `proptest`, `insta`, `tempfile`. Anything else: ask first.

## Targets

- A: first paint under 2 s; scroll p95 under 16 ms; peak RSS under 1.5 GB (all to be measured, then confirmed or revised).
- B: EVTX parse above 50 MB/s (to be measured); zero panics across the sample corpus.

## Rollback

Each part lives on its own branch; a failed gate A does not affect B.

## Order of work

A and B run in parallel in separate worktrees. Then: merge both into `integrate/m0`, resolve `Cargo.lock`, run the gates, fresh audit, pull request.

## Carried-over leftovers

- [ ] Per-file origin of the `omerbenamram/evtx` samples is undocumented (accepted for private use).
- [ ] Windows run of the GPUI spike is manual and later; CI only compiles it.
- [ ] **Truncated EVTX reported as complete (medium, found by audit 2, pre-existing).** A file cut inside a chunk yields no skipped-chunk count and no issue, and the status stays `Complete`. Add a partial-last-chunk issue and a `Partial` status, with a hostile test. First task of the store round for the core agent.
- [ ] `chunks_empty` is reported for files that are not EVTX at all (a garbage file shows 15 "empty" slots). Set it to 0 when the header is rejected, with a test.
- [ ] Per-event-id user attribution (group events show the group name as `user`; the golden snapshot is provisional).
- [ ] A test that triggers the per-chunk panic guard; a stronger fuzz loop on `security.evtx`.
- [ ] `fetch-samples.sh`: on a hash mismatch an older copy of the file stays in `tests/samples/`; delete it on mismatch.
- [ ] Test whether `gpui-kit`'s `assets` feature (HTTP and TLS crates) can be dropped.
- [ ] The first run after each GPUI build is slow (p95 47 ms); cause unknown.
- [ ] Let `integrate/**` save the CI dependency cache.

## Verification

Local: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (targeted per crate while working). CI runs everything on Linux and Windows after the orchestrator pushes. An independent audit pinned to the merged commit follows.

## Done when

Every item above is done or deferred with a reason; gates are green; A's numbers are in `benchmarks/m0-table.md`; B's report lists the answer on the chunk locator and the throughput; neither agent left a process running.

## Round 2 (after audit 1): fixes for the core agent

Files owned: `crates/core/**`, `tests/fixtures/**`, `tests/samples.lock`. Test first; each fix gets a test that fails when the fix is reverted.

1. Ingest-level evidence guard test: a sink that modifies a temp copy mid-ingest must produce the guard's `Changed` error from `ingest_path`. Document that events already delivered to the sink must be discarded by the caller when `Err` is returned.
2. Locator test that distinguishes the file chunk number from the enumeration index, using `sample_with_a_bad_chunk_magic.evtx` (file chunks 0 and 7 are valid but iterated after chunks 8 and 9; events from file chunk 0 must carry `chunk_index == 0`).
3. Remove or relocate the dead `validate_checksums(false)` setting (set it through `EvtxParser::with_configuration` if it is meant to take effect), with the comment corrected.
4. Enforce the no-panic rule by tool: deny `clippy::unwrap_used`, `clippy::expect_used`, `clippy::indexing_slicing` and `clippy::panic` for non-test code in `nenrin-core` (for example `#![cfg_attr(not(test), deny(...))]` in `lib.rs`), and fix whatever it reports.
5. Count all-zero chunks in `SourceReport` (`chunks_empty`), computed from the file size and the chunks seen.
6. Cap the recursion depth of `scalar_text` and stop `build_message` early once the limit is reached.
7. Rename `SourceReport.bytes_read` to `source_bytes`.

Deferred to the store round: the per-event-id user heuristic (group events such as 4728 and 4732 currently show the group name as the user in the golden snapshot; the snapshot must be treated as provisional), a test that triggers the panic guard, a stronger fuzz loop.
