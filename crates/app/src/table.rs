//! The timeline table (UI plan section 3): 24 px rows, 13 px text, explicit line height,
//! zero vertical padding, single-row selection with a bar, Time sort, tooltips.
//! Rows come from a loaded store (slice U2) or, for `--synthetic` and `--bench`, from the
//! synthetic generator.

use std::{rc::Rc, sync::Arc, time::Duration};

use gpui_kit::{
    App, AppContext as _, ClipboardItem, Context, Edges, Entity, EventEmitter, FontWeight,
    InteractiveElement as _, IntoElement, KeyBinding, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, actions,
    base::actions::{SelectDown, SelectFirst, SelectLast, SelectUp},
    component::{
        Sizable as _, Size,
        table::{Column, ColumnSort, DataTable, TableDelegate, TableEvent, TableState},
        theme::Theme,
        tooltip::Tooltip,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use crate::{
    assets::MONO_FAMILY,
    data::Dataset,
    rows::{ROW_COUNT, Row, row},
    severity,
    theme::Palette,
};
use nenrin_core::filter::SortDir;

pub const ROW_HEIGHT: f32 = 24.0;
pub const HEADER_HEIGHT: f32 = 28.0;
const TEXT_SIZE: f32 = 13.0;
const HEADER_TEXT_SIZE: f32 = 12.0;
const LINE_HEIGHT: f32 = 18.0;
const SELECTION_BAR: f32 = 2.0;
const CELL_PADDING_X: f32 = 8.0;
/// Advance of one JetBrains Mono character at 13 px (600/1000 em).
const CHAR_ADVANCE: f32 = 7.8;
/// Colour of the selected-row bar: the palette's own token, since amber fails 3:1 on light.
fn selection_bar_hex(dark: bool) -> u32 {
    Palette::for_mode(dark).selection_bar
}

const TOOLTIP_DELAY: Duration = Duration::from_millis(500);
const TOOLTIP_MAX_CHARS: usize = 2000;
const LOG_ALWAYS_TIP: &str = "Information (EVTX level 0, LogAlways)";
/// Frames to keep re-rendering the table after a layout change so its header range settles.
const FRAMES_AFTER_LAYOUT_CHANGE: usize = 4;
const KEY_CONTEXT: &str = "DataTable";

actions!(nenrin, [CopyRow]);

/// Keys that only exist while the table has focus, so they never fire inside a text input.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("j", SelectDown, Some(KEY_CONTEXT)),
        KeyBinding::new("k", SelectUp, Some(KEY_CONTEXT)),
        KeyBinding::new("g g", SelectFirst, Some(KEY_CONTEXT)),
        KeyBinding::new("shift-g", SelectLast, Some(KEY_CONTEXT)),
        KeyBinding::new("ctrl-c", CopyRow, Some(KEY_CONTEXT)),
    ]);
}

/// Index into the data for the row shown at `display_ix`. Descending reverses the order.
pub fn source_index(display_ix: usize, total: usize, descending: bool) -> usize {
    if descending {
        total.saturating_sub(1).saturating_sub(display_ix)
    } else {
        display_ix
    }
}

/// Terminal cells one character takes: 0 for combining marks, 2 for East Asian wide, else 1.
// shortcut: range tables for the common blocks, not the full Unicode width data; swap for the
// `unicode-width` crate (needs approval) if mixed-script logs show wrong tooltip decisions.
fn char_cells(c: char) -> usize {
    match c as u32 {
        0x0300..=0x036F | 0x200B..=0x200F | 0x20D0..=0x20FF | 0xFE00..=0xFE0F => 0,
        0x1100..=0x115F
        | 0x2E80..=0xA4CF
        | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF
        | 0xFE30..=0xFE6F
        | 0xFF00..=0xFF60
        | 0xFFE0..=0xFFE6
        | 0x1F300..=0x1F64F
        | 0x1F900..=0x1F9FF
        | 0x20000..=0x3FFFD => 2,
        _ => 1,
    }
}

