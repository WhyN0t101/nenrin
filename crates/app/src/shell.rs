//! The window shell (UI plan sections 2 and 7): title bar, body, status bar.
//! The body is the empty state until a file is open; the synthetic table stands in for data
//! until slice U2.

use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _, Window,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _, TitleBar,
        button::{Button, ButtonVariants as _},
        h_flex,
        status_bar::StatusBar,
        table::TableState,
        theme::Theme,
        v_flex,
    },
    div, img, px,
};

use crate::table::{ROW_HEIGHT, Timeline, TimelineDelegate};

const STATUS_BAR_HEIGHT: f32 = 26.0;

enum Body {
    Empty,
    Table(Entity<Timeline>),
}

pub struct Shell {
    body: Body,
}

impl Shell {
    pub fn empty() -> Self {
        Self { body: Body::Empty }
    }

    pub fn with_table(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            body: Body::Table(cx.new(|cx| Timeline::new(window, cx))),
        }
    }

    pub fn table(&self, cx: &gpui_kit::App) -> Option<Entity<TableState<TimelineDelegate>>> {
        match &self.body {
            Body::Table(timeline) => Some(timeline.read(cx).table().clone()),
            Body::Empty => None,
        }
    }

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
                        .child(div().font_semibold().child("Nenrin")),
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
                    .child("Ctrl+O, or File > Open. Several files can be merged."),
            )
            // Opening files arrives with slice U2.
            .child(
                Button::new("open-file")
                    .label("Open file\u{2026}")
                    .disabled(true),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(muted)
                    .child("v0.1 development build, not for casework"),
            )
    }

    fn status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let counts = match &self.body {
            Body::Empty => "No file open".to_string(),
            Body::Table(_) => {
                let total = group_thousands(crate::rows::ROW_COUNT);
                format!("{total} of {total} (synthetic rows)")
            }
        };
        StatusBar::new()
            .h(px(STATUS_BAR_HEIGHT))
            .text_size(px(12.))
            .text_color(cx.theme().muted_foreground)
            .left(format!(
                "{counts} \u{b7} filter \u{2013} \u{b7} memory \u{2013} \u{b7} UTC"
            ))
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

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match &self.body {
            Body::Empty => self.empty_state(cx).into_any_element(),
            Body::Table(timeline) => div().size_full().child(timeline.clone()).into_any_element(),
        };
        v_flex()
            .size_full()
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
    use super::group_thousands;

    #[test]
    fn thousands_are_grouped() {
        assert_eq!(group_thousands(0), "0");
        assert_eq!(group_thousands(999), "999");
        assert_eq!(group_thousands(1000), "1,000");
        assert_eq!(group_thousands(4_218_771), "4,218,771");
        assert_eq!(group_thousands(5_000_000), "5,000,000");
    }
}
