# Nenrin user guide (v0.1)

Nenrin opens Windows Event Logs (`.evtx`) read-only and shows them as one timeline. This page lists every shortcut and control. Each claim names the file it was read from. v0.1 is a development build, not for casework.

## Start and open files

- `nenrin [FILE.evtx...]` opens the window; with no file it shows the empty state. Other flags: `--synthetic`, `--bench`, `--out FILE`. <!-- crates/app/src/main.rs: parse_args, show_table -->
- `Ctrl+O`, or the `Open file…` button of the empty state, opens a file picker for one or more files; several files merge into one timeline. There is no drag-and-drop. <!-- crates/app/src/main.rs: KeyBinding "ctrl-o"; crates/app/src/shell.rs: prompt_open, empty_state -->
- Parsing runs in a separate `nenrin-parser` process, never in the app. The worker is capped at 2 GiB, is killed when the app closes, and is stopped if it goes silent for 60 s. <!-- crates/app/src/loader.rs: spawn, ParserMode::Worker; crates/core/src/host/limits.rs: DEFAULT_MEMORY_LIMIT; crates/core/src/host/mod.rs: SILENCE_TIMEOUT, HELLO_TIMEOUT, CANCEL_GRACE -->
- While loading, the status bar shows `Loading X MB of Y MB · N events · M issues` and a `Cancel` button. <!-- crates/app/src/shell.rs: status_bar -->
- A file that is not readable EVTX leaves the current view untouched and shows `Could not open: …` with a `Dismiss` button. <!-- crates/app/src/loader.rs: rejection, Finished::Rejected; crates/app/src/shell.rs: poll_load, status_bar -->

## Table

- Eight columns: Time, Level, Event ID, Provider, Channel, Computer, User, Message. <!-- crates/app/src/table.rs: SPECS -->
- The Time column is frozen on the left and is the only sortable one; clicking its header flips between oldest-first and newest-first. Rows without a usable time stay last in both directions. <!-- crates/app/src/table.rs: columns, perform_sort; crates/core/src/filter.rs: FilterResult::rows -->
- A cell that does not fit shows its full text in a tooltip after 500 ms (capped at 2,000 characters). The Time cell has no tooltip. Level 0 shows `Information` with a `LogAlways` tooltip. A row with no usable time reads `unknown time` or `out of range`. <!-- crates/app/src/table.rs: TOOLTIP_DELAY, TOOLTIP_MAX_CHARS, LOG_ALWAYS_TIP, cell; crates/app/src/data.rs: UNKNOWN_TIME, OUT_OF_RANGE_TIME -->
- With the table focused: `j` and `k` move the selection, `g g` jumps to the first row, `G` (`shift-g`) to the last, `Ctrl+C` copies the selected row as eight tab-separated fields. These keys do nothing while a text field has focus. <!-- crates/app/src/table.rs: bind_keys, KEY_CONTEXT, row_tsv -->

## Filter bar

Two rows sit above the table. <!-- crates/app/src/filterbar.rs: render -->

- Row 1: message search, `From`, `To`, `Clear all`. Row 2: `Level`, `Event ID`, `Channel`, `Provider`, `Computer`, `User`. <!-- crates/app/src/filterbar.rs: search_row, facet_row -->
- Fields combine with AND across fields and OR inside one field; an empty field does not constrain. <!-- crates/core/src/filter.rs: module doc, Filter -->
- Message search is a case-insensitive substring of the message; a field holding only spaces does not constrain. Typing waits 150 ms before the scan runs; picks, brushes, pivots and group clicks run at once. <!-- crates/core/src/filter.rs: Filter::text; crates/app/src/form.rs: to_filter; crates/app/src/shell.rs: TEXT_DEBOUNCE; crates/app/src/filterbar.rs: FilterBarEvent::Changed -->
- `From` and `To` take `YYYY-MM-DD HH:MM:SS` with an optional fraction of up to nine digits, read in the displayed zone. The range is inclusive, and rows without a usable time never match it. Wrong text gets a red underline on the field and a message under the bar, and no scan runs. <!-- crates/app/src/form.rs: TIME_HINT, parse_end, to_filter; crates/app/src/tz.rs: parse_wall_ns; crates/core/src/filter.rs: Filter::time_range; crates/app/src/filterbar.rs: field_line, error_line -->
- `Event ID` takes ids separated by commas, spaces or tabs, and ranges such as `4720-4726`; at most 10,000 ids. <!-- crates/app/src/form.rs: parse_event_ids, MAX_ID_RANGE -->
- The pick lists are searchable and multi-select. `Channel`, `Provider`, `Computer` and `User` list the values of the load with their row counts, which do not change with the filter; `Level` is a fixed list of the six EVTX levels. <!-- crates/app/src/filterbar.rs: set_store, facets, level_facets, picker -->
- A scan slower than 150 ms dims the table and the strip and shows `Filtering`; the status bar shows `filter N ms` when it ends. <!-- crates/app/src/shell.rs: SLOW_FILTER, status_bar; crates/app/src/theme.rs: DIMMED_TABLE_OPACITY -->
- When nothing matches, the table area lists the active filters with a remove button each, plus `Clear all filters`. <!-- crates/app/src/shell.rs: empty_result -->

