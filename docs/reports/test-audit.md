# Test audit (all tests, HEAD 44f7f1f)

Auditor: test-audit session, read-only on `crates/`. Rules: AGENTS.md "Testing rules", owner CLAUDE.md test bullets. Break checks ran in a `git archive HEAD` copy (scratchpad, `tests/samples` symlinked after `scripts/fetch-samples.sh`), one mutation per `cargo test -p <crate> --no-fail-fast` run, file restored and touched after each. 77 mutations; 2 did not compile (P5, P6). Tests already break-proven in `docs/reports/m2b-core.md`, `docs/reports/m2b-app.md` or `docs/audits/audit-5-m2b.md` are cited, not re-run.

## Summary

138 tests (3 proptests, 2 ignored benchmarks, 2 insta snapshots inside the golden tests).

| Class | Count |
|-------|-------|
| KEEP | 112 |
| WEAK | 17 |
| TRIVIAL | 5 |
| DUPLICATE | 2 |
| SLOW/FLAKY (ignored benchmarks) | 2 |
| DEAD | 0 |

Survivors in this run: T2 (epoch constant shift), M1 (core level 2), S4, E19, E20 (both panic guards), R1, R2, B1, X3, F2 (page test only), E16 (not-EVTX load test), L1 and L2 (pre-set and second-file cancel tests). Every other mutation failed at least the test it targeted.

## Highest-value changes, in order

1. `evtx_hostile::truncations_and_byte_flips_never_panic`: removing both `catch_unwind` guards (E19, E20) fails no test. The panic guard of hard rule 3 is unproven. Add an input known to panic the parser, or a test-only panicking path.
2. `load::a_file_that_is_not_evtx_is_a_failed_report_not_a_load_error`: does not assert `status == Failed`; a `Complete` status passes. Add the status and the `FileInvalid` count.
3. `time::unix_epoch_is_zero_ns`, `one_tick_is_100_ns`, `upper_bound_is_exact`: inputs or expectations import `FILETIME_UNIX_EPOCH_TICKS` / `NS_PER_TICK`; shifting the epoch constant survives. Use literals from the FILETIME spec.
4. `table::truncation_is_exact_arithmetic_on_the_monospace_advance`: `>` to `>=` survives; add an exact-fit case.
5. `bench::percentile_uses_nearest_rank`: `ceil` to `floor` survives; add a non-integer rank.
6. `load::source_ix_is_u16...`: 65,535 boundary still untested (audit 5 f11a open).
7. Cuts: delete `assets::unknown_path_is_not_an_app_file`, `rows::rows_are_deterministic`, `rows::rows_differ_by_index`, `rows::last_row_is_generated`, `rows::time_is_monotonic`, `store::empty_store_builds`, `table::the_first_column_is_time_and_the_widths_follow_the_plan`; merge `truncation_counts_characters_not_bytes` into the wide-character test and `cancel_during_the_second_file...` into `cancel_during_file_one...`; merge core `severity_mapping` into a full level table (levels 2, 3, 5 unasserted in core).
8. `store::pre_sized_builder_gives_the_same_store`: compare all columns.
9. `golden_new_user_security`: snapshot user/domain still provisional (ADR-032, M2c); `bad_chunk_magic` `records_ok == 301` still code output.

## Full table

Break ids refer to this run; "cited" rows give the report that holds the proof.

