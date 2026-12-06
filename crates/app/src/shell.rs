//! The window shell (UI plan sections 2 and 7): title bar, body, status bar.
//! The body is the empty state until a file is open, then the table; the issues panel can
//! replace it. Loading runs in the background and shows in the status bar.

use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::{
    AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, PathPromptOptions, Render, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, actions,
    component::{
        ActiveTheme as _, Sizable as _, StyledExt as _, TitleBar,
        button::{Button, ButtonVariants as _},
        h_flex,
        status_bar::StatusBar,
        table::TableState,
        theme::Theme,
        v_flex,
    },
    div, img,
    prelude::FluentBuilder as _,
    px,
};
use nenrin_core::{
    export::Format,
    filter::Filter,
    histogram::Histogram,
    load::{LoadError, Progress},
    pivot::Pivot,
};

use crate::{
    data::Dataset,
    exporter::{self, ExportHandle},
    filterbar::{FilterBar, FilterBarEvent},
    groups::{self, Column, GroupRun},
    inspector::RawXml,
    loader::{self, Finished, LoadHandle},
    pivots,
    strip::{self, ContextCache},
    stripview::{Strip, StripEvent},
    table::{ROW_HEIGHT, Source, Timeline, TimelineDelegate, TimelineEvent},
    tracker::FilterTracker,
    tz::{self, ZoneMode},
};

actions!(
    nenrin,
    [
        OpenFiles,
        ToggleZone,
        ToggleInspector,
        ToggleTheme,
        ExportRows
    ]
);

/// Typing waits this long before the filter runs (plan 4.2).
const TEXT_DEBOUNCE: Duration = Duration::from_millis(150);
/// A filter slower than this dims the table and shows "Filtering" (plan 4.2).
const SLOW_FILTER: Duration = Duration::from_millis(150);

/// The inspector's tabs (plan section 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Fields,
    Provenance,
    RawXml,
    Groups,
}

/// The last export's result line, until dismissed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportNote {
    Done(String),
    Failed(String),
}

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
    pub(crate) dataset: Option<Arc<Dataset>>,
    loading: Option<LoadHandle>,
    /// The last failed open; the previous state stays on screen.
    error: Option<String>,
    issues_open: bool,
    /// The export panel replaces the body.
    export_open: bool,
    exporting: Option<ExportHandle>,
    export_note: Option<ExportNote>,
    focus: FocusHandle,
    pub(crate) filter_bar: Entity<FilterBar>,
    zone: ZoneMode,
    loaded_at: Option<Instant>,
    /// Bumped on every filter request; a result for an older number is dropped.
    filter: FilterTracker,
    pub(crate) strip: Entity<Strip>,
    /// The strip's histogram for the filter without its time range, so a brush never rescans.
    context: ContextCache,
    histogram: Option<Arc<Histogram>>,
    /// Groups tab: the column, its counts for the shown result, and which count is current.
    pub(crate) group_column: Column,
    pub(crate) group_run: GroupRun,
    /// A filter is running and has taken longer than [`SLOW_FILTER`].
    last_filter_ms: Option<f64>,
    pub(crate) inspector_open: bool,
    pub(crate) tab: Tab,
    /// Store row id of the selected event.
    pub(crate) selected: Option<u32>,
    pub(crate) raw: RawXml,
    /// The file the user chose for Raw XML after the original moved.
    pub(crate) chosen: Option<PathBuf>,
    pub(crate) raw_gen: u64,
    _subscriptions: Vec<Subscription>,
}

