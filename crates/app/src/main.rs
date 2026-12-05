//! Nenrin app. Window shell (U0) and table (U1) over synthetic rows.
//! `--bench` scrolls programmatically, prints frame-time percentiles and RSS, then exits.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod assets;
mod bench;
mod data;
mod exporter;
mod filterbar;
mod form;
mod groups;
mod inspector;
mod loader;
mod pane;
mod pivots;
mod rawxml;
mod rows;
mod severity;
mod shell;
mod strip;
mod stripview;
mod table;
mod theme;
mod tracker;
mod tz;

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    process::ExitCode,
    time::{Duration, Instant},
};

use gpui_kit::{
    AppContext as _, Bounds, KeyBinding, TitlebarOptions, WindowBounds, WindowOptions,
    component::TitleBar, px, size,
};

const APP_ID: &str = "nenrin";
const WINDOW_TITLE: &str = "Nenrin";

/// Parsed command line.
#[derive(Debug, Default, PartialEq)]
struct Cli {
    bench: bool,
    /// Show the synthetic table instead of the empty state (until files open, slice U2).
    synthetic: bool,
    /// Also write the bench report to this file; stdout is lost under `windows_subsystem`.
    out: Option<PathBuf>,
    /// `.evtx` files to open at start.
    files: Vec<PathBuf>,
}

/// Arguments stay `OsString`: a file name need not be UTF-8.
fn parse_args(args: impl IntoIterator<Item = OsString>) -> Result<Cli, String> {
    let mut cli = Cli::default();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--bench") => cli.bench = true,
            Some("--synthetic") => cli.synthetic = true,
            Some("--out") => cli.out = Some(args.next().ok_or("--out needs a path")?.into()),
            Some(flag) if flag.starts_with("--") => {
                return Err(format!("unknown argument: {flag}"));
            }
            _ => cli.files.push(arg.into()),
        }
    }
    Ok(cli)
}

/// Hard rule 1: `--out` is the only file the app writes, so it must never be evidence.
fn check_out_path(cli: &Cli) -> Result<(), String> {
    let Some(out) = &cli.out else {
        return Ok(());
    };
    let is_evtx = out
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("evtx"));
    if is_evtx && out.exists() {
        return Err(format!(
            "--out would overwrite an existing .evtx file: {}",
            out.display()
        ));
    }
    if cli.files.iter().any(|file| same_file(file, out)) {
        return Err(format!("--out names an input file: {}", out.display()));
    }
    Ok(())
}