| Test | File:line | Requirement | Class | Break made | Result | Proposed action |
|------|-----------|-------------|-------|------------|--------|-----------------|
| `evtx_levels_map_to_the_plan_words` | crates/app/src/severity.rs:81 | plan words for levels 1..5 | KEEP | A1 (severity.rs: `Severity::Low => "Verbose",` changed) | fails | keep |
| `every_severity_has_its_own_shape_and_word` | crates/app/src/severity.rs:101 | distinct shape and word per level | KEEP | A2 (severity.rs: `Severity::Low => "severity/verbose.svg",` changed) | fails | keep |
| `shapes_are_bundled` | crates/app/src/severity.rs:113 | shapes embedded | KEEP | A3 (assets.rs: `"severity/verbose.svg",         include_bytes` changed) | fails | keep |
| `rows_are_deterministic` | crates/app/src/rows.rs:121 | synthetic rows deterministic | TRIVIAL | none possible (pure function of index) | n/a | delete |
| `rows_differ_by_index` | crates/app/src/rows.rs:129 | rows differ | WEAK | R1 (rows.rs: hash ignores index) | **survives** (message embeds the index) | delete; synthetic rows are bench data only |
| `last_row_is_generated` | crates/app/src/rows.rs:134 | last row exists | TRIVIAL | R5 (rows.rs: `message: format!("Event {event_id} on {computer} by {user},` changed) | fails | delete: asserts the format string |
| `time_is_monotonic` | crates/app/src/rows.rs:139 | synthetic time grows | WEAK | R2 (rows.rs: seconds no longer grow with index) | **survives** (random ticks happen to order) | delete or compare rows 10 and 11 with equal ticks |
| `epoch_formats_correctly` | crates/app/src/rows.rs:144 | calendar formatting incl. leap day | KEEP | R3 (rows.rs: `let year = yoe + era * 400 + i64::from(month <= 2);` changed) | fails | keep; this is the only direct test of `format_utc`, which `data::format_instant` uses |
| `time_has_the_width_the_plan_assumes` | crates/app/src/rows.rs:152 | 27-char time (plan 3.2) | KEEP | R4 (rows.rs: `"{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}.{ticks:07}"` changed) | **survives** | keep |
| `every_embedded_file_loads_and_is_not_empty` | crates/app/src/assets.rs:74 | embedded files load | KEEP | A4 (assets.rs: `Some((_, bytes)) => Ok(Some(Cow::Borrowed(*bytes))),` changed) | fails | keep |
| `unknown_path_is_not_an_app_file` | crates/app/src/assets.rs:82 | unknown path not an app file | TRIVIAL | none possible (asserts a constant array) | n/a | delete |
| `percentile_uses_nearest_rank` | crates/app/src/bench.rs:175 | nearest-rank percentile | WEAK | B1 (bench.rs: `ceil` to `floor`) | **survives** (all ranks are integers) | strengthen: 10 values, p95 gives the 10th (ceil 9.5) |
| `warmup_frames_are_not_measured` | crates/app/src/bench.rs:196 | warm-up excluded | KEEP | B2 (bench.rs: `if s.frames > WARMUP_FRAMES {` changed) | fails | keep |
| `the_run_ends_after_the_requested_frames` | crates/app/src/bench.rs:206 | run length | KEEP | B3 (bench.rs: `s.frame_ms.len() >= FRAMES` changed) | fails | keep |
| `report_has_every_key` | crates/app/src/bench.rs:220 | report keys | KEEP | B4 (bench.rs: `line("peak_rss_mib", format!("{:.0}", mib("VmHWM:")));` changed) | fails | keep |
| `security_big_sample_throughput` | crates/core/tests/evtx_throughput.rs:32 | benchmark: throughput | SLOW/FLAKY | `#[ignore]`, timing only | not run | keep as benchmark |
| `descending_reverses_and_ascending_keeps_the_order` | crates/app/src/table.rs:543 | sort flip reverses | KEEP | X1 (table.rs: `total.saturating_sub(1).saturating_sub(display_ix)` changed) | fails | keep |
| `descending_on_an_empty_table_does_not_underflow` | crates/app/src/table.rs:551 | no underflow (rule 3) | KEEP | X2 (table.rs: `total.saturating_sub(1).saturating_sub(display_ix)` changed) | fails | keep |
| `truncation_is_exact_arithmetic_on_the_monospace_advance` | crates/app/src/table.rs:556 | truncation arithmetic (plan 3.3) | WEAK | X3 (table.rs: `>` to `>=`) | **survives** (no case on the exact edge) | strengthen: a width where text fills exactly, e.g. 10 chars at 94 px is not truncated |
| `truncation_counts_characters_not_bytes` | crates/app/src/table.rs:567 | chars not bytes | DUPLICATE | X4 (fails, with the wide-char test) | fails | merge into `wide_characters_count_two_cells_and_combining_marks_none` (audit 5 note) |
| `line_breaks_become_the_return_glyph` | crates/app/src/table.rs:572 | newline glyph | KEEP | X5 (table.rs: `text.replace("\r ", "\u{23ce}")         .replace(` changed) | fails | keep |
| `long_tooltips_are_cut_with_a_pointer_to_the_inspector` | crates/app/src/table.rs:577 | tooltip cap | KEEP | X6 (table.rs: `take(TOOLTIP_MAX_CHARS)` changed) | fails | keep |
| `copied_row_has_one_tab_separated_field_per_column` | crates/app/src/table.rs:587 | TSV copy | KEEP | X7 (table.rs: `&single_line(&row.message),     ]` changed) | fails | keep |
| `level_column_holds_the_widest_word_with_its_shape` | crates/app/src/table.rs:594 | level column width | KEEP | not broken by me | not run | keep |
| `the_first_column_is_time_and_the_widths_follow_the_plan` | crates/app/src/table.rs:603 | plan widths | TRIVIAL | cited: audit 5 (constants) | n/a | delete or fold into the level-column arithmetic test |
| `wide_characters_count_two_cells_and_combining_marks_none` | crates/app/src/table.rs:609 | display width | KEEP | cited: m2b-app; audit 5 | fails (cited) | keep |
| `unknown_times_stay_last_in_both_directions` | crates/app/src/table.rs:623 | unknown last both directions | KEEP | cited: m2b-app; audit 5 | fails (cited) | keep |
| `selection_follows_the_event_across_a_sort_flip` | crates/app/src/table.rs:640 | selection follows event | KEEP | cited: audit 5 | fails (cited) | keep |
| `synthetic_selection_follows_a_flip_too` | crates/app/src/table.rs:656 | same, synthetic | KEEP | cited: m2b-app; X1 here | fails (cited) | keep |
| `shared_types_are_send_and_sync` | crates/core/tests/load.rs:27 | Send+Sync contract for the app thread | KEEP | not broken (compile-time check) | not run | keep |
| `two_files_load_into_one_store_with_their_own_source_ix` | crates/core/tests/load.rs:43 | two files, own source_ix | KEEP | cited: audit 5 | fails (cited) | keep |
| `cancel_before_the_first_chunk_returns_cancelled` | crates/core/tests/load.rs:86 | pre-set cancel cancels | WEAK | L1 (load.rs: cancel dropped from tick check); L2 (post-loop check removed) | **survives** both (each check alone catches it) | keep one; it only fails when both checks go. Merge into `cancel_raised_by_the_last_progress_call_still_cancels`/`cancel_during_file_one...` or accept as a redundancy guard |
| `cancel_during_the_second_file_returns_cancelled_not_a_partial_store` | crates/core/tests/load.rs:93 | cancel mid file 2 gives no partial store | DUPLICATE | L1, L2 as above | **survives** both | merge into `cancel_during_file_one_stops_before_file_two_is_opened` (same path, stronger setup) |
| `a_file_that_changes_during_the_load_fails_the_whole_load` | crates/core/tests/load.rs:106 | guard fails whole load | KEEP | cited: E17 here (fails) | fails (cited) | keep |
| `a_missing_file_is_an_io_error_before_anything_loads` | crates/core/tests/load.rs:140 | missing path is Io before any progress | KEEP | not broken by me (no mutation targeted the metadata pre-check) | not run | break check pending: map the metadata error to Source |
| `a_file_that_is_not_evtx_is_a_failed_report_not_a_load_error` | crates/core/tests/load.rs:150 | junk file gives Failed report | WEAK | E16 (evtx_source.rs: Failed status to Complete) | **survives** (status not asserted) | strengthen: assert `reports[0].status == SourceStatus::Failed` and `FileInvalid` count 1 |
| `cancel_during_file_one_stops_before_file_two_is_opened` | crates/core/tests/load.rs:161 | loader contract (audit 4 f3/f4, brief) | KEEP | cited: m2b-core item 1/4 item 1; audit 5 | fails (cited) | keep |
| `cancel_raised_by_the_last_progress_call_still_cancels` | crates/core/tests/load.rs:174 | loader contract (audit 4 f3/f4, brief) | KEEP | cited: m2b-core item 1/4 item 1; audit 5 | fails (cited) | keep |
| `progress_issue_count_matches_the_reports` | crates/core/tests/load.rs:197 | loader contract (audit 4 f3/f4, brief) | KEEP | cited: m2b-core item 1/4 item 1; audit 5 | fails (cited) | keep |
| `empty_path_list_gives_an_empty_store_and_no_progress` | crates/core/tests/load.rs:221 | loader contract (audit 4 f3/f4, brief) | KEEP | cited: m2b-core item 1/4 item 1; audit 5 | fails (cited) | keep |
| `source_ix_is_u16_so_65536_sources_fail_before_any_io` | crates/core/tests/load.rs:233 | u16 source_ix limit | WEAK | cited: m2b-core item 1/4; audit 5 (65,535 boundary survives, finding 11a) | fails (cited) | strengthen: assert 65,535 paths pass the limit (audit 5 f11a, still open) |
| `the_same_path_twice_loads_twice_with_two_source_ix` | crates/core/tests/load.rs:244 | no dedupe decision | KEEP | cited: audit 5 | fails (cited) | keep |
| `row_view_round_trips_an_event` | crates/core/src/store.rs:405 | every column round-trips | KEEP | S1 (store.rs: `((id as usize) < self.len())` changed) | fails | keep |
| `strings_are_interned_once` | crates/core/src/store.rs:426 | interning dedups | KEEP | S2 (store.rs: `if let Some(&id) = self.ids.get(s) {             ret` changed) | fails | keep |
| `order_sorts_by_time_then_row_with_unknown_last` | crates/core/src/store.rs:437 | unknown last, ties by row | KEEP | cited: m2b-core item 1/4 #7 | fails (cited) | keep |
| `assumed_and_ambiguous_timezones_sort_among_known_rows` | crates/core/src/store.rs:453 | AssumedTz/AmbiguousTz are known | KEEP | cited: m2b-core item 1/4 #7 (also failed) | fails (cited) | keep |
| `reserved_event_code_is_stored_absent_and_flagged` | crates/core/src/store.rs:466 | ABSENT code flagged | KEEP | cited: m2b-core item 1/4 #8 | fails (cited) | keep |
| `level_255_is_a_real_level` | crates/core/src/store.rs:478 | level 255 is not the absent marker | KEEP | S3 (store.rs: `col!(self, level).and_then(|l| u8::try_from(l).ok())` changed) | fails | keep |
| `pre_sized_builder_gives_the_same_store` | crates/core/src/store.rs:487 | with_capacity equals new | WEAK | S4 (store.rs: with_capacity pre-fills 1 arena byte) | **survives** (compares only order and one message) | strengthen: compare every column and `arena` length of both stores |
| `empty_store_builds` | crates/core/src/store.rs:507 | empty build works | TRIVIAL | S5 (store.rs: `self.ts_utc_ns.is_empty()` changed) | fails | delete: asserts `is_empty` on an empty builder (a getter); `empty_path_list_gives_an_empty_store_and_no_progress` already fails under the same break |
| `row_limit_is_a_typed_error_and_leaves_the_store_intact` | crates/core/src/store.rs:518 | row limit typed error, store intact (rule 3) | KEEP | S6 (store.rs: `r != ABSENT && r < limits.max_rows` changed) | fails | keep |
| `arena_limit_is_a_typed_error_and_leaves_the_store_intact` | crates/core/src/store.rs:533 | arena limit typed error | KEEP | S7 (store.rs: `.filter(|&end| end <= limits.max_arena_bytes)` changed) | fails | keep |
| `interner_overflow_has_its_own_error_and_pushes_nothing` | crates/core/src/store.rs:551 | interner overflow typed error | KEEP | S8 (store.rs: `id != ABSENT && id < max_strings` changed) | fails | keep |
| `absurd_capacity_is_an_error_not_an_abort` | crates/core/src/store.rs:564 | OOM is a typed error | KEEP | S9 (store.rs: `.try_reserve_exact(arena_bytes)             .map` changed) | fails | keep |
| `message_accessor_survives_a_corrupt_offset` | crates/core/src/store.rs:576 | no panic on corrupt offset (rule 3) | KEEP | S10 (store.rs: `let Some(end) = start.checked_add(len as usize) else` changed) | fails | keep |
| `thousands_are_grouped` | crates/app/src/shell.rs:484 | status bar wording (plan) | KEEP | cited: m2b-app | fails (cited) | keep |
| `one_issue_is_singular` | crates/app/src/shell.rs:492 | status bar wording (plan) | KEEP | cited: m2b-app | fails (cited) | keep |
| `memory_uses_decimal_megabytes_then_gigabytes` | crates/app/src/shell.rs:500 | status bar wording (plan) | KEEP | cited: m2b-app | fails (cited) | keep |
| `store_scale` | crates/core/tests/store_scale.rs:82 | benchmark: 1M/5M rows | SLOW/FLAKY | `#[ignore]`, timing only, no assertion | not run | keep as benchmark; not a test of a requirement |
| `bad_chunk_magic_is_partial_success` | crates/core/tests/evtx_hostile.rs:22 | bad magic is partial success | WEAK | cited: m2b-core item 3 (slot scan) ; H2/H3 here also fail it | fails (cited) | `records_ok == 301` is code output (m2b-core: unverified); derive it from an independent record walk or assert a bound |
| `dirty_log_is_flagged_and_fully_parsed` | crates/core/tests/evtx_hostile.rs:44 | dirty flag counted | KEEP | cited: m2b-core item 3 counts; E9 here fails it | fails (cited) | keep |
| `missing_crc32_still_parses` | crates/core/tests/evtx_hostile.rs:56 | no CRC still parses | KEEP | cited: m2b-core item 3; E14 here fails it | fails (cited) | keep |
| `bad_string_cache_warns_but_keeps_every_record` | crates/core/tests/evtx_hostile.rs:66 | checksum warn, keep records | KEEP | E8 (evtx_source.rs: `if !chunk.validate_checksum() {` changed) | fails | keep |
| `zero_data_size_record_is_one_counted_skip` | crates/core/tests/evtx_hostile.rs:77 | one counted skip | KEEP | cited: m2b-core item 3 counts; H3 here fails it | fails (cited) | keep |
| `empty_and_garbage_files_fail_with_a_report_not_a_panic` | crates/core/tests/evtx_hostile.rs:98 | garbage is Failed report (rule 3) | KEEP | E16 (evtx_source.rs: `let status = if self.fatal && self.records_ok == 0 {` changed) | fails | keep |
| `truncations_and_byte_flips_never_panic` | crates/core/tests/evtx_hostile.rs:117 | no panic on damaged input (rule 3) | WEAK | E19 and E20 (evtx_source.rs: both `catch_unwind` guards removed) | **survives** both (inputs never make the parser panic) | strengthen: add a known panicking input (fuzz corpus case) or a test-only panicking sink to prove the guard |
| `guard_error_surfaces_from_ingest_when_evidence_changes_midway` | crates/core/tests/evtx_hostile.rs:146 | guard error surfaces (ADR-028) | KEEP | E17 (evtx_source.rs: `guard.verify()?;` changed) | fails | keep |
| `untouched_security_is_complete` | crates/core/tests/evtx_hostile.rs:184 | clean file is Complete | KEEP | E14 (evtx_source.rs: `|| self.records_skipped > 0 || self.truncated;` changed) | fails | keep |
| `cut_inside_a_chunk_is_partial_with_an_issue` | crates/core/tests/evtx_hostile.rs:194 | partial chunk counted | KEEP | E11 (evtx_source.rs: `self.partial_tail = true;             self.chunk` changed) | fails | keep |
| `cut_at_a_chunk_boundary_is_partial_when_the_header_declares_more` | crates/core/tests/evtx_hostile.rs:213 | short file flagged | KEEP | E12 (evtx_source.rs: `if declared > whole + u64::from(!body.is_multiple_of(CHUNK_B` changed) | fails | keep |
| `header_only_file_is_partial_with_no_events` | crates/core/tests/evtx_hostile.rs:224 | header-only file flagged | KEEP | E12 (evtx_source.rs: `if declared > whole + u64::from(!body.is_multiple_of(CHUNK_B` changed) | fails | keep |
| `rejected_header_reports_no_empty_chunks` | crates/core/tests/evtx_hostile.rs:234 | no empty slots without a header | KEEP | E15 (evtx_source.rs: `let chunks_empty = if self.opened {` changed) | fails | keep |
| `partial_tail_is_not_counted_as_an_empty_slot` | crates/core/tests/evtx_hostile.rs:247 | partial tail not an empty slot | KEEP | E10 (evtx_source.rs: `let seen = seen.saturating_sub(u64::from(self.partia` changed) | fails | keep |
| `truncated_file_ignores_the_partial_tail_when_it_accounts_for_the_missing_chunk` | crates/core/tests/evtx_hostile.rs:260 | declared vs present arithmetic | KEEP | E13 (evtx_source.rs: `if declared > whole + u64::from(!body.is_multiple_of(CHUNK_B` changed) | fails | keep |
| `golden_new_user_security` | crates/core/tests/evtx_golden.rs:15 | golden NDJSON | WEAK | cited: m2b-core item 3; E1, E4, E7, M2, H1 here fail it | fails (cited) | snapshot is code output; user/domain of 4728/4732 provisional (ADR-032, M2c): re-verify snapshot after the fix |
| `golden_application_no_crc32` | crates/core/tests/evtx_golden.rs:25 | golden NDJSON | KEEP | cited: m2b-core item 3; E2, E3, E4, E7 here fail it | fails (cited) | keep |
| `locator_chunk_index_is_the_file_chunk_number` | crates/core/tests/evtx_golden.rs:34 | locator = file chunk (ADR-028) | KEEP | E18 (evtx_source.rs: `locator: Locator {                 chunk_index,` changed) | fails | keep |
| `ingest_leaves_a_read_only_file_unchanged` | crates/core/tests/evtx_golden.rs:58 | evidence unchanged (rule 1) | KEEP | H4 (hash.rs: `let mut file = File::open(path)` changed) | fails | keep |
| `committed_fixtures_match_the_manifest` | crates/core/tests/evtx_golden.rs:90 | fixture hashes match manifest | KEEP | not broken (checks data, not code); expected values from manifest (m2b-core item 3) | not run | keep |
| `locator_is_file_chunk_number_when_iteration_order_differs` | crates/core/tests/evtx_golden.rs:116 | locator in wrapped log | KEEP | E18 (evtx_source.rs: `locator: Locator {                 chunk_index,` changed) | fails | keep; overlaps `locator_chunk_index_is_the_file_chunk_number` but covers the wrapped order |
| `severity_mapping` | crates/core/src/model.rs:178 | EVTX level table 1..5 | WEAK | M1 (model.rs: `Some(2) => High` to `Medium`) | **survives** in core (levels 2, 3, 5 not asserted); app `evtx_levels_map_to_the_plan_words` covers all five | merge into one table-driven test of levels 0..5 plus None, or delete in favour of the app test |
| `event_serialises_with_flattened_time_and_hex_source_id` | crates/core/src/model.rs:186 | NDJSON shape: flat time, hex source_id | KEEP | M2 (model.rs: `#[serde(flatten)]     pub ts: Instant,` changed) | fails | keep |
| `text_and_severity_pass_4_5_on_every_surface_and_the_selected_row` | crates/app/src/theme.rs:224 | WCAG 4.5 (plan 6.3) | KEEP | P1 (theme.rs: `muted: 0xb09f86,` changed) | fails | keep |
| `ring_passes_3_on_base_and_chrome` | crates/app/src/theme.rs:247 | WCAG 3 | KEEP | P2 (theme.rs: `ring: 0x7d4f12,` changed) | fails | keep |
| `control_lines_pass_3_on_base_and_chrome` | crates/app/src/theme.rs:256 | WCAG 3 | KEEP | P3 (theme.rs: `control_line: 0x8c775a,` changed) | fails | keep |
| `on_amber_text_passes_4_5` | crates/app/src/theme.rs:265 | WCAG 4.5 | KEEP | P4 (theme.rs: `pub const ON_AMBER: u32 = 0x1c1814;` changed) | fails | keep |
| `theme_json_names_both_themes_and_the_bundled_fonts` | crates/app/src/theme.rs:270 | theme JSON contents | WEAK | P5/P6 not applied (compile error: unused format arg) | not verified | needles come from code constants (`DARK.name`, `SANS_FAMILY`); rewrite to literals "Nenrin Dark", "Inter" or delete |
| `row_cells_show_the_store_fields_the_examiner_expects` | crates/app/src/data.rs:162 | store to text (plan 3.2) | KEEP | cited: m2b-app | fails (cited) | keep |
| `issue_total_sums_the_exact_counts_of_every_report` | crates/app/src/data.rs:182 | store to text (plan 3.2) | KEEP | cited: m2b-app | fails (cited) | keep |
| `instants_print_with_seven_fraction_digits` | crates/app/src/data.rs:207 | store to text (plan 3.2) | KEEP | cited: m2b-app | fails (cited) | keep |
| `instants_before_1970_floor_toward_the_past` | crates/app/src/data.rs:217 | store to text (plan 3.2) | KEEP | cited: m2b-app | fails (cited) | keep |
| `account_joins_domain_and_user_with_a_backslash` | crates/app/src/data.rs:223 | store to text (plan 3.2) | KEEP | cited: m2b-app | fails (cited) | keep |
| `known_vector` | crates/core/src/hash.rs:162 | SHA-256 of "abc" (FIPS 180 vector); source_id = first 16 bytes (ADR-028) | KEEP | H1 (hash.rs: `copy_from_slice(&sha256[..16])` changed) | fails | keep |
| `large_file_spans_buffers` | crates/core/src/hash.rs:171 | streaming over >1 buffer | KEEP | H2 (hash.rs: `size += n as u64;` changed) | fails | keep |
| `missing_file_is_typed_error` | crates/core/src/hash.rs:180 | typed error, no panic (rule 3) | KEEP | H5 (hash.rs: `let mut file = File::open(path).map_err(io_err)?;` changed) | fails | keep (single-variant enum; only a panic break can fail it) |
| `guard_accepts_unchanged_file` | crates/core/src/hash.rs:186 | unchanged file passes guard (ADR-028) | KEEP | H3 (hash.rs: `if after.mtime != self.before.mtime {` changed) | fails | keep |
| `guard_detects_content_change_with_same_size` | crates/core/src/hash.rs:193 | SHA change detected | KEEP | cited: m2b-core item 1/4 #5 | fails (cited) | keep |
| `guard_detects_size_change` | crates/core/src/hash.rs:204 | size change detected | KEEP | cited: m2b-core item 1/4 #6 | fails (cited) | keep |
| `read_only_file_can_be_fingerprinted` | crates/core/src/hash.rs:215 | evidence opened read-only (rule 1) | KEEP | H4 (hash.rs: `let mut file = File::open(path)` changed) | fails | keep |
| `no_arguments_opens_the_empty_state` | crates/app/src/main.rs:184 | no args gives empty state | WEAK | N1 (main.rs: `let mut cli = Cli::default();     let mut args = args.in` changed) | fails | expected value is `Cli::default()` (code); rewrite to literal fields |
| `bench_and_out_are_parsed` | crates/app/src/main.rs:189 | --bench --out | KEEP | N2 (main.rs: `Some("--bench") => cli.bench = true,` changed) | fails | keep |
| `unknown_and_incomplete_arguments_are_errors` | crates/app/src/main.rs:196 | bad args rejected | KEEP | N3 (main.rs: `return Err(format!("unknown argument: {flag}` changed) | fails | keep |
| `bare_arguments_are_files_to_open_in_order` | crates/app/src/main.rs:202 | CLI / evidence safety | KEEP | cited: m2b-app | fails (cited) | keep |
| `a_non_utf8_file_name_is_kept_not_a_panic` | crates/app/src/main.rs:209 | CLI / evidence safety | KEEP | cited: m2b-app | fails (cited) | keep |
| `out_may_not_overwrite_an_existing_evtx_file` | crates/app/src/main.rs:226 | CLI / evidence safety | KEEP | cited: m2b-app | fails (cited) | keep |
| `out_may_not_name_an_input_even_without_the_evtx_extension` | crates/app/src/main.rs:235 | CLI / evidence safety | KEEP | cited: m2b-app | fails (cited) | keep |
| `out_may_replace_an_earlier_report_that_is_not_evidence` | crates/app/src/main.rs:245 | CLI / evidence safety | KEEP | cited: m2b-app | fails (cited) | keep |
| `store_matches_the_naive_scan_for_randomised_filters` | crates/core/tests/store_filter.rs:107 | filter equals naive oracle | KEEP | cited: m2b-core item 1/4 #9 | fails (cited) | keep |
| `unknown_timestamps_come_last_and_are_excluded_by_a_range` | crates/core/tests/store_filter.rs:137 | unknown excluded from range | KEEP | F1 (filter.rs: `let known = self.order.get(..self.known).unwrap_or_default()` changed) | fails | keep |
| `page_accessor_clamps_and_respects_direction` | crates/core/tests/store_filter.rs:172 | page clamp and direction | KEEP | F2 (filter.rs: clamp end to len-1) | **survives**; S7 fails it | strengthen: the 48..1000 page compares with `asc[48..]` taken from code; F2 cut the last row and did not fail: assert the length literal 2 too |
| `text_search_is_case_insensitive_for_unicode` | crates/core/tests/store_filter.rs:200 | case-insensitive Unicode search | KEEP | F3 (filter.rs: `for c in message.chars().flat_map(char::to_lowercase) {` changed) | fails | keep |
| `unseen_string_value_matches_nothing` | crates/core/tests/store_filter.rs:216 | unknown value matches nothing | KEEP | cited: m2b-core item 1/4 #10 (equivalent mutant survives) | fails (cited) | keep |
| `text_search_has_no_final_sigma_context_rule` | crates/core/tests/store_filter.rs:227 | per-char lowercase, query side | KEEP | cited: m2b-core item 1/4 | fails (cited) | keep |
| `assumed_timezone_rows_are_ranged_and_ordered_like_known_ones` | crates/core/tests/store_filter.rs:244 | AssumedTz ranged like known | KEEP | F2 (filter.rs: `let end = range.end.min(self.ids.len());` changed) | fails | keep |
| `final_sigma_in_the_message_matches_a_plain_sigma_query` | crates/core/tests/store_filter.rs:266 | per-char lowercase, message side | KEEP | cited: m2b-core item 1/4; audit 5 | fails (cited) | keep |
| `a_panic_in_the_loader_is_reported_as_died_not_as_a_cancel` | crates/app/src/loader.rs:124 | loader thread contract | KEEP | cited: m2b-app; audit 5 | fails (cited) | keep |
| `a_cancelled_load_is_a_failure_with_the_cancel_error` | crates/app/src/loader.rs:131 | cancel stays silent | KEEP | cited: m2b-app says not separately broken | not proven | break check pending: map `Cancelled` to Died |
| `opening_a_file_leaves_its_hash_size_and_mtime_unchanged` | crates/app/src/loader.rs:140 | loader thread contract | KEEP | cited: m2b-app; audit 5 | fails (cited) | keep |
| `a_missing_file_ends_in_an_error_not_a_hang_or_panic` | crates/app/src/loader.rs:153 | loader thread contract | KEEP | cited: m2b-app; audit 5 | fails (cited) | keep |
| `two_files_load_into_one_store_with_one_report_each` | crates/app/src/loader.rs:162 | loader thread contract | KEEP | cited: m2b-app; audit 5 | fails (cited) | keep |
| `zero_is_unknown` | crates/core/src/time.rs:124 | FILETIME 0 is no time (ADR-027) | KEEP | T1 (time.rs: `if ticks == 0 {` changed) | fails | keep |
| `unix_epoch_is_zero_ns` | crates/core/src/time.rs:131 | epoch tick = 0 ns | WEAK | T2 (time.rs: epoch constant +10 ticks) | **survives** (input is the code constant) | rewrite input to literal `116_444_736_000_000_000` (FILETIME spec) |
| `one_tick_is_100_ns` | crates/core/src/time.rs:137 | 100 ns per tick | WEAK | cited: m2b-core item 1/4 #1 | fails (cited) | rewrite input to literal 116_444_736_000_000_001; T2 epoch shift survives because input imports the constant |
| `pre_1677_is_flagged_not_clamped` | crates/core/src/time.rs:143 | out of range flagged, not clamped (rule 2) | KEEP | T1 (time.rs: `if ticks == 0 {` changed) | fails | keep |
| `max_filetime_is_out_of_range` | crates/core/src/time.rs:150 | u64::MAX out of range | KEEP | cited: m2b-core item 1/4 #3 | fails (cited) | keep |
| `upper_bound_is_exact` | crates/core/src/time.rs:155 | exact i64 boundary | WEAK | cited: m2b-core item 1/4 #3 | fails (cited) | expected value computed from `i64::MAX / NS_PER_TICK`; rewrite as literal 9_223_372_036_854_775_800 ns |
| `chromium_1_34e16_micros_is_exact` | crates/core/src/time.rs:168 | no f64 loss above 2^53 | KEEP | cited: m2b-core item 1/4 #2 | fails (cited) | keep |
| `micros_and_ticks_agree` | crates/core/src/time.rs:178 | two converters agree | KEEP | cited: m2b-core item 1/4 #2 | fails (cited) | keep |
| `filetime_never_panics` | crates/core/src/time.rs:188 | non-Ok carries sentinel, no panic (rule 3) | KEEP | T3 (time.rs: `_ => Instant::out_of_range(TsPrecision::Ns100),` changed) | fails | keep |
| `micros_never_panics` | crates/core/src/time.rs:196 | no panic on any u64 (rule 3) | KEEP | T5 (time.rs: `let ns = (i128::from(micros) - i128::from(WINDOWS_EPOCH_OFFS` changed) | fails | keep |
| `filetime_round_trips` | crates/core/src/time.rs:201 | FILETIME round-trips | KEEP | T4 (time.rs: `+ i128::from(FILETIME_UNIX_EPOCH_TICKS);     u64::tr` changed) | fails | keep |
| `normalises_a_logon_event` | crates/core/src/evtx_source.rs:667 | 4624 normalisation, target account | KEEP | E1 (evtx_source.rs: `("TargetUserName", "TargetDomainName"),         ("Su` changed) | fails | keep |
| `event_id_with_qualifiers_and_sysmon_user` | crates/core/src/evtx_source.rs:695 | EventID with Qualifiers; Sysmon DOMAIN\user | KEEP | E2 (evtx_source.rs: `Value::Object(o) => o.get("#text").and_then(scalar_u64),` changed) | fails | keep |
| `unnamed_data_and_user_data_become_message` | crates/core/src/evtx_source.rs:708 | unnamed Data and UserData in message | KEEP | E3 (evtx_source.rs: `parts.join(",")` changed) | fails | keep |
| `long_message_is_truncated_on_a_char_boundary` | crates/core/src/evtx_source.rs:721 | message cap on char boundary | KEEP | E4 (evtx_source.rs: `format!("{}…", s.get(..cut)` changed) | fails | keep |
| `nesting_beyond_the_depth_cap_yields_no_text` | crates/core/src/evtx_source.rs:730 | depth cap (rule 3) | KEEP | E5 (evtx_source.rs: `if depth > MAX_TEXT_DEPTH {` changed) | fails | keep |
| `missing_system_is_none` | crates/core/src/evtx_source.rs:743 | no System element is no event | KEEP | E6 (evtx_source.rs: `let system = event.get("System")?.as_object()?;` changed) | fails | keep |
| `timestamp_round_trips_through_ticks` | crates/core/src/evtx_source.rs:749 | ns to FILETIME conversion | KEEP | E7 (evtx_source.rs: `let ticks = ns.div_euclid(i128::from(NS_PER_TICK)) + i12` changed) | fails | keep |

