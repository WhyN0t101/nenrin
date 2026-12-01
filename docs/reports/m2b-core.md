# M2b core report (Part A)

Branch `claude/core-m2a-d37eef`, merged with `integrate/m2b`. Nothing pushed. `fmt`, `clippy -D warnings` and `cargo test -p nenrin-core` pass: 77 tests before, 82 after (7 added, 2 deleted). `nenrin-app` not built, no window run, no new dependency.

## Commits

| Commit | Why |
|--------|-----|
| `11204da` TEST: close audit 4 gaps in loader cancel, progress and sigma | Findings 2 to 5 |
| `0fd5b51` DOCS: align the Instant doc with has_instant | Finding 6 |
| `69a0ed2` TEST: remove trivial core tests and mark the golden user provisional | Conformance pass (item 3) |

Item 4 changed nothing (breaks only, all reverted).

## New and changed tests (item 1)

Requirement sources: M2b brief Part A item 1; audit 4 findings 2 to 5; M2a brief item 3 (per-char lowercase) and item 6 (`TooManySources`, loader contract). Expected values are literals written from those, not from output.

| Test | Requirement and source | Break made | What failed | Survived |
|------|------------------------|-----------|-------------|----------|
| `store_filter::final_sigma_in_the_message_matches_a_plain_sigma_query` (new) | `ΟΔΟΣ` found by `οδοσ`; audit 4 f2 | message side `message.to_lowercase().chars()` | this test | no |
| same area, existing `text_search_has_no_final_sigma_context_rule` | query side per char; audit 3 F3 | query side `s.to_lowercase()` | that test | no |
| `load::cancel_during_file_one_stops_before_file_two_is_opened` (new) | cancel in file 1's progress gives `Cancelled`, not file 2's error (file 2 is a directory); audit 4 f3 | removed `cancel` from the `tick` check | this test | no |
| `load::cancel_raised_by_the_last_progress_call_still_cancels` (new) | cancel raised by the last progress call still cancels; audit 4 f3 | removed the post-loop cancel check | this test (the test above stays green, as the audit said, hence this second test) | no |
| `load::progress_issue_count_matches_the_reports` (new) | last progress `issues` equals the report counts, also live during the file and monotonic, on `sample_with_a_bad_chunk_magic.evtx`; audit 4 f4 | (a) `issues: 0` in the per-chunk progress; (b) no addition after each file | this test both times | no |
| `load::empty_path_list_gives_an_empty_store_and_no_progress` (new) | brief item 1 | extra `progress(totals)` before the loop | this test | no |
| `load::source_ix_is_u16_so_65536_sources_fail_before_any_io` (new) | `source_ix` is `u16`; `TooManySources` before I/O | limit changed to `> 100_000` | this test (`Io` returned) | no |
| `load::the_same_path_twice_loads_twice_with_two_source_ix` (new) | decision: no deduplication, documented in the test | not broken (it documents current behaviour; a dedupe would change the asserted counts) | not run | not proven by a break |

Note: after restoring a break with `cp`, `touch` the file; without it cargo reused a stale build and three tests failed for no reason (I hit this once, then re-ran everything).

## Item 2

`Instant` doc now says `ts_utc_ns` is a real instant when `TsStatus::has_instant` holds and `UNKNOWN_NS` for `Unknown` and `OutOfRange`. No code change; no test (doc).

## Item 3: conformance pass

Deleted: `version_is_set` (constant) and `model::flags_insert_and_contains` (bit-flag getter). `severity_mapping` kept: the four cases are the EVTX level table (1 critical to 5 verbose, 0 unknown). `empty_store_builds` kept: it guards `build` on an empty store.

Where expected values come from (I counted records and chunk slots independently with a small Python walker over the EVTX chunk headers; the script is not committed):

