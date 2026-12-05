//! `--bench`: scroll the table frame by frame and report frame-interval percentiles.
//! A watchdog ends the run when no frame arrives, as on a hidden Wayland workspace.

use std::{
    cell::RefCell,
    fmt::Write as _,
    path::PathBuf,
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use gpui_kit::component::table::{TableDelegate as _, TableState};
use gpui_kit::{AnyWindowHandle, App, AppContext as _, AsyncApp, Entity, Window};

use crate::table::TimelineDelegate;

/// Rows scrolled per frame: fast enough to replace every visible row each frame.
const ROWS_PER_FRAME: usize = 1000;
const FRAMES: usize = 1200;
/// Frames dropped before measuring, so shader and glyph-cache warm-up is excluded.
const WARMUP_FRAMES: usize = 60;
/// The run is abandoned when this long passes with no new frame.
const WATCHDOG: Duration = Duration::from_secs(60);

static WATCHDOG_FIRED: AtomicBool = AtomicBool::new(false);

/// True when the watchdog ended the run; `main` uses it for the exit code.
pub fn watchdog_fired() -> bool {
    WATCHDOG_FIRED.load(Ordering::Relaxed)
}

/// Mutable benchmark state, shared between the frame callback and the watchdog.
struct State {
    started: Instant,
    /// When the table entity existed: for a file load, the end of the load (P1-W1).
    table_ready: Instant,
    /// Frame callbacks seen from the first one, warm-up included.
    first_frame_at: Option<Instant>,
    backend: &'static str,
    out: Option<PathBuf>,
    first_paint: Option<f64>,
    last_frame: Option<Instant>,
    frame_ms: Vec<f64>,
    frames: usize,
}

/// Single-threaded shared state for the UI callbacks.
type Shared = Rc<RefCell<State>>;

/// Starts the benchmark on `window` and arms the watchdog.
pub fn start(
    window: AnyWindowHandle,
    table: Entity<TableState<TimelineDelegate>>,
    started: Instant,
    backend: &'static str,
    out: Option<PathBuf>,
    cx: &mut App,
) {
    let state: Shared = Rc::new(RefCell::new(State {
        started,
        table_ready: Instant::now(),
        first_frame_at: None,
        backend,
        out,
        first_paint: None,
        last_frame: None,
        frame_ms: Vec::with_capacity(FRAMES),
        frames: 0,
    }));
    spawn_watchdog(state.clone(), cx);
    if let Err(error) = cx.update_window(window, |_, window, _| tick(window, table, state)) {
        eprintln!("nenrin: bench window is gone: {error}");
        cx.quit();
    }
}

/// Quits with a message when no frame arrives for [`WATCHDOG`].
fn spawn_watchdog(state: Shared, cx: &mut App) {
    cx.spawn(async move |cx: &mut AsyncApp| {
        loop {
            let seen = state.borrow().frames;
            cx.background_executor().timer(WATCHDOG).await;
            if state.borrow().frames != seen {
                continue;
            }
            let message = format!(
                "watchdog: no frame for {} s; is the window on a visible workspace?",
                WATCHDOG.as_secs()
            );
            emit(&state.borrow(), &message);
            WATCHDOG_FIRED.store(true, Ordering::Relaxed);
            cx.update(|cx| cx.quit());
            return;
        }
    })
    .detach();
}

/// Advances one frame: record it, stop when done, otherwise scroll and refresh.
fn tick(window: &mut Window, table: Entity<TableState<TimelineDelegate>>, state: Shared) {
    window.on_next_frame(move |window, cx| {
        let done = record(&mut state.borrow_mut(), Instant::now());
        if done {
            emit(&state.borrow(), &report(&state.borrow()));
            cx.quit();
            return;
        }
        let rows = table.read(cx).delegate().rows_count(cx).max(1);
        let row = state.borrow().frames * ROWS_PER_FRAME % rows;
        table.update(cx, |table, cx| table.scroll_to_row(row, cx));
        tick(window, table, state);
    });
    window.refresh();
}

/// Records one frame; returns true once enough frames were measured.
fn record(s: &mut State, now: Instant) -> bool {
    if s.first_paint.is_none() {
        s.first_paint = Some((now - s.started).as_secs_f64());
        s.first_frame_at = Some(now);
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

/// Nearest-rank percentile of an ascending, non-empty slice.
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

/// Milliseconds from the table existing to the first frame that drew it; NaN before a frame.
fn first_frame_ms(s: &State) -> f64 {
    s.first_frame_at
        .map_or(f64::NAN, |at| (at - s.table_ready).as_secs_f64() * 1000.0)
}

/// Formats the benchmark result as `key: value` lines.
fn report(s: &State) -> String {
    let mut sorted = s.frame_ms.clone();
    sorted.sort_by(f64::total_cmp);
    let mut text = String::new();
    let mut line = |label: &str, value: String| {
        let _ = writeln!(text, "{label}: {value}");
    };
    line("nenrin", nenrin_core::VERSION.to_string());
    line("backend", s.backend.to_string());
    line(
        "load_to_table_s",
        format!("{:.3}", (s.table_ready - s.started).as_secs_f64()),
    );
    line(
        "table_to_first_frame_ms",
        format!("{:.1}", first_frame_ms(s)),
    );
    line(
        "first_paint_s",
        format!("{:.3}", s.first_paint.unwrap_or(f64::NAN)),
    );
    line("frames", sorted.len().to_string());
    for (label, p) in [("p50", 0.50), ("p95", 0.95), ("p99", 0.99)] {
        line(
            &format!("frame_ms_{label}"),
            format!("{:.2}", percentile(&sorted, p)),
        );
    }
    let mib = |field| proc_status_mib(field).unwrap_or(f64::NAN);
    line("rss_mib", format!("{:.0}", mib("VmRSS:")));
    line("peak_rss_mib", format!("{:.0}", mib("VmHWM:")));
    text
}

/// Stdout for a terminal, and the `--out` file for a build with no console.
fn emit(s: &State, text: &str) {
    println!("{text}");
    if let Some(path) = &s.out
        && let Err(error) = std::fs::write(path, text)
    {
        eprintln!("nenrin: cannot write {}: {error}", path.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentile_uses_nearest_rank() {
        let data: Vec<f64> = (1..=100).map(f64::from).collect();
        assert_eq!(percentile(&data, 0.50), 50.0);
        assert_eq!(percentile(&data, 0.95), 95.0);
        assert_eq!(percentile(&data, 0.99), 99.0);
        assert_eq!(percentile(&[7.0], 0.99), 7.0);
        // Nearest rank of p95 in 10 values is ceil(9.5) = 10.
        let ten: Vec<f64> = (1..=10).map(f64::from).collect();
        assert_eq!(percentile(&ten, 0.95), 10.0);
    }

    fn state() -> State {
        State {
            started: Instant::now(),
            table_ready: Instant::now(),
            first_frame_at: None,
            backend: "test",
            out: None,
            first_paint: None,
            last_frame: None,
            frame_ms: Vec::new(),
            frames: 0,
        }
    }

    #[test]
    fn warmup_frames_are_not_measured() {
        let mut s = state();
        let t0 = Instant::now();
        for i in 0..=(WARMUP_FRAMES + 3) {
            record(&mut s, t0 + Duration::from_millis(16 * i as u64));
        }
        assert_eq!(s.frame_ms.len(), 3);
    }

    #[test]
    fn the_run_ends_after_the_requested_frames() {
        let mut s = state();
        let t0 = Instant::now();
        let mut ended_at = None;
        for i in 0..(WARMUP_FRAMES + FRAMES + 5) {
            if record(&mut s, t0 + Duration::from_millis(16 * i as u64)) {
                ended_at = Some(i);
                break;
            }
        }
        assert_eq!(ended_at, Some(WARMUP_FRAMES + FRAMES));
    }

    #[test]
    fn the_first_frame_is_timed_from_the_moment_the_table_existed() {
        // P1-W1: load-to-table and table-to-first-frame are separate numbers.
        let mut s = state();
        let t0 = Instant::now();
        s.started = t0;
        s.table_ready = t0 + Duration::from_millis(2500);
        record(&mut s, t0 + Duration::from_millis(2530));
        assert_eq!(s.first_paint.map(|p| (p * 1000.0).round()), Some(2530.0));
        assert_eq!(first_frame_ms(&s).round(), 30.0);
        s.frame_ms = vec![16.0];
        let text = report(&s);
        assert!(text.contains("load_to_table_s: 2.500"), "{text}");
        assert!(text.contains("table_to_first_frame_ms: 30.0"), "{text}");
    }

    #[test]
    fn report_has_every_key() {
        let mut s = state();
        s.frame_ms = vec![16.6, 16.7];
        let text = report(&s);
        for key in [
            "backend",
            "load_to_table_s",
            "table_to_first_frame_ms",
            "first_paint_s",
            "frame_ms_p95",
            "peak_rss_mib",
        ] {
            assert!(text.contains(key), "{key}");
        }
    }
}
