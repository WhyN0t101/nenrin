//! The histogram strip as a view (design 4.4): bars, the brushed range, axis labels, the
//! unknown-time line and the Clear range control. It owns only what is on screen; the filter
//! it implies is set by its owner when it emits [`StripEvent`].

use std::{cell::Cell, rc::Rc, sync::Arc};

use gpui_kit::{
    Bounds, Context, EventEmitter, FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Render,
    StatefulInteractiveElement as _, Styled as _, Window, canvas,
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div, fill, point,
    prelude::FluentBuilder as _,
    px, relative, size,
};
use nenrin_core::histogram::Histogram;

use crate::{
    shell::group_thousands,
    strip::{
        axis_labels, bar_height, brush_range, brush_words, bucket_at, columns, context_total,
        drag_survives, instant_text, marker, range_texts, unknown_time_line,
    },
    theme::{Palette, color},
    tz::{self, ZoneMode},
};

const BARS_HEIGHT: f32 = 44.0;
const ROW_HEIGHT: f32 = 20.0;
/// Total strip height: bars, axis row, and the row for the range words and unknown-time line.
pub const STRIP_HEIGHT: f32 = BARS_HEIGHT + 2.0 * ROW_HEIGHT;
const EDGE_PX: f32 = 2.0;
/// One axis label per this many pixels of strip width, between 3 and 6 labels.
const LABEL_SPACING_PX: f32 = 160.0;

/// What the strip asks of its owner.
pub enum StripEvent {
    /// The pointer released a drag or click: set this inclusive range.
    Brushed((i64, i64)),
    /// Clear range, or Escape.
    Cleared,
}

/// The strip's view state.
pub struct Strip {
    histogram: Option<Arc<Histogram>>,
    /// The time range of the filter in force.
    range: Option<(i64, i64)>,
    /// The From and To texts of a brush that fell in a repeated hour: the filter reads them as
    /// the earlier instants. The note shows while the range in force still has these texts.
    ambiguous: Option<(String, String)>,
    zone: ZoneMode,
    /// Rows the filter shows, for the words under the strip.
    shown: usize,
    /// Buckets under a drag in progress: where it started and where the pointer is.
    drag: Option<(usize, usize)>,
    hover: Option<usize>,
    /// Painted bounds of the bars area, written during paint and read by the mouse handlers.
    bounds: Rc<Cell<Bounds<Pixels>>>,
    focus: FocusHandle,
}

impl EventEmitter<StripEvent> for Strip {}

impl Strip {
    /// A strip with no result yet; the owner calls `set` when one arrives.
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            histogram: None,
            range: None,
            ambiguous: None,
            zone: ZoneMode::Utc,
            shown: 0,
            drag: None,
            hover: None,
            bounds: Rc::new(Cell::new(Bounds::default())),
            focus: cx.focus_handle(),
        }
    }

    /// Shows a new result: the context histogram, the range in force, the zone and row count.
    pub fn set(
        &mut self,
        histogram: Option<Arc<Histogram>>,
        range: Option<(i64, i64)>,
        zone: ZoneMode,
        shown: usize,
        cx: &mut Context<Self>,
    ) {
        if !drag_survives(self.histogram.as_deref(), histogram.as_deref()) {
            self.drag = None;
        }
        self.histogram = histogram;
        self.range = range;
        self.zone = zone;
        self.shown = shown;
        cx.notify();
    }

    /// Records the texts of a brush whose ends read back as another instant, or `None`.
    pub fn set_ambiguous(&mut self, texts: Option<(String, String)>, cx: &mut Context<Self>) {
        self.ambiguous = texts;
        cx.notify();
    }

    /// Bucket under window position `x`.
    fn bucket_under(&self, x: Pixels) -> Option<usize> {
        let bounds = self.bounds.get();
        let histogram = self.histogram.as_ref()?;
        bucket_at(
            f32::from(x - bounds.origin.x),
            f32::from(bounds.size.width),
            histogram.counts.len(),
        )
    }

    fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.button != MouseButton::Left {
            return;
        }
        window.focus(&self.focus, cx);
        if let Some(bucket) = self.bucket_under(event.position.x) {
            self.drag = Some((bucket, bucket));
            cx.notify();
        }
    }

    fn moved(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let under = self.bucket_under(event.position.x);
        let dragging = event.pressed_button == Some(MouseButton::Left);
        if let (Some((start, _)), Some(bucket), true) = (self.drag, under, dragging) {
            self.drag = Some((start, bucket));
        }
        self.hover = under;
        cx.notify();
    }

    fn release(&mut self, cx: &mut Context<Self>) {
        let Some((a, b)) = self.drag.take() else {
            return;
        };
        let range = self
            .histogram
            .as_ref()
            .and_then(|histogram| brush_range(histogram, a, b));
        if let Some(range) = range {
            cx.emit(StripEvent::Brushed(range));
        }
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        if event.keystroke.key == "escape" && self.range.is_some() {
            cx.emit(StripEvent::Cleared);
        }
    }

    /// The range to mark: the drag in progress, else the filter's range.
    fn marked(&self, histogram: &Histogram) -> Option<(f32, f32)> {
        if let Some((a, b)) = self.drag {
            return marker(histogram, brush_range(histogram, a, b)?);
        }
        marker(histogram, self.range?)
    }

    /// The line under the strip's left end: the hovered bucket, else the brushed range.
    fn words(&self, histogram: &Histogram) -> Option<String> {
        let zone = tz::provider(self.zone);
        if let Some(bucket) = self.hover.filter(|_| self.drag.is_none()) {
            let (from, to) = histogram.bucket_range(bucket)?;
            let count = histogram.counts.get(bucket).copied().unwrap_or(0);
            return Some(format!(
                "{} to {} \u{b7} {} events",
                instant_text(from, zone)?,
                instant_text(to, zone)?,
                group_thousands(count as usize)
            ));
        }
        let range = self.range?;
        let ambiguous = self.ambiguous.is_some() && self.ambiguous == range_texts(range, zone);
        brush_words(range, zone, self.shown, context_total(histogram), ambiguous)
    }
}

