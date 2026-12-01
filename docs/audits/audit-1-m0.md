> Restored by the orchestrator on 2026-12-01. The original file was lost when the scratchpad was cleaned, and the audit agent's attempts to re-save it were stopped by an API safeguard. The text below is the report as the orchestrator read it on 2026-11-30, copied from that reading.

# Audit M0 — Audit Agent 1

Tier: CRITICAL (touches `.github/workflows/ci.yml`, `Cargo.lock`). Pin: `integrate/m0` @ `89147d2330844e0648a72cef3af5195102dbc4dc` (verified with `git rev-parse`). Baseline `main` @ `c4c6a40`. Source read-only; scratch copy of the tree (git archive) used for revert tests under `scratchpad/audit/rt`.

## (1) Verdict: DO NOT MERGE as is. Merge after fixes (items F1, F2 are blockers).

CI on 89147d2 (run 46516873367, still in progress when I wrote this):
- `lint`: FAILED. `cargo clippy --workspace` build script of `yeslogic-fontconfig-sys v6.0.2` fails: the Ubuntu runner lacks the fontconfig/X11/Wayland dev packages. The apt step is written in `05-ci-windows.md:117-125` but never reached `ci.yml`.
- `deny`: FAILED. `licenses FAILED`: `0BSD` (enum-iterator 2.3.0, enum-iterator-derive 1.5.0, via gpui-component) is not in the `deny.toml` allowlist. advisories ok, bans ok (duplicates are warnings), sources ok.
- `test (ubuntu-latest)`, `test (windows-latest)`: still running at report time, so no result. Ubuntu test very likely fails for the same fontconfig reason as lint (it builds the whole workspace including nenrin-app). Windows: unknown.
Re-read CI before merge: `bash .../ci-status.sh WhyN0t101/nenrin 89147d2`.

Local, core only (CARGO_TARGET_DIR=~/.cache/nenrin-target-core, cargo 1.100.1): `cargo fmt --all -- --check` exit 0; `cargo clippy -p nenrin-core --all-targets -- -D warnings` exit 0; `cargo test -p nenrin-core`: 28 unit + 5 golden + 7 hostile pass, 1 ignored (throughput), 0 failed.

Per-commit:
- 614923e DOCS brief: fine.
- c0a1db1 time: correct, exact i128 maths, no f64, tests include the exact upper bound. OK. Note it also adds all of core's deps and Cargo.lock (mixed, allowed by brief).
- 4b50e7d hash/EvidenceGuard: correct. Exception: the guard's use inside `ingest_path` is untested (F3).
- 9341554 model: OK.
- fe10f9e gitignore: OK.
- 1cebf50 evtx_source: logic sound; exceptions F3 (verify untested), F4 (locator test cannot tell enumerate index from file chunk number), F5 (dead checksum setting), F6 (user heuristic), F7 (record dropped on out-of-range FILETIME). Mixes golden snapshots, locator tests, source (large but one logical change).
- 5fc58c0 hostile tests: asserts exact counts; fuzz is weak (F9). Also adds FileDirty/FileHeaderChecksum code, tested for Dirty only.
- abba30e fixtures/lock: OK; fixtures <100 KB, hash-checked by test.
- 0e3bf50 GPUI spike: see Part 3 (F8, F10, F11).
- bb8e411 throughput test: OK, `#[ignore]`.
- 5f6b8e1 DOCS m0-table: honest about vsync. OK.
- f332c0f CI fetch step + layout table + gate wording: fetch step OK; but CI still lacks system packages (F1). Gate rewording in 09 is a goalpost move made after the measurement; it is documented openly, accept.
- 89147d2 CI on `integrate/**`: OK, see Part 4.

## (2) New findings

[high] `.github/workflows/ci.yml:17-30,34-50` | CI | lint job run 46516873367 fails: `yeslogic-fontconfig-sys` build script cannot find fontconfig; same cause expected for test-ubuntu | Required Linux CI cannot go green; M0 gate "CI green" unmet | fix now | Add the Linux apt step from `05-ci-windows.md:117-125` (only the packages a measured build proves needed) to lint and test (ubuntu). Owner: orchestrator.

