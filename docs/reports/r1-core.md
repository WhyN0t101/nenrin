# R1 core report

Branch `feat/r1-core`, from `integrate/r1` at `270e7a8`. Part A items 1 to 9 of the brief.

## Commits

| Commit | What and why |
|--------|--------------|
| `34722dc` ADD: parser worker, IPC codec, host with limits, verified Raw XML | New crate `crates/parser` (binary `nenrin-parser`), `core::ipc`, `core::host` (+ `host::limits`), `ParserMode`, `load_evtx(.., mode)` / `load_evtx_with`, four worker `IssueCode` variants with `Display` (T3), `raw_xml_verified` and `raw_xml_with` (F6). Items 1 to 5, F6 and T3. Adds the two approved dependencies (rustix 1.1.6 `std`+`process`, Linux only; windows-sys 0.61.2 with `Win32_Foundation`, `Win32_Security`, `Win32_System_JobObjects`, `Win32_System_Threading`, Windows only). No second copy of either in `Cargo.lock`. |
| `b283004` ADD: actor mapping for group and computer account events (F3), note 4648 (N1) | 13 more Subject ids; ADR-032 one-line note. |
| `22ceabd` TEST: add load gate harness and plain-text test for every issue code | Item 6 harness, remaining T3 literals. |
| `1015f34` ADD: cancellable filter scan (F2 core) and CSV and JSONL export with manifest | `Store::filter_cancellable`, `core::export`. Items 7 (F2) and 8. |
| (this report) | `docs/reports/r1-core.md`, `benchmarks/r1-core.md`. |

## One line per item

1. Worker and IPC codec: `crates/parser/src/main.rs`, `core::ipc`; covered by `ipc::tests::*` (11 tests) and `worker_output_equals_in_process_output_for_every_fixture`.
2. Host: `core::host::{parse_source, raw_xml}`; worker death, memory kill, protocol error and missing binary become one partial source with one counted issue (`killing_the_worker_mid_parse_gives_one_partial_source_and_a_live_host`, `a_missing_worker_binary_is_a_partial_source_with_a_counted_issue`, `a_worker_that_exits_at_once_is_a_crash`, `a_worker_that_writes_garbage_is_a_protocol_error`, `a_worker_over_its_memory_cap_is_reported_as_a_memory_limit`).
3. Limits: `RLIMIT_DATA` through rustix in the worker (chosen by measurement, `benchmarks/r1-core.md`); Job Object (process memory limit and kill-on-close) on the host for Windows. No worker outlives its host: `worker_dies_with_a_killed_host` and `worker_exits_when_stdin_closes_even_if_it_is_blocked_writing`.
4. `ParserMode::{Worker, InProcess}`: `worker_load_equals_in_process_load` (rows, reports, fingerprints, issues) and the fixture oracle (events and reports equal for the three committed fixtures and `sample_with_a_bad_chunk_magic.evtx`). `raw_xml` also goes through the worker: `raw_xml_with(ParserMode::Worker, ..)`.
5. Kill-mid-parse experiment: `killing_the_worker_mid_parse_gives_one_partial_source_and_a_live_host` (runs on Linux; the file has no `cfg`, so the Windows CI job runs it too: kill by `taskkill`). See deviations.
6. Load gate: measured, all gates met (`benchmarks/r1-core.md`).
7. Carry-over: F6 `raw_xml_verified` (`a_byte_that_changes_anywhere_in_the_pass_refuses_the_read`, `a_file_that_grew_or_shrank_during_the_pass_is_a_size_difference`, `a_verified_read_of_an_identical_copy_gives_the_same_xml_whatever_its_mtime`); F3 (`subject_4727` and 12 more, one per id); N1 note in ADR-032; T3 (`issue_codes_read_as_plain_words`, literals for all 14 codes); F2 core (`a_cancelled_scan_returns_at_once_and_an_uncancelled_one_matches_filter`).
8. Export: `core::export` (ten tests in `crates/core/tests/export.rs`).
9. No `unwrap`, `expect` or indexing in non-test parser, store, IPC, host or export code (crate lints deny them; clippy passes). Malformed-input tests: truncated frame, oversize length, empty frame, unknown request and response kind, version mismatch, bad magic, bad UTF-8, count larger than the message, trailing bytes (unit), worker exits at once, worker writes garbage, missing worker binary (integration).