| Test or snapshot | Expected value | Source |
|------------------|----------------|--------|
| `golden_new_user_security` | 4 events | header record range of the one chunk (4); event ids 4728/4720/4732/4732 plausible for an account-creation log; `ts_utc_ns` recomputed from `ts_raw` as `(raw - 116444736000000000) * 100`: all rows equal; provider, channel and host strings found as UTF-16 in the file. The `user`/`domain` columns are **provisional**, see below |
| `golden_application_no_crc32` | 17 events | header record range (17) and record walk (17); timestamps recomputed as above; all provider, channel and host strings found in the file |
| `dirty_log_is_flagged_and_fully_parsed` | 14621 records, 183 chunks, 10 empty | record walk 14621; 183 chunks with magic; 10 all-zero slots; 193 slots in the file size arithmetic |
| `missing_crc32_still_parses` | 17 | as above |
| `bad_string_cache_warns...` | 2261 | header range and record walk 2261; 26 chunks |
| `zero_data_size_record_is_one_counted_skip` | 449 ok + 1 skipped | header ranges sum to 450 |
| `bad_chunk_magic_is_partial_success` | 2 bad magic (slot 6 and 10), 10 empty, 4 parsed | slot scan: slots 6 and 10 have a zeroed magic and data, 10 slots all zero, 4 with magic. `records_ok = 301`: **derived from code output, unverified**: header ranges give 467 and my own walker 270 (the log wrapped, chunks 0 and 7 are partly overwritten), so neither bounds it |
| F2 cut test 26 / 1 / 4 | 26 parsed, 1 partial tail, 4 empty | arithmetic: 26 magic chunks, 33 slots, cut at 30 whole slots plus a partial one gives 30 - 26 = 4 unreached whole slots |
| `locator_chunk_index_is_the_file_chunk_number` | `max chunk + 1 == chunks_ok` | follows from 26 chunks with magic, in slots 0..25 |
| `locator_is_file_chunk_number...` | chunks `{0,7,8,9}`, first event in chunk 8 | slot scan; record numbers 45691 (chunk 8) < 46728 (chunk 0) < 47628 (chunk 7), so chunk 8 is oldest and 7 newest |
| `truncated_file...` test, `declared_chunks` | read from header offset 42 | EVTX header layout |
| `committed_fixtures_match_the_manifest` | sha256 from the manifest, `checked == 2` | manifest, two fixture entries |

Snapshot with the wrong user attribution (events 4728 and 4732): `user_fields` prefers `TargetUserName`, which for group-membership events names the group; the account is `MemberSid` and the actor is `Subject*`. I marked the snapshot provisional in a comment in `evtx_golden.rs`; I did not change code or snapshot. The ledger is outside my files, so the orchestrator should keep `docs/findings.md` line 18 open. **Recommendation: fix the code** (per-event-id attribution: 4624/4625/4634 target account; 4720/4722/4725/4726 target; 4728/4732/4756 the `Subject*` actor, with the member shown in the message) in M2c together with the filter bar, because the `user` filter ships there and would otherwise match groups. That needs an owner decision on which account `user` means for each event id.

## Item 4: break check on 10 existing tests

| # | Test(s) | Break | Result |
|---|---------|-------|--------|
| 1 | `one_tick_is_100_ns` | `NS_PER_TICK` 100 to 10 | failed (plus 2 more) |
| 2 | `chromium_1_34e16_micros_is_exact` | micros factor `* 1_000` to `* 1_001` | failed (plus `micros_and_ticks_agree`) |
| 3 | `max_filetime_is_out_of_range`, `upper_bound_is_exact`, `pre_1677_is_flagged_not_clamped` | out-of-range branch returns `ok(i64::MAX)` | 4 failed |
| 4 | (sentinel guard) | removed `if ns != UNKNOWN_NS` in `filetime_to_instant` | **survived**, equivalent mutant: `i64::MIN` is not a multiple of 100 (or 1000), so no input reaches it; the guard is dead code |
| 5 | `guard_detects_content_change_with_same_size` | SHA-256 comparison off | failed |
| 6 | `guard_detects_size_change` | size comparison off | failed |
| 7 | `order_sorts_by_time_then_row_with_unknown_last` | unknown flag always false | failed (plus the `AssumedTz` test) |
| 8 | `reserved_event_code_is_stored_absent_and_flagged` | no `PARTIAL_PARSE` flag | failed |
| 9 | oracle test (`store_matches_the_naive_scan...`) | range end `<= to` to `< to` | failed |
| 10 | `unseen_string_value_matches_nothing` | `.any` to `.all` in the early return for unknown values | **survived**, equivalent mutant: the early return is only a shortcut; an empty id set already rejects every row in `accepts` |

Survivors: 2, both equivalent mutants (unreachable guard, redundant shortcut). Neither needs a new test; the dead guard in `time.rs` could be removed (not done: out of scope).

## Not done / not verified

- Snapshot `user` columns for 4728/4732 left as is (provisional, above).
- `records_ok = 301` for the bad-magic sample is unverified.
- The duplicate-path test has no break proof (it records a decision).
- Loader tests still use one-chunk fixtures for the committed cases; `progress_issue_count...` uses the 1 MB bad-magic sample (skips locally if samples are missing).
- The Python walker used for independent counts is not committed.