[high] `deny.toml:3-5` | Supply chain | `deny` job: `0BSD` (enum-iterator, enum-iterator-derive) rejected. The allowlist also carries unmatched entries (warnings) | deny gate red | fix now | Add `"0BSD"` to `allow` (permissive, equivalent to ISC) after owner OK; drop unmatched entries or leave as warnings. I confirmed with `cargo metadata` that 842 non-workspace crates have a licence and only 0BSD and `(MIT OR Apache-2.0) AND NCSA` (libfuzzer-sys, not in the resolved graph: `cargo tree -i libfuzzer-sys` empty) fall outside the list. Owner: orchestrator.

[medium] `crates/core/src/evtx_source.rs:60-79` | Evidence guard | Revert test: replacing `guard.verify()?;` with a no-op leaves all 40 tests green | The "changed during ingest" path of ADR-028 has no test at ingest level (only hash.rs tests the guard itself). Also on `Err`, events already passed to the sink are not recalled; the doc does not say the caller must discard them | fix now (test + doc line) | Test with a sink closure that appends a byte to a temp copy mid-ingest, assert `Err(SourceError::Guard(Changed))`. Owner: core agent.

[medium] `crates/core/tests/evtx_golden.rs:29-50`, `evtx_source.rs:210` | Locator | Revert test: using the enumerate counter (`chunks_ok + chunks_skipped`) instead of `chunk.number` leaves all tests green. `security.evtx` is unwrapped (iteration order = file order), so the test cannot distinguish them. The pitfall called out in the brief is untested | A wrong locator would silently break "raw XML on demand" later | fix now | Add an assertion on `sample_with_a_bad_chunk_magic.evtx` (header first=3, oldest chunk by record id is 8, so order is 8,9,10..15,0..7): events from file chunk 0 must carry `chunk_index == 0`, and chunk 7 events 7. I verified with a python scan that chunks 0,7,8,9 are valid there. Owner: core agent.

[low] `evtx_source.rs:111` | Dead setting | Revert test: `validate_checksums(false)` -> `(true)` changes nothing. evtx 0.15.1 uses `ParserSettings::validate_checksums` only in `allocate_chunk` through the parser's own config (`evtx_parser.rs:616`), and `chunk.parse(settings)` ignores it. Default is false (`:354`) | The comment "checksums are checked separately so a bad one warns" reads as if this line enforces it; it relies on the crate default | log | Replace by a test that asserts bad chunk checksum yields a Warn (exists: `bad_string_cache`), and either delete the line or set it on `EvtxParser::from_path(...).with_configuration(...)`. Owner: core agent.

[medium] `evtx_source.rs:457-474` and snapshot `tests/snapshots/evtx_golden__new_user_security_ndjson.snap` | User heuristic | Snapshot shows event 4728 `"user":"None"`, 4732 `"user":"Users"` / `"Administrators"`: for group-membership events `TargetUserName` is the GROUP and the account is `MemberSid`/Subject. The golden file locks the wrong attribution in | In a forensic viewer, a filter "user = Administrators" would match membership changes, not logons; examiners could misread who acted | log for M1 (it is a heuristic the report labelled changeable) but do not treat the snapshot as correct | Make the user field per-event-id (4624/4625/4634 Target; 4728/4732/4756 use Subject, account in Member) or leave `user` empty and show raw fields. Owner: core agent, orchestrator decides.

[medium] `evtx_source.rs:289,14-18` and evtx `utils/windows.rs:11-15`, `evtx_record.rs:73-76` | Time | A record whose header FILETIME is past jiff's range (year > 9999) is rejected by evtx (`InvalidRecordTimestamp`) and becomes a skipped record; the raw value survives only inside an error string. 02 §3.1 (line 130) and ADR-027 say such events are still ingested with `ts_status=unknown/out_of_range` and raw kept. `OutOfRange` is therefore only reachable for years 2262..9999, never end-to-end tested (only unit-tested on `filetime_to_instant`). The report says this openly | Hostile or corrupt timestamp = event vanishes from the timeline (counted, not silent) | log (documented limitation); needs an ADR note or an evtx patch/own header read | Owner: orchestrator (decision), core agent.

[low] `evtx_source.rs:144-170, 245-270` | Silent skip | All-zero chunks are skipped by evtx (`Ok(None)`) with no counter. In `sample_with_a_bad_chunk_magic.evtx` 10 of 16 chunks are all-zero, 2 bad-magic (6, 10), 4 valid; the report's "iterates only 6 of 16" is explained and is not data loss. But a wiped region is itself forensic information and is invisible in the report | log | Count `chunks_empty` from file size minus chunks seen, or compare `calculated chunks` with iterated; show in SourceReport. Owner: core agent.