/// Terminal cells `text` occupies, using the common wide/combining ranges.
pub fn display_cells(text: &str) -> usize {
    text.chars().map(char_cells).sum()
}

/// True when `text` does not fit a column of `width` px: display cells times the monospace advance.
pub fn is_truncated(text: &str, width: f32) -> bool {
    display_cells(text) as f32 * CHAR_ADVANCE > width - 2.0 * CELL_PADDING_X
}

/// First line only; line breaks show as `⏎` (plan section 3.3).
pub fn single_line(text: &str) -> String {
    text.replace("\r\n", "\u{23ce}")
        .replace(['\n', '\r'], "\u{23ce}")
}

/// Tooltip body, capped with a pointer to the inspector.
fn tooltip_text(text: &str) -> String {
    let mut chars = text.chars();
    let head: String = chars.by_ref().take(TOOLTIP_MAX_CHARS).collect();
    if chars.next().is_some() {
        format!("{head}\n... open in the inspector for the rest")
    } else {
        head
    }
}

/// The visible columns of one row, tab separated, time in the cell's format.
pub fn row_tsv(row: &Row) -> String {
    (0..SPECS.len())
        .map(|col_ix| cell_text(row, col_ix))
        .collect::<Vec<_>>()
        .join("\t")
}

/// The text of one cell, before truncation and tooltips.
fn cell_text(row: &Row, col_ix: usize) -> String {
    match col_ix {
        COL_TIME => row.time.clone(),
        COL_LEVEL => severity::label(row.severity).to_string(),
        COL_EVENT_ID => row.event_id.map(|id| id.to_string()).unwrap_or_default(),
        3 => row.provider.clone(),
        4 => row.channel.clone(),
        5 => row.computer.clone(),
        6 => row.user.clone(),
        _ => single_line(&row.message),
    }
}

/// Static column definition used to build the toolkit columns.
struct Spec {
    key: &'static str,
    name: &'static str,
    width: f32,
}

/// Column order and default widths; the table shows all eight.
const SPECS: [Spec; 8] = [
    Spec {
        key: "time",
        name: "Time (UTC)",
        width: 228.0,
    },
    Spec {
        key: "level",
        name: "Level",
        width: 120.0,
    },
    Spec {
        key: "event_id",
        name: "Event ID",
        width: 72.0,
    },
    Spec {
        key: "provider",
        name: "Provider",
        width: 200.0,
    },
    Spec {
        key: "channel",
        name: "Channel",
        width: 140.0,
    },
    Spec {
        key: "computer",
        name: "Computer",
        width: 140.0,
    },
    Spec {
        key: "user",
        name: "User",
        width: 160.0,
    },
    Spec {
        key: "message",
        name: "Message",
        width: 560.0,
    },
];
const COL_TIME: usize = 0;
const COL_LEVEL: usize = 1;
const COL_EVENT_ID: usize = 2;

/// Builds the toolkit columns from [`SPECS`].
fn columns() -> Vec<Column> {
    let padding = Edges {
        top: px(0.),
        bottom: px(0.),
        left: px(CELL_PADDING_X),
        right: px(CELL_PADDING_X),
    };
    SPECS
        .iter()
        .enumerate()
        .map(|(ix, spec)| {
            let column = Column::new(spec.key, spec.name)
                .width(px(spec.width))
                .paddings(padding);
            match ix {
                COL_TIME => column.fixed_left().resizable(false).sortable(),
                COL_EVENT_ID => column.text_right(),
                _ => column,
            }
        })
        .collect()
}

/// Where the rows come from.
pub enum Source {
    Synthetic,
    Data(Arc<Dataset>),
}

impl Source {
    /// Number of rows in the source.
    fn len(&self) -> usize {
        match self {
            Source::Synthetic => ROW_COUNT,
            Source::Data(data) => data.shown(),
        }
    }

