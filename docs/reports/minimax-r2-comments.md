# minimax r2: doc comments for app and parser public items

Scope: `crates/app/src/**/*.rs` and `crates/parser/src/**/*.rs`. Only `///` lines were added; no
code, signature, attribute, import, test or existing comment was touched. Style follows commit
`ebcedd3` (core pass).

Method: every item declared `pub` (function, struct, enum, trait, method) was scanned for a `///`
line above it, looking through attributes. Each item below was read with its callers before the
comment was written.

## Commented (9)

| File:line | Item | Comment |
|-----------|------|---------|
| `crates/app/src/bench.rs:46` | `Sequence::new` | A run started at `started`; `expects_load` when a file load must finish before frames count. |
| `crates/app/src/bench.rs:57` | `Sequence::load_finished` | The loader finished at `at`; only the first such instant counts. |
| `crates/app/src/bench.rs:62` | `Sequence::table_created` | The table over the result existed at `at`; only the first such instant counts. |
| `crates/app/src/exporter.rs:44` | `ExportHandle::cancel` | Asks the export thread to stop; whatever it wrote so far is removed. |
| `crates/app/src/exporter.rs:54` | `ExportHandle::try_finish` | `Some` once the export thread answered, `None` while it still writes. |
| `crates/app/src/exporter.rs:140` | `extension` | File extension of `format`, for the name the save prompt starts with. |
| `crates/app/src/groups.rs:70` | `Column::name` | Label of this column's button in the Groups tab chooser. |
| `crates/app/src/groups.rs:82` | `Column::key` | Core group key the tab counts by. |
| `crates/app/src/stripview.rs:70` | `Strip::new` | A strip with no result yet; the owner calls `set` when one arrives. |

## Skipped

| Item | Reason |
|------|--------|
| Every `pub` struct, enum and trait in `crates/app/src` (`Dataset`, `FilterForm`, `FormErrors`, `Kind`, `Facet`, `FilterBar`, `FilterBarEvent`, `Done`, `ExportHandle`, `GroupRun`, `Column`, `Fields`, `Provenance`, `Recorded`, `Detail`, `RawXml`, `MovedReason`, `Finished`, `LoadHandle`, `Sequence`, `Palette`, `Source`, `Timeline`, `TimelineDelegate`, `TimelineEvent`, `Strip`, `StripEvent`, `Row`, `ZoneMode`, `OffsetProvider`, `Utc`, `SystemLocal`, `FixedOffset`, `FilterTracker`, `AppAssets`) | Already documented. |
| All other `pub fn` and `pub` methods in `crates/app/src` | Already documented. |
| `crates/parser/src/main.rs` | No `pub` item: `main`, `serve`, `parse`, `watch_stdin` and `memory_limit_arg` are private, and the two `EXIT_*` constants are private too. |
| `pub` constants (`groups::ALL`, `groups::LIMIT`, `table::ROW_HEIGHT`, `table::HEADER_HEIGHT`, `pane::INSPECTOR_WIDTH`, `theme::DARK`, `theme::LIGHT`, `theme::AMBER`, `theme::ON_AMBER`, `theme::DIMMED_TABLE_OPACITY`, `rows::ROW_COUNT`, `data::UNKNOWN_TIME`, `data::OUT_OF_RANGE_TIME`, `assets::MONO_FAMILY`, `assets::SANS_FAMILY`, `stripview::STRIP_HEIGHT`) | Not a function, struct, enum, trait or method; out of scope. |
| `pub` struct fields and enum variants | Out of scope by the brief. |
| `pub(crate)` and private items | Out of scope by the brief. |
| Methods in `impl Trait for Type` blocks (`Render`, `EventEmitter`, `OffsetProvider`, `SearchableListItem`, `AssetSource`, `Drop`, `Debug`) | Not declared `pub`; they carry the trait's own documentation. Left as they are, as in the core pass. |
| Items under `#[cfg(test)]` (`data::test_dataset`, `data::test_dataset_at_level`, test modules) | Out of scope by the brief; both named functions already carry a doc comment. |
| `crates/core/src` | Not in this task's file list. |

## Checks

- `cargo fmt --all -- --check`: passes.
- `cargo build`, `cargo check`, `cargo clippy`, `cargo test`: not run, as the brief requires.
- `git diff main...HEAD` for this commit: 9 added `///` lines plus this report.
