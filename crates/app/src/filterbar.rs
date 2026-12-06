//! The two filter rows (UI plan section 4): message search, time range, level, event id,
//! channel, provider, computer, user, and Clear all. The bar keeps a [`FilterForm`] and tells
//! its owner when it changed; running the filter is the owner's job.

use gpui_kit::{
    AppContext as _, Context, Entity, EventEmitter, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window,
    base::input::InputEvent,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        combobox::{Combobox, ComboboxEvent, ComboboxState},
        h_flex,
        input::{Input, InputState},
        searchable_list::{SearchableListItem, SearchableVec},
        v_flex,
    },
    div, px,
};
use nenrin_core::store::Store;

use crate::{
    form::{FilterForm, FormErrors, Kind, level_word, retext_time},
    theme::{Palette, color},
    tz::{self, ZoneMode},
};

const SEARCH_ROW_HEIGHT: f32 = 40.0;
const FACET_ROW_HEIGHT: f32 = 36.0;
const TIME_FIELD_WIDTH: f32 = 190.0;
const UNDERLINE: f32 = 2.0;

/// One pick-list entry: the filter value and the text shown, with its row count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facet {
    pub value: String,
    pub label: SharedString,
}

impl SearchableListItem for Facet {
    type Value = String;

    fn title(&self) -> SharedString {
        self.label.clone()
    }

    fn value(&self) -> &String {
        &self.value
    }
}

type Picker = Entity<ComboboxState<SearchableVec<Facet>>>;

/// What the bar tells its owner.
#[derive(Debug, PartialEq, Eq)]
pub enum FilterBarEvent {
    /// The form changed. `debounce` is set for typing, which waits 150 ms (plan 4.2).
    Changed { debounce: bool },
}