## Time histogram and brush

- The strip above the table charts the rows the filter matches *without* its time range, in 1,024 buckets, so a brushed window still shows the events around it. <!-- crates/core/src/histogram.rs: filter_with_histogram; crates/app/src/strip.rs: BUCKETS, plan, scan; crates/app/src/shell.rs: context -->
- Drag or click on the bars to set `From` and `To` to the buckets between the ends; the filter follows as if typed. `Clear range` or `Escape` (after a click has focused the strip) empties both fields. <!-- crates/app/src/stripview.rs: press, moved, release, key, StripEvent; crates/app/src/shell.rs: strip_event -->
- The line under the bars names the hovered bucket (`… to … · N events`) or the brushed range (`From … to … · N of M events`). Rows without a usable time are counted in words beside it. <!-- crates/app/src/stripview.rs: words; crates/app/src/strip.rs: brush_words, unknown_time_line -->
- The strip has its own axis labels; it is a density chart, not a scrollbar. <!-- crates/app/src/stripview.rs: render, axis_labels -->

## Inspector

- `F10` shows or hides the inspector on the right; it follows the selected row. <!-- crates/app/src/main.rs: KeyBinding "f10"; crates/app/src/shell.rs: toggle_inspector, select -->
- **Fields**: the UTC instant, the local instant when the zone toggle is on, the raw FILETIME in decimal and hex, the time status in words, the level, event ID, provider, channel, computer, user, domain, message and flags. Text fields have a `Copy` button. <!-- crates/app/src/pane.rs: fields_view, field; crates/app/src/inspector.rs: Fields, raw_time_text, time_status_text -->
- **Provenance**: source file, its index, the locator (`chunk N, chunk record M`), the row id, and the size, modified time and SHA-256 recorded when the file was read. <!-- crates/app/src/pane.rs: provenance_view; crates/app/src/inspector.rs: Provenance, Recorded, locator_text -->
- **Raw XML**: the record's XML is re-read from the source file by the worker when the tab opens or the row changes. A line says which chunk and record it came from, and `Copy` puts the XML on the clipboard. <!-- crates/app/src/shell.rs: set_tab, select, load_raw; crates/app/src/inspector.rs: rendered_note; crates/app/src/pane.rs: raw_view -->
- If the source file is missing or its size or modified time changed, the pane names the expected path, size and SHA-256 and offers `Choose file…` and `Verify hash`. The original path is checked by size and modified time; a file you choose is checked by size and SHA-256, and a file that differs is refused. <!-- crates/app/src/rawxml.rs: load, SourceCheck, map_error; crates/app/src/pane.rs: raw_view; crates/app/src/inspector.rs: expected_lines -->
- **Find related** (under Fields) has four pivots: `Same computer`, `Same user`, `Same provider and event ID`, `Within 5 minutes` either side of the row's time. A pivot replaces only the fields it names and keeps the rest. A pivot that cannot be built stays visible, disabled, with the reason in words. <!-- crates/app/src/pivots.rs: options, applied, no_time_reason; crates/core/src/pivot.rs: WINDOW_NS, pivot_filter -->
- **Groups**: counts of the rows shown, by `Level`, `Event ID`, `Channel`, `Provider`, `Computer` or `User`. The 50 largest groups are listed, then `Other` and `Without a value`. A click adds the value to its filter field, a second click removes it; a value already in the filter is marked `✓ In filter`. <!-- crates/app/src/groups.rs: Column, LIMIT, toggled, other_line, without_value_line; crates/app/src/pane.rs: groups_view -->

