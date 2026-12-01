//! Nenrin app. Window shell (U0) and table (U1) over synthetic rows.
//! `--bench` scrolls programmatically, prints frame-time percentiles and RSS, then exits.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod assets;
mod bench;
mod data;
mod loader;
mod rows;
mod severity;
mod shell;
mod table;
mod theme;

use std::{
    process::ExitCode,
    time::{Duration, Instant},
};

use gpui_kit::{
    AppContext as _, Bounds, KeyBinding, TitlebarOptions, WindowBounds, WindowOptions,
    component::TitleBar, px, size,
};

const APP_ID: &str = "nenrin";
const WINDOW_TITLE: &str = "Nenrin";

#[derive(Debug, Default, PartialEq)]
struct Cli {
    bench: bool,
    /// Show the synthetic table instead of the empty state (until files open, slice U2).
    synthetic: bool,
    /// Also write the bench report to this file; stdout is lost under `windows_subsystem`.
    out: Option<String>,
    /// `.evtx` files to open at start.
    files: Vec<std::path::PathBuf>,
}

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Cli, String> {
    let mut cli = Cli::default();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--bench" => cli.bench = true,
            "--synthetic" => cli.synthetic = true,
            "--out" => cli.out = Some(args.next().ok_or("--out needs a path")?),
            flag if flag.starts_with("--") => return Err(format!("unknown argument: {flag}")),
            file => cli.files.push(file.into()),
        }
    }
    Ok(cli)
}

fn main() -> ExitCode {
    let started = Instant::now();
    let cli = match parse_args(std::env::args().skip(1)) {
        Ok(cli) => cli,
        Err(message) => {
            eprintln!(
                "nenrin: {message}\nusage: nenrin [FILE.evtx...] [--synthetic] [--bench [--out FILE]]"
            );
            return ExitCode::from(2);
        }
    };
    let show_table = cli.synthetic || cli.bench;
    gpui_kit::application()
        .with_assets(assets::AppAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            if let Err(error) = cx.text_system().add_fonts(assets::fonts()) {
                eprintln!("nenrin: bundled fonts rejected, using system fonts: {error}");
            }
            theme::install(cx);
            table::bind_keys(cx);
            cx.bind_keys([KeyBinding::new("ctrl-o", shell::OpenFiles, None)]);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            let backend = cx.compositor_name();
            let options = WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some(WINDOW_TITLE.into()),
                    ..TitleBar::title_bar_options()
                }),
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1280.), px(800.)),
                    cx,
                ))),
                window_min_size: Some(size(px(1000.), px(640.))),
                app_id: Some(APP_ID.into()),
                ..TitleBar::window_options()
            };
            let (window, view) = gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| {
                    if show_table {
                        shell::Shell::with_synthetic(window, cx)
                    } else {
                        shell::Shell::new(window, cx)
                    }
                })
            })
            .expect("failed to open window");
            if !cli.files.is_empty() {
                let files = cli.files.clone();
                let _ = window.update(cx, |_, window, cx| {
                    view.update(cx, |shell, cx| shell.open_paths(files, window, cx));
                });
            }
            if cli.bench {
                // With files, the table appears once the load ends; the bench starts then, so its
                // first-paint figure covers load plus the first frame.
                let out = cli.out.clone();
                cx.spawn(async move |cx: &mut gpui_kit::AsyncApp| {
                    loop {
                        cx.background_executor()
                            .timer(Duration::from_millis(50))
                            .await;
                        let started_bench = cx.update(|cx| {
                            let table = view.read(cx).table(cx)?;
                            bench::start(window, table, started, backend, out.clone(), cx);
                            Some(())
                        });
                        if started_bench.is_some() {
                            return;
                        }
                    }
                })
                .detach();
            }
        });
    if bench::watchdog_fired() {
        return ExitCode::from(3);
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Cli, String> {
        parse_args(args.iter().map(|a| a.to_string()))
    }

    #[test]
    fn no_arguments_opens_the_empty_state() {
        assert_eq!(parse(&[]), Ok(Cli::default()));
    }

    #[test]
    fn bench_and_out_are_parsed() {
        let cli = parse(&["--bench", "--out", "/tmp/x"]).expect("valid");
        assert!(cli.bench);
        assert_eq!(cli.out.as_deref(), Some("/tmp/x"));
    }

    #[test]
    fn unknown_and_incomplete_arguments_are_errors() {
        assert!(parse(&["--nope"]).is_err());
        assert!(parse(&["--out"]).is_err());
    }

    #[test]
    fn bare_arguments_are_files_to_open_in_order() {
        let cli = parse(&["a.evtx", "--synthetic", "b.evtx"]).expect("valid");
        assert_eq!(
            cli.files,
            [std::path::PathBuf::from("a.evtx"), "b.evtx".into()]
        );
    }
}
