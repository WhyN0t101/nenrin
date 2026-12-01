//! The timeline table (UI plan section 3): 24 px rows, 13 px text, explicit line height,
//! zero vertical padding, single-row selection with an amber bar, Time sort, tooltips.
//! Still fed by the synthetic rows until the store is wired in (slice U2).

use std::{rc::Rc, time::Duration};

use gpui_kit::{
    App, AppContext as _, ClipboardItem, Context, Edges, Entity, FontWeight,
    InteractiveElement as _, IntoElement, KeyBinding, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, actions,
    base::actions::{SelectDown, SelectFirst, SelectLast, SelectUp},
    component::{
        Sizable as _, Size,
        table::{Column, ColumnSort, DataTable, TableDelegate, TableEvent, TableState},
        tooltip::Tooltip,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use crate::{
    assets::MONO_FAMILY,
    rows::{ROW_COUNT, Row, row},
    severity,
    theme::AMBER,
};

pub const ROW_HEIGHT: f32 = 24.0;
pub const HEADER_HEIGHT: f32 = 28.0;
const TEXT_SIZE: f32 = 13.0;
const HEADER_TEXT_SIZE: f32 = 12.0;
const LINE_HEIGHT: f32 = 18.0;
const SELECTION_BAR: f32 = 2.0;
const CELL_PADDING_X: f32 = 8.0;
/// Advance of one JetBrains Mono character at 13 px (600/1000 em).
const CHAR_ADVANCE: f32 = 7.8;
const TOOLTIP_DELAY: Duration = Duration::from_millis(500);
const TOOLTIP_MAX_CHARS: usize = 2000;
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

/// True when `text` does not fit a column of `width` px. Exact for a monospace font.
pub fn is_truncated(text: &str, width: f32) -> bool {
    text.chars().count() as f32 * CHAR_ADVANCE > width - 2.0 * CELL_PADDING_X
}

/// First line only; line breaks show as `⏎` (plan section 3.3).
pub fn single_line(text: &str) -> String {
    text.replace("\r\n", "\u{23ce}")
        .replace(['\n', '\r'], "\u{23ce}")
}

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
    [
        row.time.as_str(),
        severity::label(row.severity),
        &row.event_id.to_string(),
        row.provider,
        row.channel,
        row.computer,
        row.user,
        &single_line(&row.message),
    ]
    .join("\t")
}

struct Spec {
    key: &'static str,
    name: &'static str,
    width: f32,
}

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

pub struct TimelineDelegate {
    columns: Vec<Column>,
    /// Logical column widths, kept in step with user resizes for the truncation test.
    widths: Vec<f32>,
    total: usize,
    descending: bool,
    selected: Option<usize>,
    /// The table asks for the cells of one row one after another; keep that row.
    cached: Option<(usize, Rc<Row>)>,
}

impl TimelineDelegate {
    pub fn new(total: usize) -> Self {
        Self {
            columns: columns(),
            widths: SPECS.iter().map(|spec| spec.width).collect(),
            total,
            descending: false,
            selected: None,
            cached: None,
        }
    }

    fn row(&mut self, display_ix: usize) -> Rc<Row> {
        let ix = source_index(display_ix, self.total, self.descending);
        if let Some((cached_ix, cached)) = &self.cached
            && *cached_ix == ix
        {
            return cached.clone();
        }
        let fresh = Rc::new(row(ix));
        self.cached = Some((ix, fresh.clone()));
        fresh
    }

    fn cell(&self, row: &Row, col_ix: usize) -> (SharedString, bool) {
        let text = match col_ix {
            COL_TIME => row.time.clone(),
            COL_LEVEL => severity::label(row.severity).to_string(),
            COL_EVENT_ID => row.event_id.to_string(),
            3 => row.provider.to_string(),
            4 => row.channel.to_string(),
            5 => row.computer.to_string(),
            6 => row.user.to_string(),
            _ => single_line(&row.message),
        };
        let width = self.widths.get(col_ix).copied().unwrap_or(0.0);
        // The time column never gets a tooltip (plan section 3.3).
        let truncated = col_ix != COL_TIME && is_truncated(&text, width);
        (text.into(), truncated)
    }
}

impl TableDelegate for TimelineDelegate {
    fn columns_count(&self, _: &App) -> usize {
        self.columns.len()
    }

    fn rows_count(&self, _: &App) -> usize {
        self.total
    }

    fn column(&self, col_ix: usize, _: &App) -> Column {
        self.columns[col_ix].clone()
    }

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
        self.descending = sort == ColumnSort::Descending;
        self.cached = None;
        cx.notify();
    }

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
            .child(SPECS[col_ix].name)
    }

    fn render_tr(
        &mut self,
        row_ix: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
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
                .bg(crate::theme::color(AMBER)),
        )
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let row = self.row(row_ix);
        let (text, truncated) = self.cell(&row, col_ix);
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
        if truncated {
            let tip = tooltip_text(&text);
            cell = cell
                .tooltip_show_delay(TOOLTIP_DELAY)
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx));
        }
        cell
    }

    fn cell_label(&self, row_ix: usize, col_ix: usize, _: &App) -> Option<SharedString> {
        let row = crate::rows::row(source_index(row_ix, self.total, self.descending));
        Some(self.cell(&row, col_ix).0)
    }
}