/// The filter rows as a view.
pub struct FilterBar {
    form: FilterForm,
    errors: FormErrors,
    zone: ZoneMode,
    search: Entity<InputState>,
    from: Entity<InputState>,
    to: Entity<InputState>,
    event_ids: Entity<InputState>,
    level: Picker,
    channel: Picker,
    provider: Picker,
    computer: Picker,
    user: Picker,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<FilterBarEvent> for FilterBar {}

/// The event a programmatic replacement of the form (clear, brush, pivot, group click) owes
/// its owner: the controls' own change events find the form already aligned and say nothing,
/// so the replacement has to announce itself (audit 8a F2).
fn replacement_event(form: &FilterForm, next: &FilterForm) -> Option<FilterBarEvent> {
    (form != next).then_some(FilterBarEvent::Changed { debounce: false })
}

/// `Name  (1,234)` for a pick list, most rows first as the store returns them.
pub fn facets(counts: Vec<(&str, u64)>) -> Vec<Facet> {
    counts
        .into_iter()
        .filter(|(name, _)| !name.is_empty())
        .map(|(name, count)| Facet {
            value: name.to_string(),
            label: format!(
                "{name}  ({})",
                crate::shell::group_thousands(count as usize)
            )
            .into(),
        })
        .collect()
}

fn level_facets() -> Vec<Facet> {
    [1_u8, 2, 3, 4, 5, 0]
        .into_iter()
        .map(|level| Facet {
            value: level.to_string(),
            label: match level {
                // Two items would otherwise both read "Information".
                0 => "Information (LogAlways)".into(),
                _ => level_word(level).into(),
            },
        })
        .collect()
}

/// The underline colour of a field: the error border wins over the filled underline.
fn field_line(palette: &Palette, filled: bool, error: bool) -> Option<u32> {
    if error {
        Some(palette.error_border)
    } else if filled {
        Some(palette.field_underline)
    } else {
        None
    }
}

impl FilterBar {
    /// Builds the controls; pick lists stay empty until [`FilterBar::set_store`].
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let text = |placeholder: &'static str, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
        };
        let search = text("Search message text", window, cx);
        let from = text("From (UTC)", window, cx);
        let to = text("To (UTC)", window, cx);
        let event_ids = text("Event ID  4624, 4625", window, cx);
        let picker = |items: Vec<Facet>, window: &mut Window, cx: &mut Context<Self>| -> Picker {
            cx.new(|cx| {
                ComboboxState::new(SearchableVec::new(items), vec![], window, cx)
                    .multiple(true)
                    .searchable(true)
            })
        };
        let level = picker(level_facets(), window, cx);
        let channel = picker(Vec::new(), window, cx);
        let provider = picker(Vec::new(), window, cx);
        let computer = picker(Vec::new(), window, cx);
        let user = picker(Vec::new(), window, cx);
        let mut bar = Self {
            form: FilterForm::default(),
            errors: FormErrors::default(),
            zone: ZoneMode::Utc,
            search,
            from,
            to,
            event_ids,
            level,
            channel,
            provider,
            computer,
            user,
            _subscriptions: Vec::new(),
        };
        bar.subscribe(window, cx);
        bar
    }

    fn subscribe(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for input in [&self.search, &self.from, &self.to, &self.event_ids] {
            let sub = cx.subscribe_in(input, window, |this, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    this.read_inputs(cx);
                }
            });
            self._subscriptions.push(sub);
        }
        for (kind, picker) in self.pickers() {
            let sub = cx.subscribe_in(
                &picker,
                window,
                move |this, _, event: &ComboboxEvent<SearchableVec<Facet>>, _, cx| {
                    if let ComboboxEvent::Change(values) = event {
                        this.set_picked(kind, values.clone(), cx);
                    }
                },
            );
            self._subscriptions.push(sub);
        }
    }

    fn pickers(&self) -> [(Kind, Picker); 5] {
        [
            (Kind::Level, self.level.clone()),
            (Kind::Channel, self.channel.clone()),
            (Kind::Provider, self.provider.clone()),
            (Kind::Computer, self.computer.clone()),
            (Kind::User, self.user.clone()),
        ]
    }

    /// Copies the typed text into the form; typing waits for the debounce.
    fn read_inputs(&mut self, cx: &mut Context<Self>) {
        let mut next = self.form.clone();
        next.text = self.search.read(cx).value().to_string();
        next.from = self.from.read(cx).value().to_string();
        next.to = self.to.read(cx).value().to_string();
        next.event_ids = self.event_ids.read(cx).value().to_string();
        self.apply(next, true, cx);
    }

    fn set_picked(&mut self, kind: Kind, values: Vec<String>, cx: &mut Context<Self>) {
        let mut next = self.form.clone();
        match kind {
            Kind::Level => next.levels = values.iter().filter_map(|v| v.parse().ok()).collect(),
            Kind::Channel => next.channels = values,
            Kind::Provider => next.providers = values,
            Kind::Computer => next.computers = values,
            Kind::User => next.users = values,
            Kind::Text | Kind::From | Kind::To | Kind::EventId => return,
        }
        self.apply(next, false, cx);
    }

    /// Stores `next` and emits only when something changed.
    fn apply(&mut self, next: FilterForm, debounce: bool, cx: &mut Context<Self>) {
        if next == self.form {
            return;
        }
        self.form = next;
        cx.emit(FilterBarEvent::Changed { debounce });
        cx.notify();
    }

    /// The current form.
    pub fn form(&self) -> &FilterForm {
        &self.form
    }

    /// Shows which fields are wrong; the owner calls this after converting the form.
    pub fn set_errors(&mut self, errors: FormErrors, cx: &mut Context<Self>) {
        if errors != self.errors {
            self.errors = errors;
            cx.notify();
        }
    }

    /// Fills the pick lists from a store (counts come from the interners, no scan).
    pub fn set_store(&mut self, store: &Store, window: &mut Window, cx: &mut Context<Self>) {
        let lists = [
            (&self.channel, facets(store.channel_counts())),
            (&self.provider, facets(store.provider_counts())),
            (&self.computer, facets(store.host_counts())),
            (&self.user, facets(store.user_counts())),
        ];
        for (picker, items) in lists {
            picker.update(cx, |state, cx| {
                state.set_items(SearchableVec::new(items), window, cx);
            });
        }
    }

    /// Switches the zone the time fields are read in.
    pub fn set_zone(&mut self, zone: ZoneMode, window: &mut Window, cx: &mut Context<Self>) {
        if zone == self.zone {
            return;
        }
        let old = tz::provider(self.zone);
        self.zone = zone;
        let (from, to) = (
            format!("From ({})", zone.label()),
            format!("To ({})", zone.label()),
        );
        for (input, text) in [(&self.from, from), (&self.to, to)] {
            input.update(cx, |state, cx| state.set_placeholder(text, window, cx));
        }
        // The typed times keep their instants: the text is rewritten for the new zone, so the
        // scan selects what it selected before (N3: nothing to rescan). A text the new zone
        // cannot name (repeated hour) stays as typed and the rescan reads it in the new zone.
        let (from_text, from_exact) = retext_time(&self.form.from, old, tz::provider(zone));
        let (to_text, to_exact) = retext_time(&self.form.to, old, tz::provider(zone));
        let (old_from, old_to) = (self.form.from.clone(), self.form.to.clone());
        self.form.from = from_text.clone();
        self.form.to = to_text.clone();
        for (input, text, old_text) in [
            (&self.from, from_text, old_from),
            (&self.to, to_text, old_to),
        ] {
            if text != old_text {
                input.update(cx, |state, cx| state.set_value(text, window, cx));
            }
        }
        if !(from_exact && to_exact) {
            cx.emit(FilterBarEvent::Changed { debounce: false });
        }
        cx.notify();
    }

    /// Removes one control's value and runs the filter.
    pub fn clear(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<Self>) {
        let mut next = self.form.clone();
        next.clear(kind);
        self.set_form(next, window, cx);
    }

    /// Replaces the whole form (a brush, a pivot or a group click) and runs the filter. The
    /// controls show `next` at once, so nothing is applied that the user cannot see.
    pub fn set_form(&mut self, next: FilterForm, window: &mut Window, cx: &mut Context<Self>) {
        let Some(event) = replacement_event(&self.form, &next) else {
            return;
        };
        self.reset_controls(&next, window, cx);
        cx.emit(event);
        cx.notify();
    }

    /// Removes every value.
    pub fn clear_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_form(FilterForm::default(), window, cx);
    }

    /// Moves the controls to `next`. Called with the form already equal to what the controls
    /// will report, so their change events find nothing new to emit.
    fn reset_controls(&mut self, next: &FilterForm, window: &mut Window, cx: &mut Context<Self>) {
        let texts = [
            (&self.search, next.text.as_str()),
            (&self.from, next.from.as_str()),
            (&self.to, next.to.as_str()),
            (&self.event_ids, next.event_ids.as_str()),
        ];
        for (input, text) in texts {
            if input.read(cx).value().as_ref() != text {
                input.update(cx, |state, cx| {
                    state.set_value(text.to_string(), window, cx)
                });
            }
        }
        for (kind, picker) in self.pickers() {
            let wanted: Vec<String> = match kind {
                Kind::Level => next.levels.iter().map(u8::to_string).collect(),
                Kind::Channel => next.channels.clone(),
                Kind::Provider => next.providers.clone(),
                Kind::Computer => next.computers.clone(),
                _ => next.users.clone(),
            };
            if picker.read(cx).selected_values() == wanted {
                continue;
            }
            if wanted.is_empty() {
                picker.update(cx, |state, cx| state.clear_selection(cx));
            } else {
                picker.update(cx, |state, cx| {
                    state.set_selected_values(&wanted, window, cx)
                });
            }
        }
        // The pickers' change events read the form as it was; align it first.
        self.form = next.clone();
    }

    /// A control with the amber underline when it holds a value (plan 4.1).
    fn marked(
        &self,
        filled: bool,
        error: bool,
        cx: &Context<Self>,
        control: impl IntoElement,
    ) -> gpui_kit::Div {
        let palette = Palette::for_mode(cx.theme().is_dark());
        let line = field_line(palette, filled, error).map_or(cx.theme().transparent, color);
        div()
            .border_b(px(UNDERLINE))
            .border_color(line)
            .child(control)
    }

    fn error_line(&self, message: Option<&str>, cx: &Context<Self>) -> Option<gpui_kit::Div> {
        message.map(|text| {
            div()
                .text_size(px(12.))
                .text_color(cx.theme().danger)
                .child(text.to_string())
        })
    }
}

