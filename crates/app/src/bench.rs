//! `--bench`: scroll the table frame by frame and report frame-interval percentiles.

use std::{cell::RefCell, rc::Rc, time::Instant};

use gpui_kit::{component::table::TableState, *};

use crate::{TimelineDelegate, rows::ROW_COUNT};

/// Rows scrolled per frame: fast enough to replace every visible row each frame.
const ROWS_PER_FRAME: usize = 1000;
const FRAMES: usize = 1200;
/// Frames dropped before measuring, so shader and glyph-cache warm-up is excluded.
const WARMUP_FRAMES: usize = 60;

struct State {
    started: Instant,
    backend: &'static str,
    first_paint: Option<f64>,
    last_frame: Option<Instant>,
    frame_ms: Vec<f64>,
    frames: usize,
}

pub fn start(
    window: AnyWindowHandle,
    table: Entity<TableState<TimelineDelegate>>,
    started: Instant,
    backend: &'static str,
    cx: &mut App,
) {
    let state = Rc::new(RefCell::new(State {
        started,
        backend,
        first_paint: None,
        last_frame: None,
        frame_ms: Vec::with_capacity(FRAMES),
        frames: 0,
    }));
    cx.update_window(window, |_, window, _| tick(window, table, state))
        .expect("bench window is open");
}

fn tick(
    window: &mut Window,
    table: Entity<TableState<TimelineDelegate>>,
    state: Rc<RefCell<State>>,
) {
    window.on_next_frame(move |window, cx| {
        let now = Instant::now();
        let done = record(&mut state.borrow_mut(), now);
        if done {
            report(&state.borrow());
            cx.quit();
            return;
        }
        let row = state.borrow().frames * ROWS_PER_FRAME % ROW_COUNT;
        table.update(cx, |table, cx| table.scroll_to_row(row, cx));
        tick(window, table, state);
    });
    window.refresh();
}

/// Records one frame; returns true once enough frames were measured.
fn record(s: &mut State, now: Instant) -> bool {
    if s.first_paint.is_none() {
        s.first_paint = Some((now - s.started).as_secs_f64());
    }
    if let Some(last) = s.last_frame {
        s.frames += 1;
        if s.frames > WARMUP_FRAMES {
            s.frame_ms.push((now - last).as_secs_f64() * 1000.0);
        }
    }
    s.last_frame = Some(now);
    s.frame_ms.len() >= FRAMES
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    let ix = ((sorted.len() as f64 * p).ceil() as usize).saturating_sub(1);
    sorted[ix.min(sorted.len() - 1)]
}

/// Reads a `kB` field such as `VmHWM` from `/proc/self/status`, in MiB.
fn proc_status_mib(field: &str) -> Option<f64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|l| l.starts_with(field))?;
    let kib: f64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kib / 1024.0)
}

fn report(s: &State) {
    let mut sorted = s.frame_ms.clone();
    sorted.sort_by(f64::total_cmp);
    println!("nenrin: {}", nenrin_core::VERSION);
    println!("backend: {}", s.backend);
    println!("first_paint_s: {:.3}", s.first_paint.unwrap_or(f64::NAN));
    println!("frames: {}", sorted.len());
    println!("frame_ms_p50: {:.2}", percentile(&sorted, 0.50));
    println!("frame_ms_p95: {:.2}", percentile(&sorted, 0.95));
    println!("frame_ms_p99: {:.2}", percentile(&sorted, 0.99));
    println!(
        "rss_mib: {:.0}",
        proc_status_mib("VmRSS:").unwrap_or(f64::NAN)
    );
    println!(
        "peak_rss_mib: {:.0}",
        proc_status_mib("VmHWM:").unwrap_or(f64::NAN)
    );
}
