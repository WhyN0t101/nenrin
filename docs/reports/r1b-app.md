# R1b app report

Branch `feat/r1b-app`, from `integrate/r1`. No new dependency, no `unsafe`, no `TWEAK:` line,
no window opened, nothing pushed. `theme.rs` untouched.

## Commits
| Commit | Why |
|---|---|
| `ADD: histogram strip with brush, inspector pivots and groups tab` | Items 1 to 4 (one commit: `shell.rs`, `filterbar.rs`, `pane.rs` overlap) |
| `FIX`/`TEST` follow-up commit, this report, `AGENTS.md` row, `benchmarks/r1b-app.md` | zone-aware pivot test (a break survived), docs |

## Items
1. **Strip (A2).** `strip.rs` (pure) and `stripview.rs` (view): 1,024 buckets from core, bars drawn on a canvas (columns merge when the strip is narrower than 1,024 px, 2 px minimum bar), 3 to 6 axis labels in the displayed zone with the date on the first and where it changes, "N events without a usable time" (singular, "(excluded by the time range)" when brushed), "No events to chart." state. The strip is not shown until the first histogram arrives; at 60% opacity while a slow filter runs. Tests: `strip::columns/bar_height/axis_labels/unknown_time_line` tests.
2. **Brush (A3).** Drag or click selects whole buckets (core `bucket_range`), release writes From and To (displayed zone, `strip::range_texts`) into the filter bar through the new `FilterBar::set_form`; the filter is then built from the text exactly as for typing, so fields and table always agree. Clear range button and Escape (strip focused; a click on the strip focuses it) empty both fields. The brushed range is marked from the filter in force, so typed From/To mark it too; open ends read "start" or "end". Tests: `a_brush_in_utc_becomes_the_literal_field_texts`, `a_brush_over_the_spring_forward_gap_uses_the_offset_at_each_end`, `the_field_texts_parse_back_to_the_brushed_instants_in_both_zones`, `a_brush_in_the_repeated_hour_reads_back_as_the_earlier_instant`, `a_drag_selects_the_buckets_between_its_ends_in_either_direction`, `a_pixel_maps_to_its_bucket_and_clamps_at_the_edges`, `the_brush_marker_is_clamped_...`, `the_brush_words_...`, `an_open_ended_range_...`.
3. **Pivots (A4).** `pivots.rs`: "Find related" at the bottom of the Fields tab, four buttons from core `pivot_filter`; disabled with the reason in words under it; applied by `pivots::applied` (replaces only the fields it names; time in the displayed zone). Tests: `pivots::*` (5).
4. **Groups (B2).** `groups.rs` plus a fourth tab "Groups": column buttons, rows with label, count, 4 px bar, "In filter" check, Level rows with the severity shape, "Other" and "Without a value" lines; click toggles the value in the matching filter control via `set_form`. `group_counts` runs in the background, tab open only, own generation (`FilterTracker`), 60% opacity while counting. Tests: `groups::*` (6).
5. **Tokens.** All six R1b `Palette` tokens are read (`strip_bar`, `brush_fill`, `brush_edge`, `unknown_time_text`, `group_bar`, `group_row_hover`). The orchestrator can drop their `#[allow(dead_code)]` (file not mine).

## Cache (owner decision)
`ContextCache` holds one `Histogram` keyed by the filter with `time_range` removed; reset on a new dataset. `strip::plan` gives `Scan::Narrow` on a hit, `Scan::Full` otherwise. Tests: `only_a_time_range_change_reuses_the_cached_histogram` (same `Arc`, result equals `Store::filter`, clearing the brush also hits), `a_change_to_any_other_field_rescans` (7 fields, with and without a brush), `a_new_dataset_empties_the_cache`, `a_stale_scan_is_dropped_and_does_not_fill_the_cache` (via `FilterTracker`), `a_cancelled_scan_returns_nothing_for_either_plan`.

