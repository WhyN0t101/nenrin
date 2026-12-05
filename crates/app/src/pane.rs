//! The inspector pane and the empty-result message (UI plan sections 4.3 and 5): view code
//! over the plain data in `inspector.rs` and `form.rs`.

use gpui_kit::{
    ClipboardItem, Context, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _,
    component::{
        ActiveTheme as _, Selectable as _, Sizable as _, StyledExt as _,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div, px,
};

use crate::{
    assets::MONO_FAMILY,
    inspector::{Detail, Fields, MovedReason, Provenance, RawXml},
    severity,
    shell::{Shell, Tab, format_bytes, group_thousands},
};

pub const INSPECTOR_WIDTH: f32 = 380.0;

impl Shell {
    /// The right-hand pane: tabs, then the tab's content or the hint.
    pub(crate) fn inspector(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let muted = cx.theme().muted_foreground;
        let body = match self.selected.zip(self.dataset.as_ref()) {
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
                    Tab::Fields => fields_view(&detail.fields, cx),
                    Tab::Provenance => provenance_view(&detail.provenance, cx),
                    Tab::RawXml => self.raw_view(&detail, cx),
                },
            },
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
                    .child(
                        div()
                            .font_family(MONO_FAMILY)
                            .text_size(px(12.))
                            .child(format!("Expected: {}", expected.display())),
                    )
                    .when_some(recorded, |this, r| {
                        this.child(div().font_family(MONO_FAMILY).text_size(px(12.)).child(
                            format!(
                                "Size {} bytes \u{b7} SHA-256 {}",
                                group_thousands(r.size as usize),
                                r.sha256
                            ),
                        ))
                    })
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

use gpui_kit::prelude::FluentBuilder as _;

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
            format!(
                "chunk {}, record {}",
                p.chunk_index,
                group_thousands(p.event_record_id as usize)
            ),
            cx,
        ))
        .child(field("Row", group_thousands(p.row_id as usize), cx));
    if let Some(r) = &p.recorded {
        column = column
            .child(field(
                "Size",
                format!(
                    "{} bytes ({})",
                    group_thousands(r.size as usize),
                    format_bytes(r.size)
                ),
                cx,
            ))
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