[low] `evtx_source.rs:478-505` | Resource bound | `build_message` builds the full key=value string before cutting at 256 chars. Bounded in practice by a 64 KiB chunk, so no attacker-sized allocation; `scalar_text` recursion depth follows the evtx JSON depth (not measured; stack overflow is not catchable by `catch_unwind`) | accept; note as unverified | Add a depth cap or early stop when `out` exceeds the limit. Owner: core agent.

[low] `evtx_source.rs:221-236,149-164` | Panic guard | `catch_unwind` per chunk is correct (profile `panic = "unwind"` in root `Cargo.toml:25`, good) but no test triggers it; the agent says so. `AssertUnwindSafe` over `&mut self` can leave counters mid-update | accept; log | Inject a panic through a test-only hook before M1. Owner: core agent.

[low] `crates/core/tests/evtx_hostile.rs:117-140` | Test quality | Byte-flip fuzz is 40 rounds × 64 flips on a single 68 KB, 1-chunk file with a fixed seed: it cannot reach multi-chunk or template-heavy paths | accept for M0; real fuzzing is in the backlog | Run the same loop on `security.evtx` (2 MB) with more rounds under `--ignored`. Owner: core agent.

[low] `evtx_source.rs:95,345` | Naming | `SourceReport.bytes_read` is the guard-time file size, not bytes read by the parser | accept | rename `source_bytes`. Owner: core agent.

[medium] `crates/app/Cargo.toml:10` | Dependencies / rule 5 | `gpui-kit` feature `assets` pulls `gpui-pre-reqwest` and with it hyper, hyper-rustls, rustls, ring, tokio, tokio-socks (`cargo tree -i hyper-rustls`, `-i ring`). No network code is called by Nenrin, but AGENTS.md rule 5 says "no network access" and `ring` adds a C/asm build step | Larger binary and build, bigger audit surface for an offline forensic tool | log, test later whether `assets` can be dropped (not measured, I did not build) | Owner: orchestrator.

[low] `crates/app/src/main.rs:3` + `bench.rs` | Bench on Windows | `#![windows_subsystem = "windows"]` in release means `println!` output of `--bench` goes nowhere on Windows release builds | log | Attach console or write to a file. Owner: app agent.

[low] `bench.rs:38-63,78` | Hang | No watchdog: without a visible workspace Wayland sends no frame callbacks and `--bench` never exits (documented in the report and `m0-table.md`). `percentile` indexes `sorted[...]` (would panic if zero frames; unreachable with FRAMES=1200) | accept (spike) | 60 s timeout calling `cx.quit()`. Owner: app agent.

[low] `main.rs:57-70` | Perf (no number) | `render_td` calls `rows::row(row_ix)` per cell: 6 row generations (with `String` allocs) per row | logged, not fixed (no measurement) | Owner: app agent.

[info] `ci.yml:21,34,37,..` vs `05-ci-windows.md:101-107` | Pinning | Actions pinned by tag (`checkout@v5`, `dtolnay/rust-toolchain@stable`, `rust-cache@v2`, `cargo-deny-action@v2`), design doc says SHA. `rust-toolchain@stable` is a moving ref that then installs 1.100.1. Tag pin = a moved tag runs new code with `contents: read` only | accept for a private repo now; log SHA-pinning before any release build | Owner: orchestrator.

[info] `ci.yml:3-4` | Triggers | `push: integrate/**` + `pull_request` double-runs a branch that has a PR (different concurrency groups, `cancel-in-progress` only for PRs) | accept | none.

[info] README.md:7 | Docs drift, see (5).

## (3) Measured claims verified