    /// Stable key of the row shown at `pos`: the synthetic index or the store row id.
    /// It does not change when the sort direction flips.
    fn key_at(&self, pos: usize, dir: SortDir) -> Option<usize> {
        match self {
            Source::Synthetic => Some(source_index(pos, ROW_COUNT, dir == SortDir::Desc)),
            Source::Data(data) => data.id_at(pos, dir).map(|id| id as usize),
        }
    }

    /// Display position of a stable key for `dir`.
    fn position_of(&self, key: usize, dir: SortDir) -> Option<usize> {
        match self {
            // Reversing is its own inverse.
            Source::Synthetic => Some(source_index(key, ROW_COUNT, dir == SortDir::Desc)),
            Source::Data(data) => data.position_of(u32::try_from(key).ok()?, dir),
        }
    }

    /// The row for a stable key.
    fn row(&self, key: usize) -> Option<Row> {
        match self {
            Source::Synthetic => Some(row(key)),
            Source::Data(data) => data.row(u32::try_from(key).ok()?),
        }
    }
}

/// Table delegate over either synthetic rows or a loaded dataset.
pub struct TimelineDelegate {
    columns: Vec<Column>,
    /// Logical column widths, kept in step with user resizes for the truncation test.
    widths: Vec<f32>,
    source: Source,
    dir: SortDir,
    /// Display position of the selected row, for the amber bar.
    selected: Option<usize>,
    /// The selected event, which survives a sort flip (the display position does not).
    selected_key: Option<usize>,
    /// Set by a sort flip; the view moves the table's own selection there.
    reselect: Option<usize>,
    /// The table asks for the cells of one row one after another; keep that row.
    cached: Option<(usize, Rc<Row>)>,
}

impl TimelineDelegate {
    /// Starts ascending with no selection and a fresh row cache.
    pub fn new(source: Source) -> Self {
        Self {
            columns: columns(),
            widths: SPECS.iter().map(|spec| spec.width).collect(),
            source,
            dir: SortDir::Asc,
            selected: None,
            selected_key: None,
            reselect: None,
            cached: None,
        }
    }

    /// Resolves and caches the row the table is currently asking cells for.
    fn row(&mut self, display_ix: usize) -> Option<Rc<Row>> {
        let key = self.source.key_at(display_ix, self.dir)?;
        if let Some((cached_key, cached)) = &self.cached
            && *cached_key == key
        {
            return Some(cached.clone());
        }
        let fresh = Rc::new(self.source.row(key)?);
        self.cached = Some((key, fresh.clone()));
        Some(fresh)
    }

    /// Store row id of the selected row; `None` for no selection or a synthetic row.
    fn selected_row_id(&self) -> Option<u32> {
        match self.source {
            Source::Data(_) => self.selected_key.and_then(|key| u32::try_from(key).ok()),
            Source::Synthetic => None,
        }
    }

    /// Swaps the rows under the table (a new filter result or zone). The selected event stays
    /// selected when the new result still holds it; otherwise the selection is dropped.
    fn replace_source(&mut self, source: Source) {
        self.source = source;
        self.cached = None;
        let moved = self
            .selected_key
            .and_then(|key| self.source.position_of(key, self.dir));
        self.selected = moved;
        if moved.is_none() {
            self.selected_key = None;
        }
        self.reselect = moved;
    }

    /// Records the display position and the stable key of the selected row.
    fn select(&mut self, display_ix: usize) {
        self.selected = Some(display_ix);
        self.selected_key = self.source.key_at(display_ix, self.dir);
    }

    /// Flips the display order and moves the selection to the same event.
    fn set_dir(&mut self, dir: SortDir) {
        if self.dir == dir {
            return;
        }
        self.dir = dir;
        if let Source::Data(data) = &self.source {
            data.set_sort(dir);
        }
        self.cached = None;
        // The same event keeps its highlight at its new position.
        let moved = self
            .selected_key
            .and_then(|key| self.source.position_of(key, dir));
        self.selected = moved;
        self.reselect = moved;
    }

