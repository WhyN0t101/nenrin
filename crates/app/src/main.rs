//! Nenrin app. M0 spike: a `DataTable` over 5,000,000 synthetic rows.
//! `--bench` scrolls programmatically, prints frame-time percentiles and RSS, then exits.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bench;
mod rows;

use std::time::Instant;

use gpui_kit::{
    component::{
        Sizable as _, Size,
        table::{Column, DataTable, TableDelegate, TableState},
    },
    *,
};

const ROW_HEIGHT: f32 = 24.0;

struct TimelineDelegate {
    columns: Vec<Column>,
}

impl TimelineDelegate {
    fn new() -> Self {
        let col = |key: &'static str, name: &'static str, width: f32| {
            Column::new(key, name).width(px(width))
        };
        Self {
            columns: vec![
                col("time", "Time", 170.0).fixed_left(),
                col("host", "Host", 110.0),
                col("user", "User", 140.0),
                col("event_id", "Event ID", 80.0),
                col("level", "Level", 100.0),
                col("message", "Message", 520.0),
            ],
        }
    }
}

impl TableDelegate for TimelineDelegate {
    fn columns_count(&self, _: &App) -> usize {
        self.columns.len()
    }

    fn rows_count(&self, _: &App) -> usize {
        rows::ROW_COUNT
    }

    fn column(&self, col_ix: usize, _: &App) -> Column {
        self.columns[col_ix].clone()
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let row = rows::row(row_ix);
        match col_ix {
            0 => SharedString::from(row.time),
            1 => row.host.into(),
            2 => row.user.into(),
            3 => row.event_id.to_string().into(),
            4 => row.level.into(),
            _ => row.message.into(),
        }
    }
}

struct Timeline {
    table: Entity<TableState<TimelineDelegate>>,
}

impl Render for Timeline {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(
            DataTable::new(&self.table)
                .with_size(Size::Size(px(ROW_HEIGHT)))
                .stripe(true),
        )
    }
}

fn main() {
    let started = Instant::now();
    let bench_mode = std::env::args().any(|arg| arg == "--bench");
    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        let backend = cx.compositor_name();
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some("Nenrin".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let (window, view) = gpui_kit::open_window(options, cx, |window, cx| {
            let table = cx.new(|cx| TableState::new(TimelineDelegate::new(), window, cx));
            cx.new(|_| Timeline { table })
        })
        .expect("failed to open window");
        if bench_mode {
            let table = view.read(cx).table.clone();
            bench::start(window, table, started, backend, cx);
        }
    });
}
