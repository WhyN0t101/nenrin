# R1 fix round: app agent report

Branch `feat/r1-fix-app`. Commits: `FIX: Clear and Clear all refilter through one replace path` (F2); `FIX: scan once after load, drop stale group counts and zone-stale results, pin brush edges` (F1, F3, F4, F5, F6, F11, W3). fmt, clippy `-D warnings`, `cargo test --workspace` pass. No window opened, nothing pushed, no new dependency.

## Findings

| Finding | Status | What | Test (fails without fix) | Break proof |
|---|---|---|---|---|
| F1 | fixed | `Dataset::first` makes the default result and the histogram in one `filter_with_histogram`; loader uses it (cancel flag honoured: cancel is `LoadError::Cancelled`); `show_loaded` seeds the context cache and strip from it and starts no scan; `run_filter` skips a scan when `strip::already_shown(shown, wanted)` (the `clear_all` that follows a load asks for the default). `Dataset::new` now takes the result. 5M: 1,412 MiB sum, 3 readings, see `benchmarks/r1-fix-app.md`. | `loader::a_load_ends_with_one_result_and_the_strips_histogram_from_the_same_scan`, `loader::a_cancel_during_the_first_scan_is_a_cancelled_load`, `strip::a_filter_equal_to_the_one_on_screen_needs_no_scan_and_any_other_does` | histogram dropped in `first`: caught; `already_shown` always false: caught. Cancel test not broken separately. |
| F2 | fixed | `clear`, `clear_all`, `set_form` share one path; `replacement_event` returns `Changed` when the form differs. | `filterbar::clearing_a_filled_form_owes_the_owner_a_changed_event`, `an_unchanged_form_emits_nothing` | event always `None`: caught. Not covered: that `clear` calls `set_form` (no GPUI test harness); window run. |
| F3 | fixed | New `groups::GroupRun` (counts, busy, tracker); `show_loaded` calls `reset()` and then recounts if the Groups tab is open. The core count itself has no cancel flag, so a running count finishes in the background and its result is dropped. | `groups::a_count_started_before_a_new_dataset_is_dropped_when_it_arrives`, `the_newest_count_is_kept_and_ends_the_busy_state` | `track.reset()` removed: caught. Wiring of `reset()` in `show_loaded`: window run. |
| F4 | fixed | The scan result is applied to `shell.dataset` at accept time, not to the dataset captured at request time. | `data::a_result_applied_to_the_dataset_in_force_keeps_its_zone_and_order` (pins the contract; the wiring is the removed capture) | `with_result` zone forced to UTC: caught. Wiring: window run. |
| F5 | fixed, limit stated | The brush cannot name the second reading of a repeated hour without an offset syntax in From/To, which is a design change, so none was made. When a brush's end texts read back as another instant (`strip::is_ambiguous`), the words say "repeated hour: read as the earlier time, use UTC for the later". The note shows while the range in force has the brushed texts. Not done: the time pivot (8a F5 second half) still writes the first hour; needs an owner decision (disable the pivot, or an explicit offset). | `strip::only_a_brush_in_the_repeated_hour_is_ambiguous_in_local_time`, `the_words_warn_about_a_repeated_hour_only_when_asked` | readback comparison inverted: caught; note switch off: caught |
| F6 | fixed (test) | Marker end offset pinned with a 4 ns span. | `strip::the_marker_includes_the_last_nanosecond_of_the_brush` | `+ i128::from(end)` removed: caught |
| F11 | fixed | A result with the same span and bucket count keeps a drag (`strip::drag_survives`); the empty strip state shows "Clear range" when a range is set (view only, no draw test). | `strip::a_drag_survives_a_result_with_the_same_buckets_and_not_another_span` | always-true: caught. Empty-state button: window run. |
| W3 | fixed (test) | `rawxml::load_with(config, ..)` seam. | `rawxml::raw_xml_goes_through_the_worker_never_the_ui_process` | `ParserMode::InProcess`: caught |
| N5 | measured | 5M sum 1,412 MiB (3 readings), 124 MiB under the gate. CI/Windows readings still pending (`perf.yml`). | n/a | n/a |
| F7, F8, F9, F10, F12 | not mine | orchestrator / core (brief). | | |

## Pending window runs (owner on workspace 3; the orchestrator launches)

Command for all: `cargo run --release -p nenrin-app -- /abs/path/tests/samples/security_big_sample.evtx` (absolute paths).

1. Clear all refilters: set a Channel and Text filter, press "Clear all". Look for: table, strip and status bar all return to the full set at once; same for the per-control clear.
2. No second scan after load: open a 1M set. Look for: strip drawn at the end of the load with no "Filtering" dim; with a filter active, open another file: the table shows the full set, no flicker of a rescan. Also `--bench` on a 5M set: `peak_rss_mib` near 1,4xx.
3. Reopen during a group count: Groups tab open on a 1M set, open another file while "counting" shows. Look for: no old counts appear after the new file shows; counts for the new file follow.
4. Zone toggle during a scan: 1M set, change a filter and press Ctrl+Shift+T before the table updates. Look for: table, strip and filter bar labels all in the new zone.
5. Repeated hour: Local zone on a date with a clock change (UTC cannot show it), brush in the repeated hour. Look for: the words end with the repeated-hour note.
6. Drag while a result lands: drag over the strip while typing a filter in another field. Look for: the drag survives a result with the same buckets.
7. Empty strip with a range: type a From/To range that matches only events without a time. Look for: "Clear range" in the empty state.