impl Shell {
    /// Starts on the empty state with keyboard focus.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let filter_bar = cx.new(|cx| FilterBar::new(window, cx));
        let on_bar = cx.subscribe_in(&filter_bar, window, |this, _, event, window, cx| {
            let FilterBarEvent::Changed { debounce } = event;
            this.request_filter(*debounce, window, cx);
        });
        let strip = cx.new(Strip::new);
        let on_strip = cx.subscribe_in(&strip, window, |this, _, event, window, cx| {
            this.strip_event(event, window, cx);
        });
        Self {
            body: Body::Empty,
            dataset: None,
            loading: None,
            error: None,
            issues_open: false,
            export_open: false,
            exporting: None,
            export_note: None,
            focus,
            filter_bar,
            zone: ZoneMode::Utc,
            loaded_at: None,
            filter: FilterTracker::default(),
            strip,
            context: ContextCache::default(),
            histogram: None,
            group_column: Column::Level,
            group_run: GroupRun::default(),
            last_filter_ms: None,
            inspector_open: true,
            tab: Tab::Fields,
            selected: None,
            raw: RawXml::Idle,
            chosen: None,
            raw_gen: 0,
            _subscriptions: vec![on_bar, on_strip],
        }
    }

    /// The synthetic table of the spike, for `--synthetic` and `--bench`.
    pub fn with_synthetic(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut shell = Self::new(window, cx);
        shell.body = Body::Table(cx.new(|cx| Timeline::new(Source::Synthetic, window, cx)));
        shell
    }

    /// When the last load finished and its table was created; `None` for the synthetic table.
    pub fn finished_load_at(&self) -> Option<Instant> {
        self.loaded_at
    }

    /// True once a load ended without giving a dataset (error, rejection, panic).
    pub fn load_failed(&self) -> bool {
        self.loading.is_none() && self.dataset.is_none() && self.error.is_some()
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
            Finished::Loaded(data) => self.show_loaded(data, window, cx),
            Finished::Rejected(reason) => self.error = Some(reason),
            // A cancel is the user's own choice; no message.
            Finished::Failed(LoadError::Cancelled) => {}
            Finished::Failed(error) => self.error = Some(error.to_string()),
            Finished::Died => self.error = Some(LOADER_DIED.to_string()),
        }
        cx.notify();
        true
    }

    /// Replaces the view with a freshly loaded dataset; the filter and selection start over.
    fn show_loaded(&mut self, data: Arc<Dataset>, window: &mut Window, cx: &mut Context<Self>) {
        let data = Arc::new(data.with_zone(self.zone));
        let timeline = cx.new(|cx| Timeline::new(Source::Data(data.clone()), window, cx));
        let follow = cx.subscribe_in(
            &timeline,
            window,
            |this, _, event: &TimelineEvent, window, cx| {
                let TimelineEvent::Selected(id) = event;
                this.select(*id, window, cx);
            },
        );
        self._subscriptions.truncate(2);
        self._subscriptions.push(follow);
        self.filter.reset();
        self.context.reset();
        self.group_run.reset();
        // The first scan already made the strip's histogram with the default result.
        self.histogram = data.first_histogram();
        if let Some(histogram) = &self.histogram {
            self.context.store(data.filter(), histogram.clone());
        }
        self.last_filter_ms = None;
        self.selected = None;
        self.raw = RawXml::Idle;
        self.chosen = None;
        self.filter_bar.update(cx, |bar, cx| {
            bar.clear_all(window, cx);
            bar.set_store(&data.loaded.store, window, cx);
        });
        self.body = Body::Table(timeline);
        self.export_open = false;
        self.dataset = Some(data);
        self.loaded_at = Some(Instant::now());
        self.issues_open = false;
        self.update_strip(cx);
        self.refresh_groups(window, cx);
    }

    /// Runs the filter now or after the typing debounce.
    fn request_filter(&mut self, debounce: bool, window: &mut Window, cx: &mut Context<Self>) {
        let generation = self.filter.request();
        if !debounce {
            self.run_filter(generation, window, cx);
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(TEXT_DEBOUNCE).await;
            let _ = this.update_in(cx, |shell, window, cx| {
                if shell.filter.is_current(generation) {
                    shell.run_filter(generation, window, cx);
                }
            });
        })
        .detach();
    }

    /// Converts the form and scans the store off the UI thread. A newer request cancels
    /// this scan, and a result that still arrives for an older request is dropped.
    fn run_filter(&mut self, generation: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(data) = self.dataset.clone() else {
            return;
        };
        let form = self.filter_bar.read(cx).form().clone();
        let filter = match form.to_filter(tz::provider(self.zone)) {
            Ok(filter) => filter,
            Err(errors) => {
                self.filter_bar
                    .update(cx, |bar, cx| bar.set_errors(errors, cx));
                // No scan answers this request, so an earlier slow one must stop dimming (F1).
                self.filter.invalid();
                cx.notify();
                return;
            }
        };
        self.filter_bar
            .update(cx, |bar, cx| bar.set_errors(Default::default(), cx));
        // The shown result already answers this filter (the controls were reset to what is
        // shown, as after a load): a scan would only build a second copy of it (audit 8a F1).
        if strip::already_shown(data.filter(), &filter) {
            self.filter.finish(generation);
            cx.notify();
            return;
        }
        let started = Instant::now();
        let loaded = data.loaded.clone();
        let cancel = self.filter.cancel_flag();
        let how = strip::plan(&self.context, &filter);
        let scan = cx.background_executor().spawn(async move {
            let scanned = strip::scan(&loaded.store, &filter, how, &cancel)?;
            Some((filter, scanned))
        });
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(SLOW_FILTER).await;
            let _ = this.update(cx, |shell, cx| {
                shell.filter.mark_slow(generation);
                cx.notify();
            });
        })
        .detach();
        cx.spawn_in(window, async move |this, cx| {
            // `None`: a newer request stopped this scan; its own result is on the way.
            let Some((filter, scanned)) = scan.await else {
                return;
            };
            let _ = this.update_in(cx, |shell, window, cx| {
                let current = strip::accept(
                    &mut shell.filter,
                    &mut shell.context,
                    generation,
                    &filter,
                    &scanned.histogram,
                );
                if !current {
                    return;
                }
                // The dataset in force now, not the one the scan started on: a zone toggle or a
                // table sort made meanwhile must survive (audit 8a F4).
                let Some(current) = shell.dataset.clone() else {
                    return;
                };
                shell.last_filter_ms = Some(started.elapsed().as_secs_f64() * 1e3);
                shell.histogram = Some(scanned.histogram);
                shell.show_result(current.with_result(filter, scanned.result), cx);
                shell.refresh_groups(window, cx);
            });
        })
        .detach();
    }

    /// Puts `data` under the table and keeps the shell's copy in step.
    fn show_result(&mut self, data: Dataset, cx: &mut Context<Self>) {
        let data = Arc::new(data);
        self.dataset = Some(data.clone());
        self.update_strip(cx);
        if let Body::Table(timeline) = &self.body {
            timeline.update(cx, |timeline, cx| {
                timeline.set_source(Source::Data(data), cx)
            });
        }
        cx.notify();
    }

    /// Gives the strip the histogram and the range of the dataset on screen.
    fn update_strip(&mut self, cx: &mut Context<Self>) {
        let Some(data) = self.dataset.clone() else {
            return;
        };
        let histogram = self.histogram.clone();
        self.strip.update(cx, |strip, cx| {
            strip.set(
                histogram,
                data.filter().time_range,
                data.zone(),
                data.shown(),
                cx,
            );
        });
    }

    /// Switches between UTC and local time; stored instants do not change (ADR-027).
    pub(crate) fn toggle_zone(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.zone = self.zone.toggled();
        let zone = self.zone;
        self.filter_bar
            .update(cx, |bar, cx| bar.set_zone(zone, window, cx));
        if let Some(data) = self.dataset.clone() {
            self.show_result(data.with_zone(zone), cx);
        }
        cx.notify();
    }

    /// A strip gesture sets or clears the From and To fields, in the displayed zone, and the
    /// filter follows from them like from typing (design 4.4).
    fn strip_event(&mut self, event: &StripEvent, window: &mut Window, cx: &mut Context<Self>) {
        let mut next = self.filter_bar.read(cx).form().clone();
        match event {
            StripEvent::Brushed(range) => {
                let Some((from, to)) = strip::range_texts(*range, tz::provider(self.zone)) else {
                    return;
                };
                let ambiguous = strip::is_ambiguous(*range, tz::provider(self.zone));
                self.strip.update(cx, |strip, cx| {
                    strip.set_ambiguous(ambiguous.then(|| (from.clone(), to.clone())), cx)
                });
                (next.from, next.to) = (from, to);
            }
            StripEvent::Cleared => {
                next.from.clear();
                next.to.clear();
            }
        }
        self.filter_bar
            .update(cx, |bar, cx| bar.set_form(next, window, cx));
    }

    /// Inspector pivot: writes the core filter's fields into the filter bar.
    pub(crate) fn apply_pivot(
        &mut self,
        pivot: Pivot,
        filter: &Filter,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let form = self.filter_bar.read(cx).form().clone();
        let Some(next) = pivots::applied(&form, pivot, filter, tz::provider(self.zone)) else {
            return;
        };
        self.filter_bar
            .update(cx, |bar, cx| bar.set_form(next, window, cx));
    }

    /// Groups tab: a click adds the value to its control, a second click removes it.
    pub(crate) fn toggle_group(
        &mut self,
        value: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let form = self.filter_bar.read(cx).form().clone();
        let next = groups::toggled(&form, self.group_column, value);
        self.filter_bar
            .update(cx, |bar, cx| bar.set_form(next, window, cx));
    }

    pub(crate) fn set_group_column(
        &mut self,
        column: Column,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.group_column = column;
        self.group_run.counts = None;
        self.refresh_groups(window, cx);
    }

    /// Recounts the groups of the shown result off the UI thread; only while the tab is open.
    /// An older count that arrives late is dropped by its generation.
    pub(crate) fn refresh_groups(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(data) = self.dataset.clone().filter(|_| self.tab == Tab::Groups) else {
            return;
        };
        let generation = self.group_run.request();
        let key = self.group_column.key();
        let work = cx.background_executor().spawn(async move {
            data.loaded
                .store
                .group_counts(data.result(), key, groups::LIMIT)
        });
        cx.spawn_in(window, async move |this, cx| {
            let counts = work.await;
            let _ = this.update(cx, |shell, cx| {
                if shell.group_run.finish(generation, counts) {
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn toggle_inspector(&mut self, cx: &mut Context<Self>) {
        self.inspector_open = !self.inspector_open;
        cx.notify();
    }

    /// The table's selection changed; the inspector follows.
    fn select(&mut self, id: Option<u32>, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected == id {
            return;
        }
        self.selected = id;
        self.raw = RawXml::Idle;
        self.chosen = None;
        self.raw_gen += 1;
        // The tab stays open across rows, so nothing else would start the read for the new row.
        if crate::inspector::raw_load_on_select(self.tab == Tab::RawXml, id) {
            self.load_raw(window, cx);
        }
        cx.notify();
    }

    /// Opens an inspector tab; Raw XML loads the first time it is shown for a row.
    pub(crate) fn set_tab(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        self.tab = tab;
        if tab == Tab::RawXml && self.raw == RawXml::Idle {
            self.load_raw(window, cx);
        }
        if tab == Tab::Groups {
            self.refresh_groups(window, cx);
        }
        cx.notify();
    }

    /// Re-reads the selected record's XML off the UI thread.
    pub(crate) fn load_raw(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(data), Some(id)) = (self.dataset.clone(), self.selected) else {
            return;
        };
        self.raw_gen += 1;
        let generation = self.raw_gen;
        self.raw = RawXml::Loading;
        let chosen = self.chosen.clone();
        let work = cx
            .background_executor()
            .spawn(async move { crate::rawxml::load(&data, id, chosen.as_deref()) });
        cx.spawn_in(window, async move |this, cx| {
            let state = work.await;
            let _ = this.update(cx, |shell, cx| {
                if shell.raw_gen == generation {
                    shell.raw = state;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Uses `path` for Raw XML; the worker checks size and SHA-256 on the file it reads, so a
    /// file that is not the recorded source is refused before any XML is shown (plan 5.4).
    pub(crate) fn use_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.chosen = Some(path);
        self.load_raw(window, cx);
    }

    /// "Choose file...": a read-only picker for one file.
    pub(crate) fn choose_source(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose the source EVTX file".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(mut paths))) = picked.await
                && let Some(path) = paths.pop()
            {
                let _ = this.update_in(cx, |shell, window, cx| shell.use_file(path, window, cx));
            }
        })
        .detach();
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

    /// Ctrl+E: shows or hides the export panel; there is nothing to export before a load, or
    /// while another export runs.
    fn toggle_export_panel(&mut self, cx: &mut Context<Self>) {
        if self.dataset.is_none() || self.exporting.is_some() {
            return;
        }
        self.export_open = !self.export_open;
        cx.notify();
    }

    /// Asks where to save, then writes the rows as shown in the background.
    fn start_export(&mut self, format: Format, window: &mut Window, cx: &mut Context<Self>) {
        let Some(data) = self.dataset.clone() else {
            return;
        };
        let home = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map_or_else(|| PathBuf::from("."), PathBuf::from);
        let name = exporter::suggested_name(&data, format);
        let picked = cx.prompt_for_new_path(&home, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let outcome = picked.await;
            let _ = this.update_in(cx, |shell, window, cx| match outcome {
                Ok(Ok(Some(path))) => shell.run_export(data, format, path, window, cx),
                Ok(Ok(None)) => {}
                Ok(Err(error)) => {
                    shell.export_note = Some(ExportNote::Failed(format!(
                        "cannot open the save dialog: {error}"
                    )));
                    cx.notify();
                }
                Err(_) => {
                    shell.export_note = Some(ExportNote::Failed(
                        "the save dialog closed without an answer".into(),
                    ));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn run_export(
        &mut self,
        data: Arc<Dataset>,
        format: Format,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.export_open = false;
        self.export_note = None;
        self.exporting = Some(exporter::spawn(data, format, path));
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(LOAD_POLL).await;
                let Ok(finished) = this.update(cx, |shell, cx| shell.poll_export(cx)) else {
                    return;
                };
                if finished {
                    return;
                }
            }
        })
        .detach();
    }

    /// True once the export ended, so the poll loop can stop.
    fn poll_export(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(handle) = &self.exporting else {
            return true;
        };
        let Some(done) = handle.try_finish() else {
            cx.notify();
            return false;
        };
        self.exporting = None;
        self.export_note = exporter::note_for(&done);
        cx.notify();
        true
    }

    /// The export panel: what will be written and the two formats to choose from.
    fn export_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let (shown, zone) = self
            .dataset
            .as_ref()
            .map_or((0, ZoneMode::Utc), |data| (data.shown(), data.zone()));
        v_flex()
            .size_full()
            .p(px(16.))
            .gap(px(12.))
            .child(div().font_semibold().child("Export"))
            .child(div().text_color(muted).child(format!(
                "Writes the {} rows shown, in the order shown, with times in {}. A manifest file \
                 beside it records the filter, the source files and the SHA-256 of the output.",
                group_thousands(shown),
                zone.label()
            )))
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(
                        Button::new("export-csv")
                            .label("Export CSV\u{2026}")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.start_export(Format::Csv, window, cx)
                            })),
                    )
                    .child(
                        Button::new("export-jsonl")
                            .label("Export JSONL\u{2026}")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.start_export(Format::Jsonl, window, cx)
                            })),
                    )
                    .child(
                        Button::new("export-close")
                            .label("Close")
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_export_panel(cx))),
                    ),
            )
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
                            Button::new("zone-switch")
                                .ghost()
                                .small()
                                .label(format!("{} time", self.zone.toggled().label()))
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.toggle_zone(window, cx)),
                                ),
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
                .child(div().w(px(430.)).child(issue.code.to_string()))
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
        if let Some(handle) = &self.exporting {
            let (written, total) = handle.progress();
            return bar
                .left(format!(
                    "Exporting {} of {} rows",
                    group_thousands(written as usize),
                    group_thousands(total as usize)
                ))
                .right(
                    Button::new("export-cancel")
                        .ghost()
                        .small()
                        .label("Cancel")
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(handle) = &this.exporting {
                                handle.cancel();
                            }
                            cx.notify();
                        })),
                );
        }
        if let Some(note) = &self.export_note {
            let (text, color) = match note {
                ExportNote::Done(text) => (text.clone(), cx.theme().muted_foreground),
                ExportNote::Failed(text) => (format!("Export failed: {text}"), cx.theme().danger),
            };
            return bar.left(div().text_color(color).child(text)).right(
                Button::new("export-dismiss")
                    .ghost()
                    .small()
                    .label("Dismiss")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.export_note = None;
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
        let (shown, total, issues, partial) = match (&self.dataset, &self.body) {
            (Some(data), _) => (
                data.shown(),
                data.total(),
                data.issue_total(),
                data.partial_sources(),
            ),
            (None, Body::Table(_)) => (crate::rows::ROW_COUNT, crate::rows::ROW_COUNT, 0, 0),
            (None, Body::Empty) => {
                return bar.left(format!(
                    "No file open \u{b7} memory {} \u{b7} UTC",
                    memory_text()
                ));
            }
        };
        let filter_note = match (self.filter.is_slow(), self.last_filter_ms) {
            (true, _) => " \u{b7} Filtering".to_string(),
            (false, Some(ms)) => format!(" \u{b7} filter {ms:.0} ms"),
            (false, None) => String::new(),
        };
        let bar = bar.left(format!(
            "{} of {}{filter_note}{} \u{b7} memory {} \u{b7} {}",
            group_thousands(shown),
            group_thousands(total),
            partial_note(partial),
            memory_text(),
            self.zone.label(),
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

/// ` · 1 partial source`, or nothing when every source loaded completely.
pub fn partial_note(count: usize) -> String {
    match count {
        0 => String::new(),
        1 => " \u{b7} 1 partial source".to_string(),
        n => format!(" \u{b7} {n} partial sources"),
    }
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
        let body = if self.export_open {
            self.export_panel(cx).into_any_element()
        } else if self.issues_open {
            self.issues_panel(cx).into_any_element()
        } else {
            match &self.body {
                Body::Empty => self.empty_state(cx).into_any_element(),
                Body::Table(timeline) => self.table_body(timeline.clone(), cx).into_any_element(),
            }
        };
        v_flex()
            .size_full()
            .key_context("Shell")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &OpenFiles, window, cx| this.prompt_open(window, cx)))
            .on_action(cx.listener(|this, _: &ToggleZone, window, cx| this.toggle_zone(window, cx)))
            .on_action(cx.listener(|this, _: &ToggleInspector, _, cx| this.toggle_inspector(cx)))
            .on_action(cx.listener(|_, _: &ToggleTheme, _, cx| crate::theme::toggle(cx)))
            .on_action(cx.listener(|this, _: &ExportRows, _, cx| this.toggle_export_panel(cx)))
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

impl Shell {
    /// Filter rows, then the table (dimmed while a slow filter runs) beside the inspector.
    fn table_body(&self, timeline: Entity<Timeline>, cx: &mut Context<Self>) -> impl IntoElement {
        let no_rows = self.dataset.as_ref().is_some_and(|data| data.shown() == 0);
        let table = div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .when(self.filter.is_slow(), |this| {
                this.opacity(crate::theme::DIMMED_TABLE_OPACITY)
            })
            .child(timeline)
            .when(no_rows, |this| this.child(self.empty_result(cx)));
        let strip = div()
            .when(self.filter.is_slow(), |this| {
                this.opacity(crate::theme::DIMMED_TABLE_OPACITY)
            })
            .child(self.strip.clone());
        let column = v_flex()
            .flex_1()
            .h_full()
            .min_w_0()
            .when(self.histogram.is_some(), |this| this.child(strip))
            .child(table);
        v_flex()
            .size_full()
            .when(self.dataset.is_some(), |this| {
                this.child(self.filter_bar.clone())
            })
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .child(column)
                    .when(self.inspector_open && self.dataset.is_some(), |this| {
                        this.child(self.inspector(cx))
                    }),
            )
    }

    /// The table body when no row matches (plan 4.3): what is active, each with its own button.
    fn empty_result(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let total = self.dataset.as_ref().map_or(0, |data| data.total());
        let active = self.filter_bar.read(cx).form().active();
        let buttons = active.into_iter().enumerate().map(|(ix, (kind, name))| {
            Button::new(("clear-one", ix))
                .ghost()
                .small()
                .label(format!("{name} \u{d7}"))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.filter_bar
                        .update(cx, |bar, cx| bar.clear(kind, window, cx));
                }))
        });
        v_flex()
            .absolute()
            .top(px(crate::table::HEADER_HEIGHT))
            .left_0()
            .right_0()
            .bottom_0()
            .bg(cx.theme().background)
            .items_center()
            .justify_center()
            .gap(px(8.))
            .child(
                div()
                    .text_size(px(16.))
                    .font_semibold()
                    .child("No events match these filters."),
            )
            .child(
                div()
                    .text_color(muted)
                    .child(format!("0 of {} events.", group_thousands(total))),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .justify_center()
                    .gap(px(4.))
                    .children(buttons),
            )
            .child(
                Button::new("clear-all-empty")
                    .label("Clear all filters")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.filter_bar
                            .update(cx, |bar, cx| bar.clear_all(window, cx));
                    })),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{format_bytes, group_thousands, issue_label, partial_note};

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
        assert_eq!(partial_note(0), "");
        assert_eq!(partial_note(1), " \u{b7} 1 partial source");
        assert_eq!(partial_note(3), " \u{b7} 3 partial sources");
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