## Export

- `Ctrl+E` opens or closes the export panel. It does nothing before a file is loaded or while an export runs. <!-- crates/app/src/main.rs: KeyBinding "ctrl-e"; crates/app/src/shell.rs: toggle_export_panel -->
- `Export CSV…` or `Export JSONL…` asks where to save, starting from your home folder and the name `<first source>-export.<csv|jsonl>`, then writes in the background. The status bar shows `Exporting X of Y rows` with `Cancel`. <!-- crates/app/src/shell.rs: start_export, status_bar; crates/app/src/exporter.rs: suggested_name, spawn -->
- The file holds the rows shown, in the order shown, with the columns `timestamp_utc`, `time_status`, `raw_timestamp`, `level`, `event_id`, `channel`, `provider`, `computer`, `user`, `message`, `source_file`, `record_id`. The timestamp column is always UTC, whichever zone is displayed. <!-- crates/core/src/export.rs: COLUMNS, Cells::of, write_rows -->
- A manifest is written beside the file as `<name>.manifest.json`: tool and parser versions, every source with its path, size, modified time, SHA-256, status and issue counts, the filter, the sort order, the displayed zone, the format, the row count, the output's SHA-256 and the export time. <!-- crates/core/src/export.rs: manifest_path, manifest_json, filter_fields -->
- An existing file is never replaced, and an output that names an evidence file is refused; a cancelled or failed export leaves nothing behind. The status bar then shows the row count, the output's SHA-256 and the manifest name, with `Dismiss`. <!-- crates/app/src/exporter.rs: write, error_text, outcome_text; crates/core/src/export.rs: ExportRequest::overwrite, refuse_evidence, TempFile -->
- CSV cells that a spreadsheet would run as a formula get a leading `'`, control characters and bidirectional controls are stripped except a line break, which stays inside its quoted cell. JSONL keeps the raw values. <!-- crates/core/src/export.rs: module doc, csv_cell, is_bidi_control -->

## Time zone and theme

- `Ctrl+Shift+T`, or the title-bar button, switches between UTC and local time. Stored instants do not change: the Time header, the status bar, the strip labels and the `From`/`To` placeholders follow. Typed `From` and `To` texts are rewritten so that they keep the same instants; a text the new zone cannot name stays as typed and the filter is re-run. <!-- crates/app/src/main.rs: KeyBinding "ctrl-shift-t"; crates/app/src/shell.rs: toggle_zone, title_bar; crates/app/src/filterbar.rs: set_zone; crates/app/src/form.rs: retext_time; crates/app/src/tz.rs: ZoneMode -->
- `Ctrl+Shift+L`, or the title-bar button, switches between the dark theme (the default) and the light theme. <!-- crates/app/src/main.rs: KeyBinding "ctrl-shift-l"; crates/app/src/shell.rs: title_bar; crates/app/src/theme.rs: module doc, toggle -->

## Status bar

- `N of M · filter N ms · N partial sources · memory X · UTC|Local`. Memory is read on Linux only; elsewhere it shows a dash. <!-- crates/app/src/shell.rs: status_bar, partial_note, resident_bytes -->
- When a load counted issues, a button on the right opens a panel that lists up to 1,000 of them with the exact total. <!-- crates/app/src/shell.rs: issues_panel, ISSUES_SHOWN; crates/core/src/evtx_source.rs: MAX_STORED_ISSUES -->

## Not in v0.1

Query language, facets rail, saved cases or annotations, multi-row selection, drag-and-drop, session and process keys, a CLI, and any source other than EVTX. <!-- docs/09-review-and-v0.1-scope.md: sections 3 and 4 -->