/// True when both paths name the same file; canonicalisation is best-effort.
fn same_file(a: &Path, b: &Path) -> bool {
    // A hard link is a second name for the same inode, which canonicalisation cannot see.
    #[cfg(unix)]
    if let (Ok(a), Ok(b)) = (a.metadata(), b.metadata()) {
        use std::os::unix::fs::MetadataExt;
        return (a.dev(), a.ino()) == (b.dev(), b.ino());
    }
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// Parses the CLI, opens the window, and runs the optional benchmark.
fn main() -> ExitCode {
    let started = Instant::now();
    let cli = match parse_args(std::env::args_os().skip(1))
        .and_then(|cli| check_out_path(&cli).map(|()| cli))
    {
        Ok(cli) => cli,
        Err(message) => {
            eprintln!(
                "nenrin: {message}\nusage: nenrin [FILE.evtx...] [--synthetic] [--bench [--out FILE]]"
            );
            return ExitCode::from(2);
        }
    };
    // With files, `--bench` waits for the real table; a synthetic one would be measured instead.
    let show_table = cli.synthetic || (cli.bench && cli.files.is_empty());
    gpui_kit::application()
        .with_assets(assets::AppAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            if let Err(error) = cx.text_system().add_fonts(assets::fonts()) {
                eprintln!("nenrin: bundled fonts rejected, using system fonts: {error}");
            }
            theme::install(cx);
            table::bind_keys(cx);
            cx.bind_keys([
                KeyBinding::new("ctrl-o", shell::OpenFiles, None),
                KeyBinding::new("ctrl-e", shell::ExportRows, None),
                KeyBinding::new("ctrl-shift-t", shell::ToggleZone, None),
                KeyBinding::new("ctrl-shift-l", shell::ToggleTheme, None),
                KeyBinding::new("f10", shell::ToggleInspector, None),
            ]);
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
                            if view.read(cx).load_failed() {
                                eprintln!("nenrin: bench: the files did not load");
                                cx.quit();
                                return Some(());
                            }
                            let table = view.read(cx).table(cx)?;
                            let loaded_at = view.read(cx).finished_load_at();
                            bench::start(
                                window,
                                table,
                                started,
                                loaded_at,
                                backend,
                                out.clone(),
                                cx,
                            );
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
        parse_args(args.iter().map(OsString::from))
    }

    #[test]
    fn no_arguments_opens_the_empty_state() {
        let cli = parse(&[]).expect("valid");
        assert!(!cli.bench && !cli.synthetic);
        assert_eq!((cli.out, cli.files), (None, Vec::<PathBuf>::new()));
    }

    #[test]
    fn bench_and_out_are_parsed() {
        let cli = parse(&["--bench", "--out", "/tmp/x"]).expect("valid");
        assert!(cli.bench);
        assert_eq!(cli.out, Some(PathBuf::from("/tmp/x")));
    }

    #[test]
    fn unknown_and_incomplete_arguments_are_errors() {
        assert!(parse(&["--nope"]).is_err());
        assert!(parse(&["--out"]).is_err());
    }

    #[test]
    fn bare_arguments_are_files_to_open_in_order() {
        let cli = parse(&["a.evtx", "--synthetic", "b.evtx"]).expect("valid");
        assert_eq!(cli.files, [PathBuf::from("a.evtx"), "b.evtx".into()]);
    }

    #[cfg(unix)]
    #[test]
    fn a_non_utf8_file_name_is_kept_not_a_panic() {
        // Audit 5 finding 2: Linux file names are bytes; 0xFF is not valid UTF-8.
        use std::os::unix::ffi::OsStringExt;
        let name = OsString::from_vec(b"a\xFF.evtx".to_vec());
        let cli = parse_args([name.clone()]).expect("valid");
        assert_eq!(cli.files, [PathBuf::from(name)]);
    }

    fn cli(files: &[&Path], out: &Path) -> Cli {
        Cli {
            files: files.iter().map(|f| f.to_path_buf()).collect(),
            out: Some(out.to_path_buf()),
            ..Cli::default()
        }
    }

    #[test]
    fn out_may_not_overwrite_an_existing_evtx_file() {
        // Hard rule 1: the report file must never be evidence.
        let evtx = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/evtx/new-user-security.evtx");
        let error = check_out_path(&cli(&[], &evtx)).expect_err("refused");
        assert!(error.contains("existing .evtx"), "{error}");
    }

    #[test]
    fn out_may_not_name_an_input_even_without_the_evtx_extension() {
        let input =
            std::env::temp_dir().join(format!("nenrin-out-guard-{}.log", std::process::id()));
        std::fs::write(&input, b"x").expect("temp file");
        let refused = check_out_path(&cli(&[&input], &input));
        let _ = std::fs::remove_file(&input);
        assert!(refused.expect_err("refused").contains("input file"));
    }

    #[cfg(unix)]
    #[test]
    fn out_may_not_name_a_hard_link_to_an_input() {
        // Audit 6 T11: a hard link is a second name for the evidence file.
        let dir = std::env::temp_dir();
        let input = dir.join(format!("nenrin-hard-link-in-{}.log", std::process::id()));
        let link = dir.join(format!("nenrin-hard-link-out-{}.log", std::process::id()));
        let _ = std::fs::remove_file(&link);
        std::fs::write(&input, b"x").expect("temp file");
        std::fs::hard_link(&input, &link).expect("hard link");
        let refused = check_out_path(&cli(&[&input], &link));
        let _ = std::fs::remove_file(&link);
        let _ = std::fs::remove_file(&input);
        assert!(
            refused
                .expect_err("refused")
                .contains("--out names an input file")
        );
    }

    #[test]
    fn out_may_replace_an_earlier_report_that_is_not_evidence() {
        // The bench rewrites its own report on every run, so an existing `.txt` is fine.
        let report = std::env::temp_dir().join(format!("nenrin-report-{}.txt", std::process::id()));
        std::fs::write(&report, b"old").expect("temp file");
        let allowed = check_out_path(&cli(&[Path::new("a.evtx")], &report));
        let _ = std::fs::remove_file(&report);
        assert!(allowed.is_ok(), "{allowed:?}");
    }
}
