//! The inspector pane and the empty-result message (UI plan sections 4.3 and 5): view code
//! over the plain data in `inspector.rs` and `form.rs`.

use gpui_kit::{
    ClipboardItem, Context, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _,
    component::{
        ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, StyledExt as _,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use crate::{
    assets::MONO_FAMILY,
    data::Dataset,
    groups::{self, Column},
    inspector::{
        Detail, Fields, MovedReason, Provenance, RawXml, expected_lines, locator_text, size_text,
    },
    pivots, severity,
    shell::{Shell, Tab, group_thousands},
    theme::{Palette, color},
};

pub const INSPECTOR_WIDTH: f32 = 380.0;

impl Shell {
    /// The right-hand pane: tabs, then the tab's content or the hint.
    pub(crate) fn inspector(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let muted = cx.theme().muted_foreground;
        let body = if self.tab == Tab::Groups {
            self.groups_view(cx)
        } else {
            match self.selected.zip(self.dataset.as_ref()) {
                None => div()
                    .p(px(16.))
                    .text_color(muted)
                    .child("Select an event to see its details.")
                    .into_any_element(),
                Some((id, data)) => match Detail::of(data, id) {
                    None => div()
                        .p(px(16.))
                        .text_color(muted)
                        .child("This event is no longer in the store.")
                        .into_any_element(),
                    Some(detail) => match self.tab {
                        Tab::Fields => v_flex()
                            .child(fields_view(&detail.fields, cx))
                            .child(self.pivots_view(data, id, cx))
                            .into_any_element(),
                        Tab::Provenance => provenance_view(&detail.provenance, cx),
                        Tab::RawXml => self.raw_view(&detail, cx),
                        Tab::Groups => div().into_any_element(),
                    },
                },
            }
        };
        v_flex()
            .w(px(INSPECTOR_WIDTH))
            .h_full()
            .flex_shrink_0()
            .bg(cx.theme().popover)
            .border_l_1()
            .border_color(cx.theme().border)
            .child(self.tab_bar(cx))
            .child(
                div()
                    .id("inspector-body")
                    .flex_1()
                    .overflow_y_scroll()
                    .child(body),
            )
            .into_any_element()
    }

    /// "Find related" (design 5.5): one button per pivot; a pivot that cannot be built stays
    /// visible and disabled with its reason in words.
    fn pivots_view(&self, data: &Dataset, id: u32, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let rows = pivots::options(data, id)
            .into_iter()
            .flatten()
            .enumerate()
            .map(|(ix, option)| {
                let label = if option.value.is_empty() {
                    option.title.to_string()
                } else {
                    format!("{}: {}", option.title, option.value)
                };
                let button = Button::new(("pivot", ix)).ghost().small().label(label);
                match option.outcome {
                    Ok(filter) => {
                        let pivot = option.pivot;
                        v_flex().child(button.on_click(cx.listener(move |this, _, window, cx| {
                            this.apply_pivot(pivot, &filter, window, cx)
                        })))
                    }
                    Err(reason) => v_flex().child(button.disabled(true)).child(
                        div()
                            .px(px(8.))
                            .text_size(px(12.))
                            .text_color(muted)
                            .child(reason),
                    ),
                }
            });
        v_flex()
            .px(px(12.))
            .pb(px(12.))
            .gap(px(4.))
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(muted)
                    .child("Find related"),
            )
            .children(rows)
    }

    /// The Groups tab (design 5.6).
    fn groups_view(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let muted = cx.theme().muted_foreground;
        let palette = Palette::for_mode(cx.theme().is_dark());
        let chooser =
            h_flex()
                .flex_wrap()
                .gap(px(4.))
                .p(px(12.))
                .children(Column::ALL.into_iter().map(|column| {
                    Button::new(("group-column", column as usize))
                        .ghost()
                        .small()
                        .label(column.name())
                        .selected(self.group_column == column)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.set_group_column(column, window, cx)
                        }))
                }));
        let empty = |text: &'static str| {
            div()
                .px(px(12.))
                .text_color(muted)
                .child(text)
                .into_any_element()
        };
        let list = match (&self.dataset, &self.group_run.counts) {
            (None, _) => empty("No events to group."),
            (Some(data), _) if data.shown() == 0 => empty("No events to group."),
            (Some(_), None) => empty("Counting\u{2026}"),
            (Some(_), Some(counts)) => {
                let form = self.filter_bar.read(cx).form().clone();
                let largest = counts.groups.first().map_or(0, |(_, n)| *n);
                let column = self.group_column;
                let rows = counts
                    .groups
                    .iter()
                    .enumerate()
                    .map(|(ix, (value, count))| {
                        let in_filter = groups::in_filter(&form, column, value);
                        let clicked = value.clone();
                        let level = (column == Column::Level)
                            .then(|| value.parse::<u8>().ok())
                            .flatten();
                        let label = match level {
                            Some(l) => severity::marker(
                                nenrin_core::model::Severity::from_evtx_level(Some(l)),
                                cx,
                            )
                            .into_any_element(),
                            None => div()
                                .child(groups::row_label(column, value))
                                .into_any_element(),
                        };
                        div()
                            .id(("group-row", ix))
                            .px(px(12.))
                            .py(px(2.))
                            .cursor_pointer()
                            .hover(|style| style.bg(color(palette.group_row_hover)))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.toggle_group(&clicked, window, cx)
                            }))
                            .child(
                                h_flex()
                                    .justify_between()
                                    .child(h_flex().gap(px(6.)).child(label).when(
                                        in_filter,
                                        |this| {
                                            this.child(
                                                div()
                                                    .text_size(px(12.))
                                                    .text_color(muted)
                                                    .child("\u{2713} In filter"),
                                            )
                                        },
                                    ))
                                    .child(
                                        div()
                                            .text_color(muted)
                                            .child(group_thousands(*count as usize)),
                                    ),
                            )
                            .child(
                                div().h(px(4.)).w_full().child(
                                    div()
                                        .h_full()
                                        .w(gpui_kit::relative(groups::share(*count, largest)))
                                        .bg(color(palette.group_bar)),
                                ),
                            )
                    });
                v_flex()
                    .children(rows)
                    .when_some(groups::other_line(counts.other), |this, line| {
                        this.child(div().px(px(12.)).pt(px(8.)).text_color(muted).child(line))
                    })
                    .when_some(
                        groups::without_value_line(counts.without_value),
                        |this, line| {
                            this.child(div().px(px(12.)).pt(px(4.)).text_color(muted).child(line))
                        },
                    )
                    .into_any_element()
            }
        };
        v_flex()
            .child(chooser)
            .child(
                div()
                    .when(self.group_run.busy, |this| {
                        this.opacity(crate::theme::DIMMED_TABLE_OPACITY)
                    })
                    .child(list),
            )
            .into_any_element()
    }

    fn tab_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let tab = |id: &'static str, label: &'static str, which: Tab| {
            Button::new(id)
                .ghost()
                .small()
                .label(label)
                .selected(self.tab == which)
                .on_click(cx.listener(move |this, _, window, cx| this.set_tab(which, window, cx)))
        };
        h_flex()
            .h(px(36.))
            .px(px(8.))
            .gap(px(4.))
            .items_center()
            .child(tab("tab-fields", "Fields", Tab::Fields))
            .child(tab("tab-provenance", "Provenance", Tab::Provenance))
            .child(tab("tab-raw", "Raw XML", Tab::RawXml))
            .child(tab("tab-groups", "Groups", Tab::Groups))
    }

    fn raw_view(&self, detail: &Detail, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let muted = cx.theme().muted_foreground;
        match &self.raw {
            RawXml::Idle | RawXml::Loading => div()
                .p(px(16.))
                .text_color(muted)
                .child("Reading the record from the source file\u{2026}")
                .into_any_element(),
            RawXml::Ready { xml, note } => {
                let copy = xml.clone();
                v_flex()
                    .p(px(12.))
                    .gap(px(8.))
                    .child(
                        h_flex()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(muted)
                                    .child(note.clone()),
                            )
                            .child(
                                Button::new("raw-copy")
                                    .ghost()
                                    .small()
                                    .label("Copy")
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            copy.clone(),
                                        ));
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .font_family(MONO_FAMILY)
                            .text_size(px(12.))
                            .child(SharedString::from(xml.clone())),
                    )
                    .into_any_element()
            }
            RawXml::SourceMoved { reason, expected } => {
                let recorded = detail.provenance.recorded.as_ref();
                v_flex()
                    .p(px(16.))
                    .gap(px(8.))
                    .child(div().font_semibold().child(reason.headline()))
                    .child(div().text_color(muted).child(match reason {
                        MovedReason::Missing => {
                            "The raw XML is re-read from the original file, which is no longer at this path."
                        }
                        MovedReason::Changed => {
                            "The file at this path differs in size or modified time from the one read at ingest."
                        }
                    }))
                    .children(expected_lines(expected, recorded).into_iter().map(|line| {
                        div()
                            .font_family(MONO_FAMILY)
                            .text_size(px(12.))
                            .child(line)
                    }))
                    .child(
                        h_flex()
                            .gap(px(8.))
                            .child(
                                Button::new("raw-choose")
                                    .small()
                                    .label("Choose file\u{2026}")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.choose_source(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("raw-verify")
                                    .small()
                                    .label("Verify hash")
                                    .on_click({
                                        let path = expected.clone();
                                        cx.listener(move |this, _, window, cx| {
                                            this.use_file(path.clone(), window, cx);
                                        })
                                    }),
                            ),
                    )
                    .into_any_element()
            }
            RawXml::WrongFile { message } => v_flex()
                .p(px(16.))
                .gap(px(8.))
                .child(div().text_color(cx.theme().danger).child(message.clone()))
                .when_some(detail.provenance.path.as_deref(), |this, path| {
                    this.children(
                        expected_lines(path, detail.provenance.recorded.as_ref())
                            .into_iter()
                            .map(|line| {
                                div()
                                    .font_family(MONO_FAMILY)
                                    .text_size(px(12.))
                                    .child(line)
                            }),
                    )
                })
                .child(
                    Button::new("raw-choose-again")
                        .small()
                        .label("Choose file\u{2026}")
                        .on_click(
                            cx.listener(|this, _, window, cx| this.choose_source(window, cx)),
                        ),
                )
                .into_any_element(),
            RawXml::Failed(message) => div()
                .p(px(16.))
                .text_color(cx.theme().danger)
                .child(format!("Cannot show the raw XML: {message}"))
                .into_any_element(),
        }
    }
}