## Not verified

- P5/P6 (theme JSON) did not compile; `theme_json_names_both_themes_and_the_bundled_fonts` has no break proof.
- No break run for `shared_types_are_send_and_sync` (compile-time), `committed_fixtures_match_the_manifest` (data check), `a_missing_file_is_an_io_error_before_anything_loads`, `level_column_holds_the_widest_word_with_its_shape`, `a_cancelled_load_is_a_failure_with_the_cancel_error`.
- Core mutations ran `-p nenrin-core` only; app tests were not run against them (so M1 survival is core-only).
- Ignored benchmarks not run (no release build per constraints).
- Sample-based tests skip silently outside CI when samples are missing (audit 4 f12, accepted); this run had samples.
- The lean-pass session is editing tests in parallel; rows reflect HEAD 44f7f1f only.

## Applied (after merging `integrate/lean`)

Test code only. Each changed test was broken once in a scratch copy (HEAD plus this diff); the break was reverted. fmt, clippy `-D warnings` and `cargo test --workspace` pass.

| Test | Action | Break | Result |
|------|--------|-------|--------|
| `assets::unknown_path_is_not_an_app_file` | deleted (TRIVIAL) | n/a | n/a |
| `rows::rows_are_deterministic`, `rows_differ_by_index`, `last_row_is_generated`, `time_is_monotonic` | deleted (TRIVIAL/WEAK, synthetic bench data) | n/a | n/a |
| `store::empty_store_builds` | deleted (TRIVIAL) | n/a | n/a |
| `table::the_first_column_is_time_and_the_widths_follow_the_plan` | deleted (TRIVIAL) | n/a | n/a |
| `table::truncation_counts_characters_not_bytes` | merged into `wide_characters_count_two_cells_and_combining_marks_none` (Greek α case) | `display_cells` returns byte length | fails |
| `load::cancel_during_the_second_file_returns_cancelled_not_a_partial_store` | deleted (DUPLICATE of `cancel_during_file_one...`) | n/a | n/a |
| `model::severity_mapping` | full EVTX level table 0..5, 255, None as literals | level 2 mapped to Medium | fails |
| `time::unix_epoch_is_zero_ns`, `one_tick_is_100_ns`, `upper_bound_is_exact` | inputs and expectations are FILETIME literals (`116_444_736_000_000_000`, `208_678_456_368_547_758`, `9_223_372_036_854_775_800`) | epoch constant +10 ticks | all three fail |
| `store::pre_sized_builder_gives_the_same_store` | also compares arena and message offsets/lengths | `with_capacity` pre-fills one arena byte | fails |
| `load::a_file_that_is_not_evtx_is_a_failed_report_not_a_load_error` | asserts status `Failed` and `FileInvalid` 1 | Failed status to Complete | fails |
| `load::source_ix_is_u16_so_65536_sources_fail_before_any_io` | adds 65,535 paths pass the limit (audit 5 f11a) | limit `>= 65_535` | fails |
| `store_filter::page_accessor_clamps_and_respects_direction` | asserts clamped page length 2 | clamp end to `len - 1` | fails |
| `bench::percentile_uses_nearest_rank` | p95 of 10 values is the 10th | `ceil` to `floor` | fails |
| `table::truncation_is_exact_arithmetic_on_the_monospace_advance` | exact-fit case 10 chars at 94 px | `>` to `>=` | fails |
| `main::no_arguments_opens_the_empty_state` | literal fields instead of `Cli::default()` | `synthetic` set by default | fails |
| `theme::theme_json_names_both_themes_and_the_bundled_fonts` | literal JSON needles from plan 6.2 | sans family `Arial` | fails |

Survivors: none among the changed tests.

Not applied (needs non-test code or a decision):
- `truncations_and_byte_flips_never_panic`: no known input panics the parser, so the `catch_unwind` guards stay unproven. Needs either a fuzz-found panicking sample (data) or a test hook in `evtx_source.rs` to force a panic (code change).
- `load::cancel_before_the_first_chunk_returns_cancelled`: kept; it survives each single cancel-check break because the other check catches it. It guards the pair.
- `golden_new_user_security` user/domain (ADR-032, M2c) and `bad_chunk_magic` `records_ok == 301`: need an independent record walk or the M2c fix.