**Deviation, needs a decision.** `FilterResult`'s fields are `pub(crate)` in core and there is no public way to build a narrowed result, so the app cannot "only narrow" the cached wide result. On a hit it reuses the cached histogram and runs `filter_cancellable` with the range, which scans only the rows inside the range (binary search on `rows_in_range`), never the whole store. Cost per brush change is proportional to the brushed rows, not to 5M. Caching the wide result too would cost one more copy of the ids (20 MB at 5M) and still needs a core `FilterResult` narrowing method (core file, not mine). Clearing the brush rescans fully (about plain-filter cost). Not measured here (no window).

## Break proofs (each applied alone, tests run, reverted)
Cache key keeps the time range; lookup inverted; accept keeps a stale result; accept never stores; zone ignored in the text; brush end ignores the second bucket; bucket `floor` to `ceil`; columns do not merge; no minimum bar; no exclusion note; open end not worded; narrow scan ignores the filter; click never removes; remove drops all values; event id order; user pivot writes computer; wrong reason word: all failed a test. **Survived, fixed:** time pivot ignoring the zone passed (all pivot tests used UTC); added `the_time_pivot_writes_the_fields_in_the_displayed_zone` (fixed-rule Eastern zone, 01:55 to 03:05 across the spring gap), which fails on that break.

## Checks
`cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (run under `ulimit -v`): pass.

## Skipped or not verified
- Draw tests: no harness (as in R1). Nothing is rendered.
- Strip edge resize, strip arrow-key brush and Enter (design proposals), hover tooltip (the hovered bucket's range and count appear in the words line under the strip instead), Combobox column chooser (plain buttons instead).
- Strip height is 84 px, not 64: bars 44, axis 20, and one more 20 px row for the range words and the unknown-time line, so they do not collide with axis labels.
- Fall-back hour: a brush in the second 01:30 of a clock change reads back as the first (`utc_from_local` rule, documented by a test); the From and To fields cannot name the second one.
- After a load the app runs one extra scan to get the first histogram (the default result built in `Dataset::new` has none).
- Possible existing issue, not touched: `FilterBar::clear`/`clear_all` set `self.form = next` in `reset_controls` before `apply(next)`, whose equality check then returns without emitting; whether a clear refilters rests on the input change events. `set_form` emits explicitly. Check "Clear all" with only a picker value set in the window run.
- Memory and speed gates: not measured, see `benchmarks/r1b-app.md`.

## Pending window run (owner on workspace 3; launch with absolute paths)
Build: `cargo build -p nenrin-parser -p nenrin-app`, then `cargo run -p nenrin-app -- /abs/path/tests/samples/security_big_sample.evtx` (62k) and a 1M set (17 copies).
1. **Strip at 62k and 1M.** Bars visible above the table, axis labels, words under the left end; strip absent before the first result. Look for: bars not stacked at an edge, unknown-time line only when such rows exist, no layout jump when it appears.
2. **Brush then clear.** Drag across bars: the range is marked live, on release From and To fill in the displayed zone and the table narrows; click one bar: its bucket; Clear range and Escape (click the strip first) empty both fields. Status bar `filter N ms` while dragging at 1M stays small; the bars do not change while brushing.
3. **Brush plus text filter.** Type a message term, then brush: bars show the term's distribution, table is term and range; change the term: bars change.
4. **Zone.** Ctrl+Shift+T with a brush: the fields keep their digits and read in the other zone (existing N3 rule); axis labels and words follow the zone.
5. **Pivot from an event.** Select a row; Fields tab, bottom: four buttons fill Computer, User, Provider and Event ID, From and To (5 minutes either side) and the table follows. A row shown as "unknown time": the time button is disabled with its reason.
6. **Groups click-to-filter.** Groups tab, each column: counts match the table; click a group: the control shows it, table, strip and counts update; click again removes it; "Other" and "Without a value" lines appear when they apply. 1M: switching columns does not freeze.
7. **Light and dark.** Ctrl+Shift+L on all of the above: bar, brush edge, unknown-time text and group bar readable; row hover visible.
8. **Clear all** with only a Level picked (see the note above).