## API for the app

- `load::load_evtx(paths, cancel, progress, ParserMode::Worker)`; `load_evtx_with(.., &HostConfig)` for a worker path override and `pid_sink`.
- `raw_xml::raw_xml_with(ParserMode::Worker, &HostConfig::default(), path, &locator, &recorded, SourceCheck::SizeAndMtime)` for the recorded file; `SourceCheck::Sha256` for a file the user chose (size, SHA-256 and the chunk bytes in one pass on one handle; replaces `verify_chosen` + `adopt_mtime` + `raw_xml`). `verify_source_file` is unchanged.
- New `RawXmlError` variants `SizeDiffers`, `Sha256Differs`, `ChangedWhileReading`, `Worker { code, detail }`. The app's match has a wildcard arm.
- A failed worker: `SourceReport.status == Partial`, `issue_counts[WorkerCrashed | WorkerMemoryLimit | WorkerProtocol | WorkerNotFound] == 1`, one stored `Fatal` issue whose message is the T3 sentence plus detail. The events received before the failure stay in the store.
- `Store::filter_cancellable(&filter, &cancel) -> Option<FilterResult>`.
- `export::export(&ExportRequest, &cancel, &progress) -> Result<ExportOutcome, ExportError>`; `export::manifest_path`.

## Decisions to check

- **Cancel and drop.** The host polls the cancel flag every 50 ms while the worker is busy, sends `Cancel`, and kills the worker after 2 s. Dropping a `Worker` kills it. So a dropped load handle ends the worker within about 50 ms once the load thread sees the flag.
- **Host death.** A worker exits when its stdin closes (a thread reads stdin to EOF), and also on a write error. Linux does not use `PR_SET_PDEATHSIG`: it is tied to the spawning thread, not the process. Windows relies on the Job Object.
- **Memory-limit detection is a heuristic.** On Linux SIGABRT counts as a memory-limit kill (a failed allocation aborts the worker); on Windows exit codes `0xC0000409`, `0xC0000017`, `0xC000012D`. A worker that aborts for another reason is mislabelled; the detail text states the signal or code.
- **CSV newline.** ADR-018 says control characters are stripped and the line ending is `\n`. Embedded `\n` is kept inside the RFC 4180 quoted cell (stripping it would join words); `\r`, tab and all other control characters are removed. The formula check looks at the first character both before and after stripping, so `"\u{1}=1"` is also guarded.
- **Manifest names.** `<output file name>.manifest.json` (for example `events.csv.manifest.json`). `parser.worker_version` is the workspace version constant, not read from the worker. The level column uses the Windows level names (`log_always`, `critical`, `error`, `warning`, `information`, `verbose`), a number for other values.
- **Quarantine.** A load never retries a failed source, and the source stays `Partial`. There is no host-level registry: a later Raw XML click on a crashed source starts a fresh worker for that one request. Say if a registry is wanted.
- **F3 sources.** Ids and meanings were checked against Microsoft Learn, "Audit Security Group Management", "Audit Computer Account Management" and "Audit Distribution Group Management" (Windows 10 security auditing reference), through a search that returned those pages' mapping; I did not open each event page. Each id's Subject and `TargetUserName` layout (Target is the group or computer) follows the same pages. Added: 4727, 4730, 4731, 4734, 4735, 4737 (global and local security groups), 4741 to 4743 (computer accounts), 4754, 4755, 4758 (universal security groups), 4759 (security-disabled universal group created). The audit's list plus 4755. The distribution-group family 4744 to 4753 and 4760 to 4764 is not added.
- **N1.** The audit text shows 4648 is as specified (Target = account whose credentials were used); the note adds no behaviour change.

## Deviations and what was skipped