impl Render for FilterBar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let form = &self.form;
        let any = !form.is_empty();
        let count = |n: usize, name: &str| {
            if n == 0 {
                name.to_string()
            } else {
                format!("{name} ({n})")
            }
        };
        let combo = |picker: &Picker, name: String, width: f32| {
            div().w(px(width)).child(
                Combobox::new(picker)
                    .placeholder(name)
                    .search_placeholder("Search")
                    .cleanable(true),
            )
        };
        let search_row = h_flex()
            .h(px(SEARCH_ROW_HEIGHT))
            .px(px(12.))
            .gap(px(8.))
            .items_center()
            .child(div().flex_1().min_w(px(200.)).child(self.marked(
                !form.text.trim().is_empty(),
                false,
                cx,
                Input::new(&self.search).cleanable(true),
            )))
            .child(div().w(px(TIME_FIELD_WIDTH)).child(self.marked(
                !form.from.trim().is_empty(),
                self.errors.from.is_some(),
                cx,
                Input::new(&self.from),
            )))
            .child(div().w(px(TIME_FIELD_WIDTH)).child(self.marked(
                !form.to.trim().is_empty(),
                self.errors.to.is_some(),
                cx,
                Input::new(&self.to),
            )))
            .child(
                Button::new("clear-all")
                    .ghost()
                    .small()
                    .label("Clear all")
                    .disabled(!any)
                    .on_click(cx.listener(|this, _, window, cx| this.clear_all(window, cx))),
            );
        let facet_row = h_flex()
            .h(px(FACET_ROW_HEIGHT))
            .px(px(12.))
            .gap(px(8.))
            .items_center()
            .child(self.marked(
                !form.levels.is_empty(),
                false,
                cx,
                combo(&self.level, count(form.levels.len(), "Level"), 150.),
            ))
            .child(self.marked(
                !form.event_ids.trim().is_empty(),
                self.errors.event_ids.is_some(),
                cx,
                div().w(px(150.)).child(Input::new(&self.event_ids)),
            ))
            .child(self.marked(
                !form.channels.is_empty(),
                false,
                cx,
                combo(&self.channel, count(form.channels.len(), "Channel"), 190.),
            ))
            .child(self.marked(
                !form.providers.is_empty(),
                false,
                cx,
                combo(
                    &self.provider,
                    count(form.providers.len(), "Provider"),
                    220.,
                ),
            ))
            .child(self.marked(
                !form.computers.is_empty(),
                false,
                cx,
                combo(
                    &self.computer,
                    count(form.computers.len(), "Computer"),
                    180.,
                ),
            ))
            .child(self.marked(
                !form.users.is_empty(),
                false,
                cx,
                combo(&self.user, count(form.users.len(), "User"), 180.),
            ));
        let mut bar = v_flex()
            .bg(cx.theme().title_bar)
            .child(search_row)
            .child(facet_row);
        let messages = [
            self.error_line(self.errors.from, cx),
            self.error_line(self.errors.to, cx),
            self.error_line(self.errors.event_ids.as_deref(), cx),
        ];
        for line in messages.into_iter().flatten() {
            bar = bar.child(div().px(px(12.)).child(line));
        }
        bar
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{DARK, LIGHT};

    #[test]
    fn a_field_line_uses_the_palette_tokens_and_errors_win() {
        // Audit 7 F9: the tokens, not the AMBER constant, so the light theme follows.
        assert_eq!(field_line(&LIGHT, true, false), Some(LIGHT.field_underline));
        assert_ne!(LIGHT.field_underline, DARK.field_underline);
        assert_eq!(field_line(&DARK, true, true), Some(DARK.error_border));
        assert_eq!(field_line(&DARK, false, true), Some(DARK.error_border));
        assert_eq!(field_line(&DARK, false, false), None);
    }

    #[test]
    fn clearing_a_filled_form_owes_the_owner_a_changed_event() {
        // Audit 8a F2: "Clear all" emptied the controls and the table kept the old filter.
        let filled = FilterForm {
            text: "logon".into(),
            channels: vec!["Security".into()],
            ..FilterForm::default()
        };
        let mut one = filled.clone();
        one.clear(Kind::Text);
        let changed = Some(FilterBarEvent::Changed { debounce: false });
        assert_eq!(replacement_event(&filled, &FilterForm::default()), changed);
        assert_eq!(replacement_event(&filled, &one), changed);
    }

    #[test]
    fn an_unchanged_form_emits_nothing() {
        let form = FilterForm {
            text: "logon".into(),
            ..FilterForm::default()
        };
        assert_eq!(replacement_event(&form, &form.clone()), None);
        assert_eq!(
            replacement_event(&FilterForm::default(), &FilterForm::default()),
            None
        );
    }
}