impl Render for Strip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = Palette::for_mode(cx.theme().is_dark());
        let muted = cx.theme().muted_foreground;
        let Some(histogram) = self.histogram.clone() else {
            return div().h(px(STRIP_HEIGHT)).into_any_element();
        };
        let brushed = self.range.is_some();
        let unknown = unknown_time_line(histogram.without_time, brushed);
        if histogram.counts.is_empty() {
            return v_flex()
                .h(px(STRIP_HEIGHT))
                .items_center()
                .justify_center()
                .gap(px(4.))
                .child(
                    div()
                        .id("strip-empty")
                        .text_color(muted)
                        .child("No events to chart."),
                )
                .when(brushed, |this| {
                    this.child(
                        Button::new("strip-clear-empty")
                            .ghost()
                            .xsmall()
                            .label("Clear range")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(StripEvent::Cleared))),
                    )
                })
                .when_some(unknown, |this, line| {
                    this.child(
                        div()
                            .text_size(px(12.))
                            .text_color(color(palette.unknown_time_text))
                            .child(line),
                    )
                })
                .into_any_element();
        }
        let zone = tz::provider(self.zone);
        let width = f32::from(self.bounds.get().size.width);
        let label_count = ((width / LABEL_SPACING_PX) as usize).clamp(3, 6);
        let labels = axis_labels(&histogram, zone, label_count);
        let total = context_total(&histogram);
        let accessible = format!(
            "Event histogram, {} to {}, {} events",
            instant_text(histogram.start_ns, zone).unwrap_or_default(),
            instant_text(histogram.end_ns, zone).unwrap_or_default(),
            group_thousands(total as usize)
        );
        let bars = {
            let bounds_cell = self.bounds.clone();
            let counts = histogram.counts.clone();
            let marked = self.marked(&histogram);
            let (bar, fill_c, edge) = (
                color(palette.strip_bar),
                color(palette.brush_fill),
                color(palette.brush_edge),
            );
            canvas(
                move |bounds, _, _| bounds_cell.set(bounds),
                move |bounds, (), window, _| {
                    let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                    let at = |x: f32, y: f32, bw: f32, bh: f32| {
                        Bounds::new(
                            point(bounds.origin.x + px(x), bounds.origin.y + px(y)),
                            size(px(bw), px(bh)),
                        )
                    };
                    if let Some((from, to)) = marked {
                        window.paint_quad(fill(at(from * w, 0.0, (to - from) * w, h), fill_c));
                    }
                    let cols = columns(&counts, w);
                    let max = cols.iter().copied().max().unwrap_or(0);
                    let step = w / cols.len().max(1) as f32;
                    for (i, count) in cols.iter().enumerate() {
                        let bh = bar_height(*count, max, h).min(h);
                        if bh > 0.0 {
                            window.paint_quad(fill(at(i as f32 * step, h - bh, step, bh), bar));
                        }
                    }
                    if let Some((from, to)) = marked {
                        for x in [from * w, to * w - EDGE_PX] {
                            window.paint_quad(fill(at(x.max(0.0), 0.0, EDGE_PX, h), edge));
                        }
                    }
                },
            )
            .size_full()
        };
        let dimmed_words = self.words(&histogram);
        v_flex()
            .id("strip")
            .aria_label(accessible)
            .h(px(STRIP_HEIGHT))
            .px(px(12.))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event, _, cx| this.key(event, cx)))
            .child(
                div()
                    .id("strip-bars")
                    .h(px(BARS_HEIGHT))
                    .w_full()
                    .child(bars)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event, window, cx| this.press(event, window, cx)),
                    )
                    .on_mouse_move(cx.listener(|this, event, _, cx| this.moved(event, cx)))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, _: &MouseUpEvent, _, cx| this.release(cx)),
                    )
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|this, _: &MouseUpEvent, _, cx| this.release(cx)),
                    )
                    .on_hover(cx.listener(|this, over: &bool, _, cx| {
                        if !over {
                            this.hover = None;
                            cx.notify();
                        }
                    })),
            )
            .child(
                div()
                    .relative()
                    .h(px(ROW_HEIGHT))
                    .w_full()
                    .text_size(px(11.))
                    .text_color(muted)
                    .children(labels.into_iter().map(|(fraction, text)| {
                        div()
                            .absolute()
                            .left(relative(fraction))
                            .top_0()
                            .child(text)
                    })),
            )
            .child(
                h_flex()
                    .h(px(ROW_HEIGHT))
                    .items_center()
                    .justify_between()
                    .text_size(px(12.))
                    .child(
                        div()
                            .id("strip-words")
                            .text_color(cx.theme().foreground)
                            .child(dimmed_words.unwrap_or_default()),
                    )
                    .child(
                        h_flex()
                            .gap(px(8.))
                            .items_center()
                            .when_some(unknown, |this, line| {
                                this.child(
                                    div()
                                        .text_color(color(palette.unknown_time_text))
                                        .child(line),
                                )
                            })
                            .when(brushed, |this| {
                                this.child(
                                    Button::new("strip-clear")
                                        .ghost()
                                        .xsmall()
                                        .label("Clear range")
                                        .on_click(
                                            cx.listener(|_, _, _, cx| cx.emit(StripEvent::Cleared)),
                                        ),
                                )
                            }),
                    ),
            )
            .into_any_element()
    }
}
