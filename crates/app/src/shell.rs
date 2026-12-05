//! The window shell (UI plan sections 2 and 7): title bar, body, status bar.
//! The body is the empty state until a file is open, then the table; the issues panel can
//! replace it. Loading runs in the background and shows in the status bar.

use std::{path::PathBuf, sync::Arc, time::Duration};

use gpui_kit::{
    AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, PathPromptOptions, Render, StatefulInteractiveElement as _, Styled as _,
    Window, actions,
    component::{
        ActiveTheme as _, Sizable as _, StyledExt as _, TitleBar,
        button::{Button, ButtonVariants as _},
        h_flex,
        status_bar::StatusBar,
        table::TableState,
        theme::Theme,
        v_flex,
    },
    div, img, px,
};
use nenrin_core::load::{LoadError, Progress};

use crate::{
    data::Dataset,
    loader::{self, Finished, LoadHandle},
    table::{ROW_HEIGHT, Source, Timeline, TimelineDelegate},
};

actions!(nenrin, [OpenFiles]);

/// Shown when the loader thread panicked.
pub const LOADER_DIED: &str = "the loader stopped unexpectedly";
const STATUS_BAR_HEIGHT: f32 = 26.0;
const LOAD_POLL: Duration = Duration::from_millis(100);
/// Issues drawn in the panel; the status bar button shows the exact count.
const ISSUES_SHOWN: usize = 1000;

/// What occupies the window body.
enum Body {
    Empty,
    Table(Entity<Timeline>),
}

/// Root view: title bar, body, status bar, and the background load state.
pub struct Shell {
    body: Body,
    dataset: Option<Arc<Dataset>>,
    loading: Option<LoadHandle>,
    /// The last failed open; the previous state stays on screen.
    error: Option<String>,
    issues_open: bool,
    focus: FocusHandle,
}