- Core fmt/clippy/test claim "green": re-run, measured (see (1)).
- "40 tests run by default (28+5+7), 1 ignored": measured, matches.
- Fixture SHA-256 in `MANIFEST.toml` equal to `samples.lock`: checked by test `committed_fixtures_match_the_manifest`, passes.
- Sample header facts (python scan of tests/samples): bad_chunk_magic chunks 0,7,8,9 valid, 6 and 10 non-zero bad magic, 10 all-zero; matches report counts 301 ok / 2 chunks skipped.
- Locator claim "enumerate index != file chunk number": documented mechanism, confirmed from evtx source (`oldest_chunk`, `next_chunk` wrap) and the file header of that sample; NOT covered by a test that fails (revert test above).
- Throughput 45.8/56.5/43.7 MiB/s, RSS 4.8–5 MiB: NOT re-run (shared laptop; I did not run the release throughput test). Classified as unverified, measured by the author on a loaded machine, only 3 clean readings, load not recorded.
- GPUI numbers (first paint 0.10 s, p95 17.0 ms, RSS 89 MiB, build 428 s, 3.3 GB): not re-run by order. Reading the code: `--bench` measures the interval between consecutive `on_next_frame` callbacks with `window.refresh()` each frame, after 60 warm-up frames (excluded), 1200 samples, nearest-rank percentiles. That is a vsync interval, not render cost. The author's claim "p95 17 ms = display, not table" is correct reasoning; the literal gate "<16 ms" could not pass at 60 Hz and the 09 doc now says so. First paint is time from `main()` start to the first frame callback, not to a presented frame. `--bench` exits itself via `cx.quit()`. "xwayland: false" via hyprctl: documented mechanism, not re-run.
- Windows 150% DPI, X11: unverified (author says so).

## (4) Deploy-relevant

- Permissions `contents: read`, `persist-credentials: false`: good. No secrets used. No `pull_request_target`.
- Windows `shell: bash` is Git Bash; `sha256sum`, `curl`, `cut` exist there; `.gitattributes` `* text=auto eol=lf` prevents CRLF breaking the script and snapshots; `scripts/fetch-samples.sh` is mode 100755. Windows job result pending. `core.longpaths` from the design doc is not set; unverified whether GPUI paths need it.
- `fetch-samples.sh`: URL is `raw.githubusercontent.com/<repo>/<commit sha>/<path>`: immutable commit pin. SHA-256 compared per file; mismatch prints both, deletes the file, exit 1 (good). Gaps: (a) hash `-` means "accept, print NEW" and exit 0; CI would pass with an unverified file if the lock ever holds `-`. Make CI fail on `-` (`--strict`). (b) download goes straight to the final path; if curl dies half-way, a partial file remains and `sample()` in tests uses it. Download to a temp name then `mv`. (c) hashes are trust-on-first-use against the pinned commit; acceptable since the commit pins content. (d) `set -e` plus the `[[ ]] && continue` idiom is safe; `read` loop works because the lock ends in a newline (checked). (e) ~48 MB downloaded on each OS every run, no cache: log.
- `deny.toml`: runs, fails on 0BSD (above). `multiple-versions = warn` produces ~50 duplicate warnings, all from GPUI's tree plus sha2 0.10/0.11 and jiff 0.2/1.0 (core uses sha2 0.11 and jiff 1.0 via evtx; dup is benign).
- `Cargo.lock`: 844 packages, 842 from crates.io, 0 git sources (the other two are workspace members). Surprising: HTTP/TLS stack via gpui (`hyper 1.13`, `rustls 0.23.46`, `ring 0.17.14`, `tokio`), see finding above. Licences: all allowed except 0BSD and the unreachable NCSA entry. Advisories: `cargo deny` advisories ok in CI.
- `gpui-kit =0.12.0` pin: `Cargo.toml` exact `=`, matches ADR-029 and brief; lockfile resolves `gpui-pre-reqwest` and friends under it. AGENTS.md rule 6 respected.
- Cache `save-if` only on main: integrate branches read main's cache only; main has no GPUI cache yet so these runs are cold (~7+ min). Accept.

## (5) Repo-wide quality, ranked