    /// Column title; the Time column names the zone it shows.
    fn header_text(&self, col_ix: usize) -> String {
        if col_ix != COL_TIME {
            return SPECS[col_ix].name.to_string();
        }
        match &self.source {
            Source::Data(data) => format!("Time ({})", data.zone().label()),
            Source::Synthetic => SPECS[COL_TIME].name.to_string(),
        }
    }

    /// Cell text and its tooltip, if any.
    fn cell(&self, row: &Row, col_ix: usize) -> (SharedString, Option<String>) {
        let text = cell_text(row, col_ix);
        if col_ix == COL_LEVEL && row.log_always {
            return (text.into(), Some(LOG_ALWAYS_TIP.to_string()));
        }
        let width = self.widths.get(col_ix).copied().unwrap_or(0.0);
        // The time column never gets a tooltip (plan section 3.3).
        let tip = (col_ix != COL_TIME && is_truncated(&text, width)).then(|| tooltip_text(&text));
        (text.into(), tip)
    }
}

impl TableDelegate for TimelineDelegate {
    /// Number of visible columns.
    fn columns_count(&self, _: &App) -> usize {
        self.columns.len()
    }

    /// Number of rows in the current source.
    fn rows_count(&self, _: &App) -> usize {
        self.source.len()
    }

    /// Clone of the column at `col_ix`.
    fn column(&self, col_ix: usize, _: &App) -> Column {
        self.columns[col_ix].clone()
    }

    /// Only the Time column sorts; it flips the display direction.
    fn perform_sort(
        &mut self,
        col_ix: usize,
        sort: ColumnSort,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) {
        if col_ix != COL_TIME {
            return;
        }
        self.set_dir(if sort == ColumnSort::Descending {
            SortDir::Desc
        } else {
            SortDir::Asc
        });
        cx.notify();
    }

    /// Header text for one column.
    fn render_th(
        &mut self,
        col_ix: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        div()
            .w_full()
            .text_size(px(HEADER_TEXT_SIZE))
            .font_weight(FontWeight::MEDIUM)
            .child(self.header_text(col_ix))
    }

    /// Row container; the selected row gets the selection bar.
    fn render_tr(
        &mut self,
        row_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let row = div().id(("row", row_ix)).relative();
        if self.selected != Some(row_ix) {
            return row;
        }
        row.child(
            div()
                .absolute()
                .left_0()
                .top_0()
                .bottom_0()
                .w(px(SELECTION_BAR))
                .bg(crate::theme::color(selection_bar_hex(
                    Theme::global(cx).is_dark(),
                ))),
        )
    }

    /// One cell: severity marker for Level, text elsewhere, plus a tooltip when truncated or for level 0 (LogAlways).
    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let Some(row) = self.row(row_ix) else {
            return div().into_any_element();
        };
        let (text, tip) = self.cell(&row, col_ix);
        let content = if col_ix == COL_LEVEL {
            severity::marker(row.severity, cx).into_any_element()
        } else {
            text.clone().into_any_element()
        };
        let mut cell = div()
            .id(("cell", row_ix * SPECS.len() + col_ix))
            .size_full()
            .flex()
            .items_center()
            .font_family(MONO_FAMILY)
            .text_size(px(TEXT_SIZE))
            .line_height(px(LINE_HEIGHT))
            .child(
                div()
                    .min_w_0()
                    .when(col_ix == COL_EVENT_ID, |this| this.w_full().text_right())
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .child(content),
            );
        if let Some(tip) = tip {
            cell = cell
                .tooltip_show_delay(TOOLTIP_DELAY)
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx));
        }
        cell.into_any_element()
    }

    /// Text the toolkit uses for accessibility and copy operations.
    fn cell_label(&self, row_ix: usize, col_ix: usize, _: &App) -> Option<SharedString> {
        let key = self.source.key_at(row_ix, self.dir)?;
        let row = self.source.row(key)?;
        Some(self.cell(&row, col_ix).0)
    }
}