impl Shell {
    /// Starts on the empty state with keyboard focus.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self {
            body: Body::Empty,
            dataset: None,
            loading: None,
            error: None,
            issues_open: false,
            focus,
        }
    }

    /// The synthetic table of the spike, for `--synthetic` and `--bench`.
    pub fn with_synthetic(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut shell = Self::new(window, cx);
        shell.body = Body::Table(cx.new(|cx| Timeline::new(Source::Synthetic, window, cx)));
        shell
    }

    /// The table entity, when the body is a table.
    pub fn table(&self, cx: &gpui_kit::App) -> Option<Entity<TableState<TimelineDelegate>>> {
        match &self.body {
            Body::Table(timeline) => Some(timeline.read(cx).table().clone()),
            Body::Empty => None,
        }
    }

    /// Starts loading `paths` in the background; a load already running is cancelled first.
    pub fn open_paths(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        if paths.is_empty() {
            return;
        }
        if let Some(running) = self.loading.take() {
            running.cancel();
        }
        self.error = None;
        self.loading = Some(loader::spawn(paths));
        cx.notify();
        // TWEAK: a generation token would retire the previous poll loop immediately instead of
        // letting it observe the new handle.
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(LOAD_POLL).await;
                let Ok(finished) =
                    this.update_in(cx, |shell, window, cx| shell.poll_load(window, cx))
                else {
                    return;
                };
                if finished {
                    return;
                }
            }
        })
        .detach();
    }

    /// True once the current load ended (or was replaced), so the poll loop can stop.
    fn poll_load(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(handle) = &self.loading else {
            return true;
        };
        let Some(outcome) = handle.try_finish() else {
            cx.notify();
            return false;
        };
        self.loading = None;
        match outcome {
            Finished::Loaded(data) => {
                self.body =
                    Body::Table(cx.new(|cx| Timeline::new(Source::Data(data.clone()), window, cx)));
                self.dataset = Some(data);
                self.issues_open = false;
            }
            // A cancel is the user's own choice; no message.
            Finished::Failed(LoadError::Cancelled) => {}
            Finished::Failed(error) => self.error = Some(error.to_string()),
            Finished::Died => self.error = Some(LOADER_DIED.to_string()),
        }
        cx.notify();
        true
    }

    /// Opens the file dialog and starts a load for the chosen paths.
    fn prompt_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Open EVTX files".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let outcome = picked.await;
            let _ = this.update_in(cx, |shell, window, cx| match outcome {
                Ok(Ok(Some(paths))) => shell.open_paths(paths, window, cx),
                Ok(Ok(None)) => {}
                Ok(Err(error)) => {
                    shell.error = Some(format!("cannot open the file dialog: {error}"));
                    cx.notify();
                }
                Err(_) => {
                    shell.error = Some("the file dialog closed without an answer".into());
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// `· name +N · N events` for the title bar.
    fn title_summary(&self) -> String {
        let Some(data) = &self.dataset else {
            return String::new();
        };
        let name = data
            .paths
            .first()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let more = match data.paths.len() {
            0 | 1 => String::new(),
            n => format!(" +{}", n - 1),
        };
        format!(
            "\u{b7} {name}{more} \u{b7} {} events",
            group_thousands(data.total())
        )
    }

    /// Title bar with the app name, file summary, version, and theme toggle.
    fn title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let next_mode = if Theme::global(cx).is_dark() {
            "Light"
        } else {
            "Dark"
        };
        TitleBar::new().child(
            h_flex()
                .size_full()
                .items_center()
                .justify_between()
                .child(
                    h_flex()
                        .items_center()
                        .gap(px(8.))
                        .child(img("logo-small.svg").size(px(18.)))
                        .child(div().font_semibold().child("Nenrin"))
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(cx.theme().muted_foreground)
                                .child(self.title_summary()),
                        ),
                )
                .child(
                    h_flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(cx.theme().muted_foreground)
                                .child("v0.1 dev"),
                        )
                        .child(
                            Button::new("theme-switch")
                                .ghost()
                                .small()
                                .label(format!("{next_mode} theme"))
                                .on_click(cx.listener(|_, _, _, cx| crate::theme::toggle(cx))),
                        ),
                ),
        )
    }

    /// Centred prompt shown before any file is open.
    fn empty_state(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap(px(12.))
            .child(img("logo.svg").size(px(112.)))
            .child(
                div()
                    .text_size(px(20.))
                    .font_semibold()
                    .child("Open an EVTX file to begin"),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(muted)
                    .child("Ctrl+O, or the button below. Several files can be merged."),
            )
            .child(
                Button::new("open-file")
                    .label("Open file\u{2026}")
                    .on_click(cx.listener(|this, _, window, cx| this.prompt_open(window, cx))),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(muted)
                    .child("v0.1 development build, not for casework"),
            )
    }

    /// Scrollable list of stored parser issues.
    fn issues_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let Some(data) = &self.dataset else {
            return div().into_any_element();
        };
        let stored = &data.loaded.issues;
        // TWEAK: this rebuilds every issue row each frame; a virtualized list would keep large
        // issue sets cheap.
        let rows = stored.iter().take(ISSUES_SHOWN).map(|entry| {
            let issue = &entry.issue;
            let place = match (issue.chunk_index, issue.event_record_id) {
                (Some(chunk), Some(record)) => format!("chunk {chunk}, record {record}"),
                (Some(chunk), None) => format!("chunk {chunk}"),
                (None, Some(record)) => format!("record {record}"),
                (None, None) => "file".to_string(),
            };
            h_flex()
                .gap(px(12.))
                .child(div().w(px(150.)).child(format!("{:?}", issue.code)))
                .child(
                    div()
                        .w(px(80.))
                        .text_color(muted)
                        .child(format!("source {}", entry.source_ix)),
                )
                .child(div().w(px(220.)).child(place))
                .child(div().text_color(muted).child(issue.message.clone()))
        });
        v_flex()
            .size_full()
            .p(px(16.))
            .gap(px(8.))
            .child(
                h_flex()
                    .justify_between()
                    .child(div().font_semibold().child(format!(
                        "Issues: {} counted, {} listed",
                        group_thousands(data.issue_total() as usize),
                        group_thousands(stored.len().min(ISSUES_SHOWN)),
                    )))
                    .child(Button::new("issues-close").small().label("Close").on_click(
                        cx.listener(|this, _, _, cx| {
                            this.issues_open = false;
                            cx.notify();
                        }),
                    )),
            )
            .child(
                v_flex()
                    .id("issues-list")
                    .flex_1()
                    .overflow_y_scroll()
                    .font_family(crate::assets::MONO_FAMILY)
                    .text_size(px(12.))
                    .gap(px(2.))
                    .children(rows),
            )
            .into_any_element()
    }

    /// Loading progress, the last error, or the loaded-row summary.
    fn status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let bar = StatusBar::new()
            .h(px(STATUS_BAR_HEIGHT))
            .text_size(px(12.))
            .text_color(cx.theme().muted_foreground);
        if let Some(handle) = &self.loading {
            let Progress {
                bytes_read,
                bytes_total,
                events,
                issues,
            } = handle.progress();
            let text = format!(
                "Loading {} MB of {} MB \u{b7} {} events \u{b7} {} issues",
                bytes_read / 1_000_000,
                bytes_total / 1_000_000,
                group_thousands(events as usize),
                group_thousands(issues as usize),
            );
            return bar.left(text).right(
                Button::new("load-cancel")
                    .ghost()
                    .small()
                    .label("Cancel")
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(handle) = &this.loading {
                            handle.cancel();
                        }
                        cx.notify();
                    })),
            );
        }
        if let Some(message) = &self.error {
            return bar
                .left(
                    div()
                        .text_color(cx.theme().danger)
                        .child(format!("Could not open: {message}")),
                )
                .right(
                    Button::new("error-dismiss")
                        .ghost()
                        .small()
                        .label("Dismiss")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.error = None;
                            cx.notify();
                        })),
                );
        }
        let (shown, total, issues) = match (&self.dataset, &self.body) {
            (Some(data), _) => (data.shown(), data.total(), data.issue_total()),
            (None, Body::Table(_)) => (crate::rows::ROW_COUNT, crate::rows::ROW_COUNT, 0),
            (None, Body::Empty) => {
                return bar.left(format!(
                    "No file open \u{b7} memory {} \u{b7} UTC",
                    memory_text()
                ));
            }
        };
        let bar = bar.left(format!(
            "{} of {} \u{b7} memory {} \u{b7} UTC",
            group_thousands(shown),
            group_thousands(total),
            memory_text(),
        ));
        if issues == 0 {
            return bar;
        }
        bar.right(
            Button::new("issues-open")
                .ghost()
                .small()
                .label(issue_label(issues))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.issues_open = !this.issues_open;
                    cx.notify();
                })),
        )
    }
}