1. CI red for two non-code reasons (apt packages, 0BSD). Fix before anything else.
2. Tests that pass with the change reverted: ingest-level `verify()`, locator chunk number, `validate_checksums`, and the panic guard path (never executed).
3. Golden snapshot freezes a wrong user attribution for group events.
4. Docs drift: `README.md:7` says "No application code yet."; `05-ci-windows.md:101-125` describes a CI (SHA pins, nextest, apt step, longpaths) that `ci.yml` does not implement; `03-tech-stack.md:50-56,175` unchanged although evtx is built with `default-features=false, features=["multithreading"]` and `serde_json preserve_order`; 02 §3.1 vs the dropped-record limitation (documented only in the module doc, not 02 or an ADR note). `AGENTS.md` layout table is correct for the files that exist (checked `rows.rs`, `bench.rs`, `benchmarks/`). `AGENTS.md` rule "Tests import constants instead of copying them": hostile tests hard-code counts from the data (expected, they are golden values); `time.rs` imports constants. OK.
5. AGENTS.md "no unwrap/expect/indexing in parser and store code": core non-test code has none (checked `time.rs`, `hash.rs`, `model.rs`, `evtx_source.rs`; the only `unwrap_or_default` are safe). The rule is not enforced by lint (workspace lints lack `clippy::unwrap_used`, `indexing_slicing`). `crates/app` uses `expect` and indexing; app is outside "parser/store".
6. Size: `evtx_source.rs` 616 lines, of which ~100 tests; `process_record` ~55 lines, `walk_chunks` 26; acceptable. No dead code found in core (`windows_micros_to_instant` and `instant_to_filetime` are public, used by tests; the Chromium function is not needed for EVTX v0.1: lean candidate, ~12 lines, log). Unused `EventFlags` bits (PARTIAL_PARSE, TZ_ASSUMED, DUPLICATE, LOW_CONFIDENCE, LOSSY_ENCODING) and `SourceStatus::Cancelled`: speculative, ~10 lines. `ns != UNKNOWN_NS` check in `time.rs:81,93` can never fire (i64::MIN is not a multiple of 100/1000), harmless.
7. Forensic core is otherwise sound: FILETIME conversion is exact i128 with no floats; 0 maps to Unknown; out-of-range flagged with raw kept; `tz_offset_min = Some(0)`; `source_id` is the first 16 bytes of SHA-256; files opened with `File::open` / `EvtxParser::from_path` (read only); size, mtime, SHA-256 compared after; evidence-unchanged test passes. Residual: hash and parse are separate reads (a change between them and back is undetected), `atime` untouched guarantee absent (ADR-028 note says the limitation text comes later).
Lean: -~25 lines, 0 dependencies possible in core. App: possible dependency removal via the `assets` feature (unmeasured).

## (6) Proposed rules (evidence-backed)

1. A "fix" or guard needs a test that fails when the guard is removed (evidence: `verify()`, chunk number and checksum setting survive reverts).
2. Do not hand off a branch whose CI job set was never run: add the apt step and licence allowlist when the dependency that needs them lands (evidence: lint and deny red on first CI run).
3. CI fails on `-` hashes in `samples.lock` and downloads to a temp name.
4. Add `clippy::unwrap_used`, `clippy::indexing_slicing`, `clippy::panic` as `warn` for `nenrin-core` in `[lints]` so rule 3 of AGENTS.md is enforced by the tool.
5. Golden snapshots must be reviewed for semantic correctness, not only stability (evidence: group-name as user).

## (7) Could not verify

- CI test jobs (ubuntu, windows) were still running when I wrote this; their result is unknown. Re-read it.
- Did not build `nenrin-app`, did not run `--bench`, did not run the throughput test, did not run `cargo deny` locally (not installed, no install allowed). Licence check done with `cargo metadata --offline --locked` plus my own SPDX evaluation, so `cargo deny` semantics (e.g. clarifications, exceptions) may differ.
- `ponytail:ponytail-audit` read and applied by hand; `ponytail-review` not run separately (diff reviewed manually per commit).
- Stack-overflow behaviour on deeply nested BinXML; Windows build; Wayland/DPI claims.
- Tools: cargo/rustc 1.100.1, python3, gh. Commands: `git rev-parse integrate/m0`; `cargo fmt --all -- --check`; `cargo clippy -p nenrin-core --all-targets -- -D warnings`; `cargo test -p nenrin-core`; revert tests in the throwaway copy (`cargo test -p nenrin-core --offline --locked`, three edits: enumerate index, verify removed, `validate_checksums(true)`: all 40 tests still passed); `cargo metadata --offline --locked`; `cargo tree --offline --locked -i hyper-rustls|ring|libfuzzer-sys|enum-iterator`; `gh api .../jobs/<id>/logs`.

Coverage list: Cargo.toml (root, core, app), Cargo.lock (analysed), ci.yml, deny.toml, rust-toolchain.toml, .gitattributes, scripts/fetch-samples.sh, tests/samples.lock, tests/fixtures/evtx/MANIFEST.toml, crates/core/src/{lib,time,hash,model,evtx_source}.rs, crates/core/tests/{common/mod,evtx_golden,evtx_hostile,evtx_throughput}.rs, one snapshot, crates/app/src/{main,bench}.rs, rows.rs (header only, first 40 lines), AGENTS.md, NOTICE, README (status line), 09, 06 ADR-027/028, brief, both agent reports, m0-table.md; docs 02/03/05 spot-checked by grep only.