/// A muted name over its value, with a Copy button.
fn field(name: &'static str, value: String, cx: &mut Context<Shell>) -> impl IntoElement {
    let muted = cx.theme().muted_foreground;
    let copy = value.clone();
    v_flex()
        .gap(px(2.))
        .child(
            h_flex()
                .justify_between()
                .child(div().text_size(px(12.)).text_color(muted).child(name))
                .child(
                    Button::new(SharedString::from(format!("copy-{name}")))
                        .ghost()
                        .xsmall()
                        .label("Copy")
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
                        })),
                ),
        )
        .child(
            div()
                .font_family(MONO_FAMILY)
                .text_size(px(13.))
                .child(if value.is_empty() {
                    "\u{2013}".to_string()
                } else {
                    value
                }),
        )
}

fn fields_view(f: &Fields, cx: &mut Context<Shell>) -> gpui_kit::AnyElement {
    let time = match &f.utc {
        Some(utc) => format!("{utc} UTC"),
        None => "No usable time".to_string(),
    };
    let mut column = v_flex()
        .p(px(12.))
        .gap(px(10.))
        .child(field("Time", time, cx));
    if let Some(local) = &f.local {
        column = column.child(field("Local time", local.clone(), cx));
    }
    column = column.child(field("Raw time", f.raw_time.clone(), cx));
    if let Some(status) = &f.time_status {
        column = column.child(
            div()
                .text_size(px(13.))
                .text_color(cx.theme().warning)
                .child(status.clone()),
        );
    } else {
        column = column.child(
            div()
                .text_size(px(12.))
                .text_color(cx.theme().muted_foreground)
                .child("Source offset 0 (UTC by format)"),
        );
    }
    column
        .child(
            h_flex()
                .gap(px(8.))
                .items_center()
                .child(severity::marker(f.severity, cx))
                .child(div().text_size(px(12.)).child(f.level_word)),
        )
        .child(field(
            "Event ID",
            f.event_id.map(|id| id.to_string()).unwrap_or_default(),
            cx,
        ))
        .child(field("Provider", f.provider.clone(), cx))
        .child(field("Channel", f.channel.clone(), cx))
        .child(field("Computer", f.computer.clone(), cx))
        .child(field("User", f.user.clone(), cx))
        .child(field("Domain", f.domain.clone(), cx))
        .child(field("Message", f.message.clone(), cx))
        .when(!f.flags.is_empty(), |this| {
            this.child(field("Flags", f.flags.join(", "), cx))
        })
        .into_any_element()
}

fn provenance_view(p: &Provenance, cx: &mut Context<Shell>) -> gpui_kit::AnyElement {
    let path = p
        .path
        .as_ref()
        .map_or_else(String::new, |path| path.display().to_string());
    let mut column = v_flex()
        .p(px(12.))
        .gap(px(10.))
        .child(field("Source file", path, cx))
        .child(field("Source index", p.source_ix.to_string(), cx))
        .child(field(
            "Locator",
            locator_text(p.chunk_index, p.event_record_id),
            cx,
        ))
        .child(field("Row", group_thousands(p.row_id as usize), cx));
    if let Some(r) = &p.recorded {
        column = column
            .child(field("Size", size_text(r.size), cx))
            .child(field(
                "Modified (UTC)",
                r.mtime.clone().unwrap_or_default(),
                cx,
            ))
            .child(field("SHA-256", r.sha256.clone(), cx));
    }
    column
        .child(
            div()
                .text_size(px(12.))
                .text_color(cx.theme().muted_foreground)
                .child("Evidence unchanged since ingest: hash, size and modified time were compared again after parsing (ADR-028)."),
        )
        .into_any_element()
}