- Item 5 uses `security_big_sample.evtx`, not `sample_with_a_bad_chunk_magic.evtx` (about 1 MB), for the kill test: that file's whole output fits in the pipe and channel buffers, so the worker can finish before the kill lands and the test would be a race. The bad-chunk file is in the oracle test. The test skips locally and fails in CI when the sample is missing.
- Existing tests: `crates/core/tests/load.rs` calls `load_evtx` through a three-argument local wrapper that passes `ParserMode::InProcess`; no test body changed.
- The in-process `raw_xml` and `raw_xml_verified` stay `pub` (the worker calls them). The app must use `raw_xml_with(ParserMode::Worker, ..)`; an audit grep for `raw_xml::raw_xml(` and `ParserMode::InProcess` in `crates/app` should find nothing.
- Not done: AGENTS.md layout table and docs/09 section 5 (not my files; the table needs `crates/parser`, `ipc`, `host`, `export`).

## Break proofs

Each break was applied to the code, the named test failed, and the code was restored (`git checkout`).

| Break | Failing test |
|-------|--------------|
| ipc: drop the `len > MAX_FRAME` check | `a_lying_length_is_refused_before_anything_is_read` |
| export: formula guard off | `every_formula_prefix_is_neutralised`, `csv_rows_follow_the_sort_and_never_invent_a_time` |
| export: control characters kept | `every_formula_prefix_is_neutralised`, `csv_quoting_and_control_characters_follow_rfc_4180_and_adr_018`, `csv_rows_follow_the_sort_and_never_invent_a_time` |
| export: no temp-file cleanup | `a_cancelled_export_leaves_no_file_at_all` |
| export: input check off | `an_output_that_is_an_input_is_refused_and_the_input_is_untouched`, `a_manifest_that_would_replace_an_input_is_refused` |
| export: overwrite check off | `an_existing_output_is_kept_unless_overwrite_is_given` |
| export: cancel check off | `a_cancelled_export_leaves_no_file_at_all` |
| filter: cancel check off (facet path) | `a_cancelled_scan_returns_at_once_and_an_uncancelled_one_matches_filter` |
| F6: hash comparison off | `a_byte_that_changes_anywhere_in_the_pass_refuses_the_read` |
| F3: id 4727 and id 4743 removed (one at a time) | `subject_4727`, `subject_4743` |
| T3: one sentence changed | `issue_codes_read_as_plain_words` |
| host: SIGABRT check changed to signal 7 | `a_worker_over_its_memory_cap_is_reported_as_a_memory_limit` |
| host: cancel poll off | `cancel_stops_the_worker_and_leaves_no_process` |
| host: worker failure returned as `Err` | four partial-source tests |
| worker: stdin EOF handler off | first run: all tests still passed (the killed-host test also ends through the write error). Added `worker_exits_when_stdin_closes_even_if_it_is_blocked_writing`, which then fails on timeout |

**Still passing after a break:** removing the explicit `child.kill()` in `Worker::drop` fails no test. Every path that reaches `drop` has already killed the worker or seen it exit (it ends itself after `Done`), so the call is a backstop; I could not build a test that reaches it without a fake worker that ignores `Cancel`. It stays as defence in depth.

## Not verified

- **Windows, all of it.** The Job Object code (`crates/core/src/host/limits.rs`, module `job`, `unsafe` at lines 58, 64, 70, 75, 92 and 104, each with a `SAFETY` comment where it is a block), the CREATE_NO_WINDOW flag, the exit-code classification, and the cross-platform worker tests on Windows (taskkill, tasklist). No Windows target is installed, so the Windows code was not even compiled here. **Pending CI run** (Windows job). Known small gap: the child runs unlimited between spawn and `AssignProcessToJobObject`.
- `cargo deny` is not installed here; it was not run.
- `cargo test --workspace` and clippy over the whole workspace do not compile `nenrin-app` on this branch: `crates/app/src/loader.rs:99` calls the old three-argument `load_evtx`. The app agent passes `ParserMode::Worker` there (orchestrator informed). `cargo test -p nenrin-core -p nenrin-parser` and clippy `-D warnings` for those two crates pass; fmt passes.
- Tests that use `tests/samples` skip locally when it is absent (here it is a symlink to the main checkout's folder, not committed) and fail under `CI`.
- Linux only: the memory-limit test and the load-gate harness. The 5M gate is a single reading.
- No window opened; nothing pending for a window run from core.

## Pending CI run

Windows job: `cargo test -p nenrin-parser` (kill mid-parse, killed host, cancel, oracle, protocol tests) and `cargo test -p nenrin-core`.