/// The table plus the actions that act on its selection.
pub struct Timeline {
    table: Entity<TableState<TimelineDelegate>>,
    _subscription: Subscription,
}

impl Timeline {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let table = cx.new(|cx| {
            TableState::new(TimelineDelegate::new(ROW_COUNT), window, cx)
                .col_movable(false)
                .cell_selectable(false)
        });
        let subscription = cx.subscribe(&table, |this, _, event: &TableEvent, cx| {
            this.table.update(cx, |table, cx| {
                let delegate = table.delegate_mut();
                match event {
                    TableEvent::SelectRow(ix) => delegate.selected = Some(*ix),
                    TableEvent::ClearSelection => delegate.selected = None,
                    TableEvent::ColumnWidthsChanged(widths) => {
                        delegate.widths = widths.iter().map(|w| f32::from(*w)).collect();
                    }
                    _ => return,
                }
                cx.notify();
            });
        });
        Self {
            table,
            _subscription: subscription,
        }
    }

    pub fn table(&self) -> &Entity<TableState<TimelineDelegate>> {
        &self.table
    }

    fn copy_row(&mut self, cx: &mut Context<Self>) {
        let delegate = self.table.read(cx).delegate();
        let Some(selected) = delegate.selected else {
            return;
        };
        let ix = source_index(selected, delegate.total, delegate.descending);
        cx.write_to_clipboard(ClipboardItem::new_string(row_tsv(&row(ix))));
    }
}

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
    }

    #[test]
    fn truncation_counts_characters_not_bytes() {
        assert!(!is_truncated(&"\u{3b1}".repeat(10), 100.0));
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
        let needed = 16.0 + widest.chars().count() as f32 * CHAR_ADVANCE + 2.0 * CELL_PADDING_X;
        assert!(needed <= SPECS[COL_LEVEL].width, "{needed}");
    }

    #[test]
    fn the_first_column_is_time_and_the_widths_follow_the_plan() {
        assert_eq!(SPECS[COL_TIME].width, 228.0);
        assert_eq!(SPECS.iter().map(|s| s.width).sum::<f32>(), 1620.0);
    }

    #[test]
    fn delegate_reverses_rows_when_sorted_descending() {
        let mut delegate = TimelineDelegate::new(100);
        let first = delegate.row(0).time.clone();
        delegate.descending = true;
        delegate.cached = None;
        assert_ne!(delegate.row(0).time, first);
        assert_eq!(delegate.row(99).time, first);
    }
}
