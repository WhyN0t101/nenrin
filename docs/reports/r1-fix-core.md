# R1 fix round: core agent report

Branch `feat/r1-fix-core`, cut from `integrate/r1` (`ff9b0dc`). No window opened, nothing run on
Windows, nothing pushed. New tests ran under `ulimit -v 12000000` and `timeout`. Every break proof
below was reverted (`git status` clean apart from the untracked `tests/samples` symlink I made to
the main checkout's samples, not committed).

Checks at the end: `cargo fmt --all -- --check` pass, `cargo clippy --workspace --all-targets -- -D warnings` pass,
`cargo test --workspace` pass up to the W6 change; with W6 the app crate needs the one-line `exporter.rs` change (core and parser checks pass: fmt, clippy, tests).

## Items

| # | Finding | Status | Commit | Tests (new) |
|---|---------|--------|--------|-------------|
| 1 | W1 `Drop for Worker` hang | fixed | ad174a1, 20a07bb | `fake_worker::a_worker_that_breaks_protocol_and_then_floods_cannot_wedge_the_host`, `..::a_descendant_that_holds_the_pipe_open_cannot_keep_the_host_waiting` |
| 2 | W2 counts bounded by bytes left / item size | fixed | 9c021a1 | `ipc::tests::a_count_larger_than_the_frame_can_hold_is_refused_without_a_large_allocation` |
| 3 | W4 Hello version | fixed (test) | 2640263 | `fake_worker::a_hello_with_another_parser_version_is_a_protocol_error` |
| 4 | W5 overwrite rule at the rename | fixed | eb15974 | `export::a_file_that_appears_while_the_export_runs_is_not_replaced`, `export::a_temporary_name_that_is_taken_is_never_written_into`, `export::tests::a_pair_that_cannot_be_completed_leaves_the_old_files_in_place`, `..a_completed_pair_replaces_both_and_keeps_no_backup` |
| 5 | W6 manifest per-source status | fixed | (this branch, `ADD: record each source's status...`) | `export::the_manifest_shows_which_source_is_partial_and_why`; `the_manifest_records_the_export...` extended |
| 6 | W7 wall-clock bound; no-new-privs | bound fixed; no-new-privs **not done** | 20a07bb, 439d36b | `fake_worker::a_worker_that_never_says_hello_is_timed_out`, `..::a_worker_that_goes_silent_after_hello_is_timed_out`, `..::the_silence_limit_counts_from_the_last_message_not_from_the_start`, `model::tests::issue_codes_read_as_plain_words` (new code) |
| 7 | W9 fallback hash | fixed | 5a62d82 | `raw_xml::tests::a_source_that_never_ends_is_refused_once_it_passes_the_recorded_size`, `hash::tests::the_cancellable_pass_gives_the_same_fingerprint_and_stops_when_cancelled`, `host::tests::a_cancelled_fallback_hash_is_a_cancel_not_a_report`, `host::tests::a_file_that_is_gone_keeps_the_worker_failure_as_a_partial_source` |
| 8 | N1 cap test, SIGABRT wording | fixed | f5cd080 | `fake_worker::an_abort_is_a_memory_limit_whose_detail_says_it_is_inferred`; real-cap test kept at 3 MiB |
| 9a | N2 `--memory-limit=` | fixed | 9a7138a | `worker::a_worker_without_a_usable_memory_cap_refuses_to_run`, `main::tests::the_cap_is_read_only_from_a_well_formed_argument` |
| 9b | N3 clamp worker strings | fixed | 2399009 | `fake_worker::strings_from_the_worker_are_cut_to_the_parser_limit`, `host::tests::clamping_keeps_what_the_parser_may_send_and_cuts_the_rest` |
| 9c | N4 bidi strip in CSV | fixed | d6fa8d7 | `export::bidirectional_controls_are_stripped_from_csv_cells_only` |
| 10 | W12 distribution group ids | fixed | 21faeba | 15 literal tests `evtx_source::tests::subject_4744` .. `subject_4764` |
| 11a | 8a F10 order of rows without an instant | fixed (sort by row; code now matches the docs) | 5a50866 | `store::tests::rows_without_an_instant_stay_in_row_order_whatever_their_stored_value` |
| 11b | 8a F12 cardinality benchmark | measured, **gate missed when time is shuffled** | e48a05d | `store_scale::r1_fix_cardinality` (ignored benchmark); numbers in `benchmarks/r1-fix-core.md` |
| 12 | 8a F9, F5 | nothing to fix in core | | F9 is the declared design cost (the app avoids it with `Scan::Narrow`; narrowing text search to the brushed rows is an optional app/core design change, not made). F5 is app side (strip words, time pivot). |

## Details and decisions

1. **W1.** `Worker::drop` replaces `rx` with a disconnected receiver before anything waits, so a reader blocked in `send` fails and returns. While testing the timeouts I found a second hang of the same kind: a worker's child process that keeps stdout open keeps the reader in `read`, and `reader.join()` waited for it (reproduced: the test timed out). The reader is therefore no longer joined (its handle is dropped); it ends at the next `send` or at end of file. The audit's flood test failed before the fix (10 s timeout) and passes after.
2. **W2.** `Dec::count(min_item)` refuses `n * min_item > bytes left`; `with_capacity` on peer counts is gone (the vectors grow by `push`). Minimum sizes: issue 8 bytes, issue count 9, change 1.
3. **W4.** Test only; the check was already right.
4. **W5.** Without `overwrite`, each target is claimed with `create_new` right before the rename (exclusive create, then the finished file is renamed over our own empty placeholder); a name that appeared meanwhile is `Exists`, and everything claimed is removed. With `overwrite`, an old file is renamed aside to `.name.<pid>.old`, the new files are renamed in, the old ones are deleted only after both are in place, and on any failure the old files come back and the new ones are removed. The early `exists()` check stays as a fast refusal. Both orders have a test. Note: between the rename-aside and the rename-in, an `overwrite: true` target briefly does not exist; the old content is never lost.
5. **W6.** `ExportSource` gains `report: &SourceReport`; each manifest source now carries `status` (`complete`, `partial`, `failed`, `cancelled`), `records_ok`, `records_skipped` and `issue_counts` (by code name). **Merge note:** `crates/app/src/exporter.rs:101` builds `ExportSource` as a two-field literal and must pass the source's report (the orchestrator changes it at merge, as agreed); the app does not compile against this branch alone.
6. **W7.** New `IssueCode::WorkerTimedOut` (ipc tag 14; plain words: "the parser process stopped answering and was stopped; the source is partial"). `HostConfig` gains `hello_timeout` (default 10 s) and `silence_timeout` (default 60 s); the app builds `HostConfig` with `..HostConfig::default()` everywhere, so nothing else changes. Measured basis: the longest gap between two messages from a real worker on the 30 MB sample, with the whole-file hash included, is 21 to 22 ms (12 runs); the silence limit is about 2,700 times that. The silence clock restarts after a slow handler, so a slow consumer is not counted as a silent worker, and it does not run during the cancel grace (that has its own 2 s). A Raw XML SHA-256 verification is silent while it hashes: 60 s covers tens of GB at the measured rate.
   **no-new-privileges: not done.** On Linux it is `prctl(PR_SET_NO_NEW_PRIVS)`; the approved `rustix` features are `std` and `process`, and `rustix::thread::set_no_new_privs` needs the `thread` feature (`process::procctl` is FreeBSD only). Adding a feature is forbidden for this round. Owner decision: approve `thread` (one line in `Cargo.toml`) or keep the "crash and memory containment, not a sandbox" wording that audit 8b W7 suggests for the ADR-009 consequences.
7. **W9.** `fingerprint_file_until(path, cancel)` reads at most the size the file has when opened and stops on cancel; `partial` uses it. A cancel there is `SourceError::Cancelled`. A file that cannot be read any more keeps the worker failure as a partial source with an empty fingerprint (size 0, hash all zeros) and the read error in the issue text, instead of failing the load. Two such sources share the all-zero `source_id`: noted, acceptable because `load` already stats every input first, so this happens only when a file vanishes mid-load. `hash_and_capture` returns `SizeDiffers` once it has read more than the recorded size. Not tested: the "file grows during the fallback hash" bound (no deterministic way to grow a file mid-read); the Raw XML bound has a test with an endless reader.
8. **N1.** Measured window for the cap test on the 30 MB sample: 2 MiB the worker panics before reading (exit 101, so 2 MiB would not give an abort); 3 MiB an allocation aborts it before any event; 4 MiB it parses all events and then fails; 5 MiB it succeeds. The real-cap test uses 3 MiB, the middle of the only window that gives the abort, and no longer needs events to have arrived. The classification (SIGABRT is a memory limit) is tested deterministically with a scripted abort. The issue text now says "probably an allocation failed at its memory limit, but any other abort looks the same".
9. **N2/N3/N4.** N2: the worker exits with status 3 (`EXIT_LIMIT`) for a missing, empty or unparsable cap; the one test that started the worker without the argument now passes it. N3: the host clamps provider, channel, host, user, domain and message of every event, and the message of every issue in a `Done` report, to 257 characters (the 256 the parser builds plus its ellipsis; nothing the parser sends is cut). The report-issue clamp has no end-to-end test (the unit test covers `clamp`). N4: U+200E, U+200F, U+202A to U+202E, U+2066 to U+2069 are removed from CSV cells; the test also checks the neighbouring code points stay and that JSONL keeps the raw value.
10. **W12.** Source: Microsoft Learn, "Audit Distribution Group Management" (events 4744 to 4753 and 4759 to 4763: the Subject fields are the account that requested the operation, the Target is the group) and event 4764 under "Audit Security Group Management" (found through a search; I did not open each event page). 4759 was already mapped.
11. **F10.** Chose "sort rows without an instant by row only": the documented order (`FilterResult`, `position_of`) was by row and the builder did not enforce the sentinel. The test uses `i64::MIN` and `i64::MAX` on both Unknown and OutOfRange rows. **F12:** numbers in `benchmarks/r1-fix-core.md`: 5M rows, 100k distinct users/computers: time-ordered 36 to 39 ms (gate 50 ms met, thin), shuffled time order 92 to 99 ms (gate missed about 2x). The cost is the random read of the column in display order. *Owner decision:* accept (real logs are close to time-ordered per file, but a multi-file load interleaves), or give `group_counts` a row-ordered pass (for example by tallying over `0..rows` with a membership bitmap, 5M bits). Not changed, not requested.

Also changed (beyond the list, needed by the tests): `Worker::send` errors no longer end the run at once; the read loop turns what the worker printed into the failure. Before, `a_worker_that_writes_garbage_is_a_protocol_error` failed about 1 run in 8 (`echo` exits before the request is written: `WorkerCrashed` instead of `WorkerProtocol`); 8 runs after the change were stable. No deterministic test for this race.

## Break proofs

| # | Break | Result |
|---|-------|--------|
| 1 | no receiver swap in `Drop` (state before the fix) | flood test fails (10 s timeout), passes after |
| 2 | count bound without `min_item` | `a_count_larger_than...` fails |
| 3 | Hello version check always true | `a_hello_with_another_parser_version...` fails |
| 4a | no exclusive claim (create without `create_new`) | `a_file_that_appears...` fails |
| 4b | temp file `create_new` to `create`+truncate | `a_temporary_name_that_is_taken...` fails |
| 5 | status of a partial source written as `complete` | `the_manifest_shows_which_source_is_partial_and_why` fails |
| 4c | old files not restored after a failed pair | `a_pair_that_cannot_be_completed...` fails |
| 6 | timeout check disabled (`false &&`) | 3 timeout tests fail |
| 6b | reader join (not re-broken; the grandchild test timed out before the join was dropped) | caught before the change |
| 7a | Raw XML size bound removed | unit test hangs (killed by `timeout 120`) |
| 7b | cancelled fallback hash not mapped to `Cancelled` | `a_cancelled_fallback_hash...` fails |
| 7c | hash failure returns the error again | `a_file_that_is_gone...` fails |
| 8 | SIGABRT mapped from 6 to 7 | `an_abort_is_a_memory_limit...` fails |
| 9a | missing cap runs uncapped | `a_worker_without_a_usable_memory_cap...` fails |
| 9b | `clamp_event` call removed; message clamp removed | `strings_from_the_worker...` fails (both) |
| 9c | bidi range `202A..202E` made exclusive; `2066..2069` shortened | `bidirectional_controls...` fails (both) |
| 10 | id 4750 removed from the table | `subject_4750` fails |
| 11a | sort key uses the stored value again | `rows_without_an_instant...` fails |

Survivors: none. Not broken: W2 `with_capacity` removal on its own (the test checks the bound by error, not by allocation size; the 16 MiB frame test runs under `ulimit -v` in the suite), the send-error race change, the issue-message clamp, and the Windows-only code (never compiled here).

## Not verified / skipped

- Windows: nothing built or run. The new tests are `cfg(unix)` (`fake_worker.rs`) or portable (export, ipc, store).
- no-new-privileges (above), F9/F5 core side (nothing to do).

## Owner decisions (not acted on)

1. **no-new-privileges:** approve the `rustix` `thread` feature (one `Cargo.toml` line) to set `PR_SET_NO_NEW_PRIVS` in the worker, or keep the "crash and memory containment, not a sandbox" wording.
2. **`group_counts` at 100k distinct users with shuffled time order:** 92 to 99 ms against the 50 ms gate (36 to 39 ms time-ordered). Accept, or give `group_counts` a row-ordered pass.
- `scripts/fetch-samples.sh` was not run; the main checkout's `tests/samples` was linked into the worktree for the measurements and the sample-based worker tests.

## Amendment lines for the orchestrator

- **ADR-018:** "CSV cells also lose the bidirectional controls U+200E, U+200F, U+202A to U+202E and U+2066 to U+2069 (they reorder how a cell reads); JSONL keeps the raw value."
- **ADR-032:** "The distribution (security-disabled) group events 4744 to 4753 and 4760 to 4764 name the requester in `Subject*` and the group in `Target*`; `user` is the Subject, like 4727 to 4759. Source: Microsoft Learn, Audit Distribution Group Management and Audit Security Group Management (4764)."
- **ADR-009 (suggested, W7):** "The host stops a worker that sends no Hello within 10 s or no message for 60 s (`WorkerTimedOut`). The worker is contained for crashes and memory, not sandboxed: no-new-privileges, CPU and network limits are not set."