/// `1234567` as `1,234,567`.
pub fn group_thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// `1 issue`, `17 issues`.
fn issue_label(count: u64) -> String {
    let noun = if count == 1 { "issue" } else { "issues" };
    format!("{} {noun}", group_thousands(count as usize))
}

/// Bytes as `812 MB` or `1.4 GB` (decimal units, as the plan's status bar example).
pub fn format_bytes(bytes: u64) -> String {
    const MB: u64 = 1_000_000;
    const GB: u64 = 1_000_000_000;
    if bytes >= GB {
        format!("{:.1} GB", bytes as f64 / GB as f64)
    } else {
        format!("{} MB", bytes / MB)
    }
}

/// Resident set size of this process, or a dash where it cannot be read.
fn memory_text() -> String {
    resident_bytes().map_or_else(|| "\u{2013}".to_string(), format_bytes)
}

#[cfg(target_os = "linux")]
/// Resident set size from `/proc/self/status` on Linux.
fn resident_bytes() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|l| l.starts_with("VmRSS:"))?;
    let kib: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kib * 1024)
}

// shortcut: no resident-size reader off Linux yet; the status bar shows a dash. Add a
// Windows implementation when the Windows run happens (needs an API call, so ask first).
#[cfg(not(target_os = "linux"))]
fn resident_bytes() -> Option<u64> {
    None
}

/// Draws the title bar, the selected body, and the status bar.
impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = if self.issues_open {
            self.issues_panel(cx).into_any_element()
        } else {
            match &self.body {
                Body::Empty => self.empty_state(cx).into_any_element(),
                Body::Table(timeline) => {
                    div().size_full().child(timeline.clone()).into_any_element()
                }
            }
        };
        v_flex()
            .size_full()
            .key_context("Shell")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &OpenFiles, window, cx| this.prompt_open(window, cx)))
            .child(self.title_bar(cx))
            .child(
                div()
                    .flex_1()
                    .min_h(px(ROW_HEIGHT))
                    .overflow_hidden()
                    .child(body),
            )
            .child(self.status_bar(cx))
    }
}

#[cfg(test)]
mod tests {
    use super::{format_bytes, group_thousands, issue_label};

    #[test]
    fn thousands_are_grouped() {
        assert_eq!(group_thousands(0), "0");
        assert_eq!(group_thousands(999), "999");
        assert_eq!(group_thousands(1000), "1,000");
        assert_eq!(group_thousands(4_218_771), "4,218,771");
    }

    #[test]
    fn one_issue_is_singular() {
        assert_eq!(issue_label(0), "0 issues");
        assert_eq!(issue_label(1), "1 issue");
        assert_eq!(issue_label(2), "2 issues");
        assert_eq!(issue_label(1200), "1,200 issues");
    }

    #[test]
    fn memory_uses_decimal_megabytes_then_gigabytes() {
        assert_eq!(format_bytes(812_400_000), "812 MB");
        assert_eq!(format_bytes(1_450_000_000), "1.4 GB");
        assert_eq!(format_bytes(999_999_999), "999 MB");
    }
}