/// Re-renders for `frames` frames so the table's visible-column range settles.
fn refresh_header(
    table: &Entity<TableState<TimelineDelegate>>,
    frames: usize,
    window: &mut Window,
) {
    if frames == 0 {
        return;
    }
    let table = table.clone();
    window.on_next_frame(move |window, cx| {
        table.update(cx, |_, cx| cx.notify());
        refresh_header(&table, frames - 1, window);
    });
}

/// Told to the shell so the inspector follows the selection.
pub enum TimelineEvent {
    /// The selected store row id, or `None` when the selection was cleared.
    Selected(Option<u32>),
}

/// The table plus the actions that act on its selection.
pub struct Timeline {
    table: Entity<TableState<TimelineDelegate>>,
    _subscriptions: [Subscription; 3],
}

impl EventEmitter<TimelineEvent> for Timeline {}

impl Timeline {
    /// Creates the table, subscribes to selection/width events, and keeps the header range fresh.
    pub fn new(source: Source, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let table = cx.new(|cx| {
            TableState::new(TimelineDelegate::new(source), window, cx)
                .col_movable(false)
                .cell_selectable(false)
        });
        let subscription = cx.subscribe(&table, |this, _, event: &TableEvent, cx| {
            let selected = this.table.update(cx, |table, cx| {
                let delegate = table.delegate_mut();
                match event {
                    TableEvent::SelectRow(ix) => delegate.select(*ix),
                    TableEvent::ClearSelection => {
                        delegate.selected = None;
                        delegate.selected_key = None;
                    }
                    TableEvent::ColumnWidthsChanged(widths) => {
                        delegate.widths = widths.iter().map(|w| f32::from(*w)).collect();
                        cx.notify();
                        return None;
                    }
                    _ => return None,
                }
                cx.notify();
                Some(delegate.selected_row_id())
            });
            if let Some(id) = selected {
                cx.emit(TimelineEvent::Selected(id));
            }
        });
        // A sort flip happens inside the table's own update, which cannot move the table's
        // selection; this runs once that update has finished.
        let follow = cx.observe(&table, |this, table, cx| {
            let Some(ix) = table.update(cx, |table, _| table.delegate_mut().reselect.take()) else {
                return;
            };
            this.table.update(cx, |table, cx| {
                table.set_selected_row(ix, cx);
                table.scroll_to_row(ix, cx);
            });
        });
        // The header draws only the columns that fit the table bounds measured in an earlier
        // frame (gpui-component table/state.rs, `calculate_visible_leaf_col_range`). A table
        // created while the window still has its first size keeps a stale range, so the
        // right-hand headers (Message) vanish; re-render for a few frames at start and after
        // every window resize.
        refresh_header(&table, FRAMES_AFTER_LAYOUT_CHANGE, window);
        let resize = cx.observe_window_bounds(window, |this, window, _| {
            refresh_header(&this.table, FRAMES_AFTER_LAYOUT_CHANGE, window);
        });
        Self {
            table,
            _subscriptions: [subscription, follow, resize],
        }
    }

    /// The underlying table entity.
    pub fn table(&self) -> &Entity<TableState<TimelineDelegate>> {
        &self.table
    }

    /// Shows new rows; keeps the selection and scroll position where the event still exists.
    pub fn set_source(&mut self, source: Source, cx: &mut Context<Self>) {
        self.table.update(cx, |table, cx| {
            let delegate = table.delegate_mut();
            delegate.replace_source(source);
            // A kept selection is re-applied by the `follow` observer; otherwise start at the top.
            if delegate.reselect.is_none() {
                table.clear_selection(cx);
                table.scroll_to_row(0, cx);
            }
            table.refresh(cx);
            cx.notify();
        });
    }

