# R1 app report

Branch `feat/r1-app`, base `integrate/r1` (merged twice: worker API, then export and F2 core).

## Commits
| Commit | Why |
|---|---|
| `5c062d9` ADD: worker loads, light theme key, window minors, no rescan on zone switch | Items 1, 2, 5, 6, 7 (one commit: the files overlap, `shell.rs`, `data.rs`, `inspector.rs`) |
| `87d993e` ADD: measure 5M peak memory of a worker load (A6-07) | Item 8, ignored test `perf_peak_rss_5m_worker` |
| `d79c3ac` ADD: export action (Ctrl+E), cancel a stale filter scan (F2) | Items 3 and 4 |
| this report, `benchmarks/r1-app.md` | |

## Items (one line each)
1. Worker: `loader::spawn` uses `load_evtx_with(.., ParserMode::Worker, ..)`, `rawxml::load` uses `raw_xml_with(ParserMode::Worker, ..)`; `InProcess` appears nowhere in `crates/app`. A lost worker is a partial source; status bar says `N partial source(s)`, the issues list prints the T3 words. Tests: `loader::a_worker_that_cannot_start_leaves_a_partial_source_with_its_issue_in_words`, `shell::one_issue_is_singular` (partial note).
2. `Dataset` keeps `Filter` and sort (`filter()`, `sort()`, `with_result(filter, result)`; the table writes its order with `set_sort`). Tests: `data::the_dataset_keeps_the_filter_and_sort_of_the_view_through_every_rebuild`, `table::flipping_the_sort_is_recorded_on_the_dataset`.
3. Export: Ctrl+E opens a panel (CSV, JSONL), `cx.prompt_for_new_path` picks the path (GPUI's own, no new dependency), background write, progress and Cancel in the status bar, result line with rows, output name, SHA-256 and manifest name. Never replaces an existing file (`overwrite: false`; the sentence asks for another name). Tests in `exporter.rs`: rows equal the filtered view and manifest names filter, row count and hash (hash checked against `fingerprint_file` of the written file); zone and order recorded; descending first row is newer; cancel leaves no file; evidence path refused and file unchanged; existing file kept; drop cancels; result and name sentences.
4. F2: `FilterTracker` owns the cancel flag of the newest scan; `request()` and `reset()` set the old one; the scan uses `store.filter_cancellable`, a cancelled scan returns nothing and the stale-result guard stays. Tests: `tracker::a_newer_request_cancels_the_older_scan_and_not_its_own`, `a_new_dataset_cancels_the_running_scan`.
5. N3: `FilterForm::has_time_range`; `FilterBar::set_zone` emits `Changed` only when it is true. Test: `form::only_a_typed_from_or_to_makes_the_zone_matter`. The one-line wiring in `set_zone` has no test of its own (needs a window context).
6. Window minors: `inspector::size_text` (exact bytes below 1 MB), `locator_text` and `rendered_note` ("chunk record N" and `EventRecordID M` read from the XML), Verify hash on a missing file now stays in the moved state with expected path, size and SHA-256 (`expected_lines` also on the wrong-file state). Chosen files are checked by the worker with `SourceCheck::Sha256` (F6); `verify_chosen` is gone. Tests: `inspector::small_files_show_exact_bytes_without_a_zero_mb_suffix`, `the_rendered_note_names_the_chunk_record_and_the_xml_event_record_id`, `the_source_lines_keep_the_expected_path_size_and_hash`, `rawxml::verifying_a_missing_original_stays_in_the_moved_state_with_the_expected_path`, `a_copy_of_the_same_size_with_another_byte_is_refused_by_sha256`, `a_different_file_is_refused_in_words_before_any_xml_is_shown`, `the_xml_event_record_id_is_read_from_the_record_not_the_locator`.
7. Theme: `ToggleTheme` on Ctrl+Shift+L calls the existing `theme::toggle`; default dark, no persistence (orchestrator assumption); the table bar reads `Palette::for_mode(dark).selection_bar`. Test: `table::the_selection_bar_uses_the_light_safe_colour_in_light_mode` (literals from design doc 6.3). The key binding has no test (window needed).
8. A6-04 and A6-07: `benchmarks/r1-app.md`. A6-04 stays unexplained; A6-07 5M sum 1,526 MiB against 1,536 MiB.
9. Draw tests: none. The app has no draw-test harness, so the export panel, the partial-source status and the selection bar colour are covered through their data functions only. Window checks below.

## Break proofs
Every break below was applied, the named test failed, and the break was reverted. Final run: 123 passed, 4 ignored (perf), clippy `-D warnings` and `fmt --check` clean.

| Break | Failed |
|---|---|
| `ParserMode::Worker` to `InProcess` in `loader.rs` | `a_worker_that_cannot_start_...` |
| partial count ignores `Partial` | same test |
| chosen file checked with `SizeAndMtime` | `a_copy_of_the_same_size_...`, `a_different_file_is_refused_...` |
| `FileMissing` mapped to `Failed` | `a_missing_source_file_...`, `verifying_a_missing_original_...` |
| `size_text` always adds MB | `small_files_show_exact_bytes_...` |
| note drops `EventRecordID` | `the_rendered_note_...` |
| `expected_lines` drops size and hash | `the_source_lines_keep_...` |
| XML id parse off by one | `the_xml_event_record_id_...` |
| selection bar always dark token | `the_selection_bar_uses_...` |
| `has_time_range` always true | `only_a_typed_from_or_to_...` |
| table does not write sort to dataset | `flipping_the_sort_is_recorded_...` |
| `with_result` or `with_zone` resets sort | `the_dataset_keeps_the_filter_and_sort_...` |
| export `filter` replaced by default | `the_export_holds_exactly_the_rows_...` (needed the manifest filter assertion, added) |
| export `dir` forced ascending | `the_manifest_names_the_zone_and_the_order_...`, `descending_order_...` |
| export `zone` forced UTC | `the_manifest_names_the_zone_...` |
| `overwrite: true` | `an_existing_output_is_not_replaced` |
| handle drop does not cancel | `dropping_the_handle_cancels_the_export` |
| cancel not passed to core | `a_cancelled_export_leaves_no_file` |
| `Cancelled` gives a message | `a_cancelled_export_leaves_no_file` |
| `request()` or `reset()` does not cancel | the two tracker tests |

Not break-proved: the progress counter in `exporter::write` (`written.store`) has no test; the Ctrl+E, Ctrl+Shift+L bindings and the `set_zone` wiring have none.

## Skipped or not verified
- Draw tests (item 9): no harness.
- A worker killed by hand during a real load: only the "worker cannot start" path is tested in the app; kill and crash paths are core's tests.
- Windows: not run. `exporter` default folder uses `HOME` or `USERPROFILE`.
- Export of a loaded set whose worker failed (partial): not tried.
- `theme.rs` still has `#[allow(dead_code)]` on `selection_bar`; it is now read, so the orchestrator can remove it (file not mine).
- App tests need the worker binary: `cargo build -p nenrin-parser` first (`cargo test --workspace` builds it). The test build finds it in any folder above the test executable. The shared target folder let another session replace the test binary once during my runs (stale test names appeared); a rerun was clean.
- `tests/samples` was a symlink to the main checkout for the measurements, not committed.
- Release build for measurement: announced, 47 s.

## Pending window run (owner on workspace 3; the orchestrator launches with absolute paths)
Build first: `cargo build -p nenrin-parser -p nenrin-app`, then `cargo run -p nenrin-app -- /abs/path/tests/samples/security_big_sample.evtx` (worker is `target/debug/nenrin-parser` beside `nenrin`).
1. Worker kill during a load (1M set, 17 copies): `kill -9 $(pidof nenrin-parser)` by hand. Window stays alive, status bar shows `N partial source(s)`, issues button lists "the parser process stopped unexpectedly; the source is partial", the other copies' rows stay.
2. Export at 62k and 1M: Ctrl+E, Export CSV and Export JSONL. Look for: save dialog with `<name>-export.csv`, status bar progress then the result line, `sha256sum` of the file equals the line, `<file>.manifest.json` lists sources, filter, sort, `display_zone`, `row_count`. Repeat with a filter active, with Ctrl+Shift+T (Local) and with the Time column sorted descending; the file must follow all three. Pick an existing name: sentence asks for another name, file unchanged. Cancel during the 1M export: no file, no `.tmp` left.
3. Light theme on every view: Ctrl+Shift+L on the empty state, table, inspector (three tabs), issues list, export panel, empty result, busy dimming; selected-row bar clearly visible in light (brown `#7d4f12`); Ctrl+Shift+L back to dark. Restart is dark.
4. Filter cancel under a slow scan: no 62k or 1M set here is slow enough (scans take under 15 ms); watch only that typing quickly in the text box at 1M shows the last result and no flicker. Zone switch with no From or To typed: no `filter N ms` update in the status bar; with a From typed: it updates.
5. The three window minors: Provenance size of `new-user-security.evtx` reads `69,632 bytes`; Locator reads `chunk 0, chunk record 1` and the Raw XML note ends `EventRecordID 111`; move the file away, open Raw XML, click Verify hash: the pane keeps `Expected:`, size and SHA-256 lines.