    /// Copies the selected row as TSV.
    fn copy_row(&mut self, cx: &mut Context<Self>) {
        let delegate = self.table.read(cx).delegate();
        let Some(row) = delegate
            .selected_key
            .and_then(|key| delegate.source.row(key))
        else {
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(row_tsv(&row)));
    }
}

/// Draws the data table.
impl Render for Timeline {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .on_action(cx.listener(|this, _: &CopyRow, _, cx| this.copy_row(cx)))
            .child(
                DataTable::new(&self.table)
                    .with_size(Size::Size(px(ROW_HEIGHT)))
                    .header_row_height(px(HEADER_HEIGHT))
                    .stripe(true),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nenrin_core::time::TsStatus;

    #[test]
    fn the_selection_bar_uses_the_light_safe_colour_in_light_mode() {
        // docs/design/v0.1-ui.md 6.3: amber #e8b04b in dark, brown #7d4f12 in light (3:1 rule).
        assert_eq!(selection_bar_hex(true), 0xe8b04b);
        assert_eq!(selection_bar_hex(false), 0x7d4f12);
    }

    #[test]
    fn descending_reverses_and_ascending_keeps_the_order() {
        assert_eq!(source_index(0, 10, false), 0);
        assert_eq!(source_index(3, 10, false), 3);
        assert_eq!(source_index(0, 10, true), 9);
        assert_eq!(source_index(9, 10, true), 0);
    }

    #[test]
    fn descending_on_an_empty_table_does_not_underflow() {
        assert_eq!(source_index(0, 0, true), 0);
    }

    #[test]
    fn truncation_is_exact_arithmetic_on_the_monospace_advance() {
        // Time column: 27 chars * 7.8 = 210.6 px, plus 16 px padding fits 228 px.
        assert!(!is_truncated(&"x".repeat(27), 228.0));
        // 30 characters need 234 + 16 px.
        assert!(is_truncated(&"x".repeat(30), 228.0));
        // The boundary: width 100 holds (100 - 16) / 7.8 = 10.76, so 10 chars fit.
        assert!(!is_truncated(&"x".repeat(10), 100.0));
        assert!(is_truncated(&"x".repeat(11), 100.0));
        // Exact fit: 10 * 7.8 = 78 px of text in 94 - 16 = 78 px is not cut.
        assert!(!is_truncated(&"x".repeat(10), 94.0));
    }

    #[test]
    fn line_breaks_become_the_return_glyph() {
        assert_eq!(single_line("a\nb\r\nc\rd"), "a\u{23ce}b\u{23ce}c\u{23ce}d");
    }

    #[test]
    fn long_tooltips_are_cut_with_a_pointer_to_the_inspector() {
        assert_eq!(tooltip_text("short"), "short");
        let cut = tooltip_text(&"x".repeat(TOOLTIP_MAX_CHARS + 1));
        assert!(cut.starts_with(&"x".repeat(TOOLTIP_MAX_CHARS)));
        assert!(cut.ends_with("open in the inspector for the rest"));
        let exact = tooltip_text(&"x".repeat(TOOLTIP_MAX_CHARS));
        assert_eq!(exact.len(), TOOLTIP_MAX_CHARS);
    }

    #[test]
    fn copied_row_has_one_tab_separated_field_per_column() {
        let tsv = row_tsv(&row(42));
        assert_eq!(tsv.split('\t').count(), SPECS.len());
        assert!(tsv.starts_with(&row(42).time));
    }

    #[test]
    fn level_column_holds_the_widest_word_with_its_shape() {
        // Shape 10 px plus 6 px gap precede the word.
        let widest = severity::label(nenrin_core::model::Severity::Info);
        assert_eq!(widest, "Information");
        let needed = severity::MARKER_SHAPE_PX
            + severity::MARKER_GAP_PX
            + widest.chars().count() as f32 * CHAR_ADVANCE
            + 2.0 * CELL_PADDING_X;
        assert!(needed <= SPECS[COL_LEVEL].width, "{needed}");
    }

    #[test]
    fn wide_characters_count_two_cells_and_combining_marks_none() {
        // Plan 3.3: truncation is arithmetic on display width. Ten CJK characters are 20
        // cells, 156 px of mono text, which does not fit a 100 px column (84 px of text).
        assert_eq!(display_cells("\u{65e5}\u{672c}"), 4);
        assert_eq!(display_cells("e\u{301}"), 1);
        // Two-byte Greek letters are one cell each: 10 cells fit 100 px.
        assert!(!is_truncated(&"\u{3b1}".repeat(10), 100.0));
        assert!(is_truncated(&"\u{65e5}".repeat(10), 100.0));
        assert!(!is_truncated(&"x".repeat(10), 100.0));
    }

    fn data_source(rows: &[(i64, TsStatus)]) -> Source {
        Source::Data(Arc::new(crate::data::test_dataset(rows)))
    }

    #[test]
    fn unknown_times_stay_last_in_both_directions() {
        // Spec: plan 3.6 and the M2a brief, decision 1. Row ids are the push order 0..4.
        let mut delegate = TimelineDelegate::new(data_source(&[
            (300, TsStatus::Ok),
            (0, TsStatus::Unknown),
            (100, TsStatus::Ok),
            (200, TsStatus::Ok),
        ]));
        let ids = |d: &TimelineDelegate| -> Vec<Option<usize>> {
            (0..4).map(|pos| d.source.key_at(pos, d.dir)).collect()
        };
        assert_eq!(ids(&delegate), [Some(2), Some(3), Some(0), Some(1)]);
        delegate.set_dir(SortDir::Desc);
        assert_eq!(ids(&delegate), [Some(0), Some(3), Some(2), Some(1)]);
    }

    #[test]
    fn flipping_the_sort_is_recorded_on_the_dataset() {
        let data = Arc::new(crate::data::test_dataset(&[(100, TsStatus::Ok)]));
        let mut delegate = TimelineDelegate::new(Source::Data(data.clone()));
        delegate.set_dir(SortDir::Desc);
        assert_eq!(data.sort(), SortDir::Desc);
        delegate.set_dir(SortDir::Asc);
        assert_eq!(data.sort(), SortDir::Asc);
    }

    #[test]
    fn selection_follows_the_event_across_a_sort_flip() {
        // Audit 4 finding 9: the highlight must stay on the same event, not the same position.
        let mut delegate = TimelineDelegate::new(data_source(&[
            (100, TsStatus::Ok),
            (200, TsStatus::Ok),
            (300, TsStatus::Ok),
        ]));
        delegate.select(0); // the earliest event, row id 0
        delegate.set_dir(SortDir::Desc);
        assert_eq!(delegate.selected, Some(2));
        assert_eq!(delegate.reselect, Some(2));
        delegate.set_dir(SortDir::Asc);
        assert_eq!(delegate.selected, Some(0));
    }

    #[test]
    fn level_zero_reads_information_with_log_always_in_the_tooltip() {
        // Owner decision 2026-12-04: as Windows Event Viewer shows level 0.
        let source = Source::Data(Arc::new(crate::data::test_dataset_at_level(
            &[(100, TsStatus::Ok)],
            0,
        )));
        let delegate = TimelineDelegate::new(source);
        let row = delegate.source.row(0).expect("row 0");
        let (text, tip) = delegate.cell(&row, COL_LEVEL);
        assert_eq!(text.as_ref(), "Information");
        assert!(tip.expect("level 0 has a tooltip").contains("LogAlways"));
    }

    #[test]
    fn level_four_reads_information_without_a_tooltip() {
        // Owner decision 2026-12-04: only level 0 is LogAlways.
        let source = Source::Data(Arc::new(crate::data::test_dataset_at_level(
            &[(100, TsStatus::Ok)],
            4,
        )));
        let delegate = TimelineDelegate::new(source);
        let row = delegate.source.row(0).expect("row 0");
        let (text, tip) = delegate.cell(&row, COL_LEVEL);
        assert_eq!(text.as_ref(), "Information");
        assert_eq!(tip, None);
    }

    fn million_rows() -> Source {
        let rows: Vec<_> = (0..1_000_000).map(|i| (i * 100, TsStatus::Ok)).collect();
        data_source(&rows)
    }

    #[test]
    fn selection_follows_the_event_across_a_flip_at_one_million_rows() {
        // Audit 4 finding 9 at P1 scale: 1,000,000 rows in time order, so the event at
        // ascending position 123,456 sits at 999,999 - 123,456 = 876,543 descending.
        let mut delegate = TimelineDelegate::new(million_rows());
        delegate.select(123_456);
        delegate.set_dir(SortDir::Desc);
        assert_eq!(delegate.selected, Some(876_543));
        assert_eq!(delegate.reselect, Some(876_543));
        delegate.set_dir(SortDir::Asc);
        assert_eq!(delegate.selected, Some(123_456));
    }

    /// `cargo test -p nenrin-app --release perf_flip -- --ignored --nocapture`
    #[test]
    #[ignore = "measurement"]
    fn perf_flip_at_one_million_rows() {
        let mut delegate = TimelineDelegate::new(million_rows());
        delegate.select(123_456);
        for reading in 1..=3 {
            let start = std::time::Instant::now();
            delegate.set_dir(SortDir::Desc);
            delegate.set_dir(SortDir::Asc);
            println!(
                "flip #{reading}: {:.2} us per flip",
                start.elapsed().as_secs_f64() * 1e6 / 2.0
            );
        }
    }

    #[test]
    fn the_time_header_names_the_displayed_zone() {
        use crate::tz::ZoneMode;
        let data = Arc::new(crate::data::test_dataset(&[(100, TsStatus::Ok)]));
        let utc = TimelineDelegate::new(Source::Data(data.clone()));
        assert_eq!(utc.header_text(COL_TIME), "Time (UTC)");
        let local = TimelineDelegate::new(Source::Data(Arc::new(data.with_zone(ZoneMode::Local))));
        assert_eq!(local.header_text(COL_TIME), "Time (Local)");
        assert_eq!(local.header_text(COL_LEVEL), "Level");
    }

    #[test]
    fn a_new_result_keeps_the_selected_event_only_when_it_is_still_shown() {
        // Plan 4.2: the selection survives a filter that still holds the event; otherwise it goes.
        use nenrin_core::filter::Filter;
        let data = Arc::new(crate::data::test_dataset(&[
            (100, TsStatus::Ok),
            (200, TsStatus::Ok),
            (300, TsStatus::Ok),
        ]));
        let mut delegate = TimelineDelegate::new(Source::Data(data.clone()));
        delegate.select(1); // row id 1, time 200
        let keep = Filter {
            time_range: Some((200, 300)),
            ..Filter::default()
        };
        let kept = Arc::new(data.with_result(keep.clone(), data.loaded.store.filter(&keep)));
        delegate.replace_source(Source::Data(kept));
        assert_eq!(delegate.selected_row_id(), Some(1));
        assert_eq!(
            delegate.selected,
            Some(0),
            "row 1 is now the first shown row"
        );
        let drop = Filter {
            time_range: Some((300, 300)),
            ..Filter::default()
        };
        let dropped = Arc::new(data.with_result(drop.clone(), data.loaded.store.filter(&drop)));
        delegate.replace_source(Source::Data(dropped));
        assert_eq!(delegate.selected_row_id(), None);
        assert_eq!(delegate.selected, None);
    }

    #[test]
    fn synthetic_selection_follows_a_flip_too() {
        let mut delegate = TimelineDelegate::new(Source::Synthetic);
        delegate.select(5);
        delegate.set_dir(SortDir::Desc);
        assert_eq!(delegate.selected, Some(ROW_COUNT - 1 - 5));
    }
}
