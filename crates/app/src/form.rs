//! The filter bar's values as plain data (UI plan section 4): what the user typed or ticked,
//! its conversion to the core [`Filter`], and the words for the empty-result state.

use nenrin_core::filter::Filter;

use crate::tz::{self, OffsetProvider};

/// The most event ids one range may expand to; a typo like `1-4000000000` must not allocate.
const MAX_ID_RANGE: u32 = 10_000;

/// One control of the filter bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    From,
    To,
    Level,
    EventId,
    Channel,
    Provider,
    Computer,
    User,
}

/// Everything the filter bar holds. `from` and `to` are text in the displayed zone.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FilterForm {
    pub text: String,
    pub from: String,
    pub to: String,
    pub levels: Vec<u8>,
    pub event_ids: String,
    pub channels: Vec<String>,
    pub providers: Vec<String>,
    pub computers: Vec<String>,
    pub users: Vec<String>,
}

/// Why the form does not make a filter yet; each message is shown next to its field.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FormErrors {
    pub from: Option<&'static str>,
    pub to: Option<&'static str>,
    pub event_ids: Option<String>,
}

impl FormErrors {
    /// True when no field is wrong.
    pub fn is_clear(&self) -> bool {
        self.from.is_none() && self.to.is_none() && self.event_ids.is_none()
    }
}

const TIME_HINT: &str = "Use YYYY-MM-DD HH:MM:SS";

/// Parses `4624, 4625 4688` and ranges such as `4720-4726` into event ids.
pub fn parse_event_ids(text: &str) -> Result<Vec<u32>, String> {
    parse_event_ids_capped(text, MAX_ID_RANGE)
}

/// [`parse_event_ids`] with the cap as a parameter, so the cap can be tested on a small value.
fn parse_event_ids_capped(text: &str, max: u32) -> Result<Vec<u32>, String> {
    let mut ids = Vec::new();
    for token in text.split([',', ' ', '\t']).filter(|t| !t.is_empty()) {
        let bad = || format!("\u{201c}{token}\u{201d} is not an event id");
        let (low, high) = match token.split_once('-') {
            Some((low, high)) => (low.parse::<u32>(), high.parse::<u32>()),
            None => (token.parse::<u32>(), token.parse::<u32>()),
        };
        let (low, high) = (low.map_err(|_| bad())?, high.map_err(|_| bad())?);
        if high < low {
            return Err(format!("\u{201c}{token}\u{201d} runs backwards"));
        }
        let count = u64::from(high - low) + 1;
        if ids.len() as u64 + count > u64::from(max) {
            return Err(format!("too many ids (at most {max})"));
        }
        ids.extend(low..=high);
    }
    ids.sort_unstable();
    ids.dedup();
    Ok(ids)
}

impl FilterForm {
    /// True when no control constrains anything.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Converts the form to a core filter, reading the time fields in `zone`.
    /// A wrong field is reported and the filter is not built.
    pub fn to_filter(&self, zone: &dyn OffsetProvider) -> Result<Filter, FormErrors> {
        let mut errors = FormErrors::default();
        let from = parse_end(&self.from, zone, &mut errors.from);
        let to = parse_end(&self.to, zone, &mut errors.to);
        let event_codes = match parse_event_ids(&self.event_ids) {
            Ok(ids) => ids,
            Err(message) => {
                errors.event_ids = Some(message);
                Vec::new()
            }
        };
        if !errors.is_clear() {
            return Err(errors);
        }
        let time_range = match (from, to) {
            (None, None) => None,
            (from, to) => Some((from.unwrap_or(i64::MIN), to.unwrap_or(i64::MAX))),
        };
        Ok(Filter {
            time_range,
            event_codes,
            channels: self.channels.clone(),
            providers: self.providers.clone(),
            hosts: self.computers.clone(),
            users: self.users.clone(),
            levels: self.levels.clone(),
            text: (!self.text.trim().is_empty()).then(|| self.text.clone()),
        })
    }

    /// Removes one control's value.
    pub fn clear(&mut self, kind: Kind) {
        match kind {
            Kind::Text => self.text.clear(),
            Kind::From => self.from.clear(),
            Kind::To => self.to.clear(),
            Kind::Level => self.levels.clear(),
            Kind::EventId => self.event_ids.clear(),
            Kind::Channel => self.channels.clear(),
            Kind::Provider => self.providers.clear(),
            Kind::Computer => self.computers.clear(),
            Kind::User => self.users.clear(),
        }
    }

    /// The set controls with a short description each, in bar order (plan section 4.3).
    pub fn active(&self) -> Vec<(Kind, String)> {
        let mut out = Vec::new();
        let list = |values: &[String]| values.join(", ");
        if !self.text.trim().is_empty() {
            out.push((
                Kind::Text,
                format!("Text \u{201c}{}\u{201d}", self.text.trim()),
            ));
        }
        if !self.from.trim().is_empty() {
            out.push((Kind::From, format!("From {}", self.from.trim())));
        }
        if !self.to.trim().is_empty() {
            out.push((Kind::To, format!("To {}", self.to.trim())));
        }
        if !self.levels.is_empty() {
            let words: Vec<_> = self.levels.iter().map(|l| level_word(*l)).collect();
            out.push((Kind::Level, format!("Level {}", words.join(", "))));
        }
        if !self.event_ids.trim().is_empty() {
            out.push((Kind::EventId, format!("Event ID {}", self.event_ids.trim())));
        }
        for (kind, name, values) in [
            (Kind::Channel, "Channel", &self.channels),
            (Kind::Provider, "Provider", &self.providers),
            (Kind::Computer, "Computer", &self.computers),
            (Kind::User, "User", &self.users),
        ] {
            if !values.is_empty() {
                out.push((kind, format!("{name} {}", list(values))));
            }
        }
        out
    }
}

/// One end of the time range: empty is open, text is parsed, wrong text is flagged.
fn parse_end(
    text: &str,
    zone: &dyn OffsetProvider,
    error: &mut Option<&'static str>,
) -> Option<i64> {
    if text.trim().is_empty() {
        return None;
    }
    let parsed = tz::parse_in_zone(text, zone);
    if parsed.is_none() {
        *error = Some(TIME_HINT);
    }
    parsed
}

/// A From or To text re-read for a zone switch: `text` names the same instant in `to` as it
/// named in `from`. A blank text and a text that does not parse in `from` come back as typed (an
/// invalid field keeps its error mark; nothing is guessed). The flag is false when no text in
/// `to` names that instant: the repeated hour of a clock change, where the later reading cannot
/// be typed. The text is then kept as typed and the caller must rescan, since it now reads as
/// another instant.
pub fn retext_time(
    text: &str,
    from: &dyn OffsetProvider,
    to: &dyn OffsetProvider,
) -> (String, bool) {
    if text.trim().is_empty() {
        return (text.to_string(), true);
    }
    let Some(ns) = tz::parse_in_zone(text, from) else {
        return (text.to_string(), true);
    };
    match crate::strip::instant_text(ns, to) {
        Some(shown) if tz::parse_in_zone(&shown, to) == Some(ns) => (shown, true),
        _ => (text.to_string(), false),
    }
}

/// The table's word for a raw level (plan section 6.4).
pub fn level_word(level: u8) -> &'static str {
    crate::severity::label(crate::severity::of_level(Some(level)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tz::{FixedOffset, Utc};

    /// US Eastern 2024: UTC-5, UTC-4 from 2024-03-10 07:00 UTC to 2024-11-03 06:00 UTC.
    struct Eastern;
    impl OffsetProvider for Eastern {
        fn offset_secs(&self, utc_secs: i64) -> i32 {
            if (1_710_054_000..1_730_613_600).contains(&utc_secs) {
                -4 * 3600
            } else {
                -5 * 3600
            }
        }
    }

    #[test]
    fn a_zone_switch_keeps_the_instants_of_from_and_to() {
        let plus2 = FixedOffset(2 * 3600);
        let utc_form = FilterForm {
            from: "2024-01-01 10:00:00".into(),
            to: "2024-01-01 11:30:15.5".into(),
            ..FilterForm::default()
        };
        let before = utc_form.to_filter(&Utc).expect("valid").time_range;
        assert_eq!(
            retext_time(&utc_form.from, &Utc, &plus2),
            ("2024-01-01 12:00:00".to_string(), true)
        );
        let shown = FilterForm {
            from: retext_time(&utc_form.from, &Utc, &plus2).0,
            to: retext_time(&utc_form.to, &Utc, &plus2).0,
            ..FilterForm::default()
        };
        assert_eq!(shown.to, "2024-01-01 13:30:15.5");
        assert_eq!(shown.to_filter(&plus2).expect("valid").time_range, before);
        let back = FilterForm {
            from: retext_time(&shown.from, &plus2, &Utc).0,
            to: retext_time(&shown.to, &plus2, &Utc).0,
            ..FilterForm::default()
        };
        assert_eq!((back.from, back.to), (utc_form.from, utc_form.to));
    }

    #[test]
    fn a_zone_switch_leaves_blank_and_invalid_fields_as_typed() {
        let plus2 = FixedOffset(2 * 3600);
        assert_eq!(retext_time("", &Utc, &plus2), (String::new(), true));
        assert_eq!(retext_time("  ", &Utc, &plus2), ("  ".to_string(), true));
        assert_eq!(
            retext_time("2024-13-01 00:00:00", &Utc, &plus2),
            ("2024-13-01 00:00:00".to_string(), true)
        );
    }

    #[test]
    fn a_zone_switch_into_a_repeated_hour_keeps_the_text_and_reports_it() {
        // 2024-11-03 06:30:00Z is the second 01:30 in Eastern: no text names it there.
        assert_eq!(
            retext_time("2024-11-03 06:30:00", &Utc, &Eastern),
            ("2024-11-03 06:30:00".to_string(), false)
        );
        // 05:30:00Z is the first 01:30, which parses back to itself.
        assert_eq!(
            retext_time("2024-11-03 05:30:00", &Utc, &Eastern),
            ("2024-11-03 01:30:00".to_string(), true)
        );
    }

    #[test]
    fn event_ids_accept_lists_ranges_and_mixed_separators() {
        // Plan 4.1: `4624, 4625 4688`; a range expands in order without duplicates.
        assert_eq!(
            parse_event_ids("4624, 4625 4688"),
            Ok(vec![4624, 4625, 4688])
        );
        assert_eq!(
            parse_event_ids("4722-4724,4723"),
            Ok(vec![4722, 4723, 4724])
        );
        assert_eq!(parse_event_ids("  "), Ok(vec![]));
    }

    #[test]
    fn a_bad_event_id_token_is_named_in_the_message() {
        let error = parse_event_ids("4624 abc").expect_err("abc is not a number");
        assert!(error.contains("abc"), "{error}");
        assert!(parse_event_ids("5-3").is_err());
        assert!(parse_event_ids("-5").is_err());
    }

    #[test]
    fn a_huge_range_is_refused_before_it_allocates() {
        // Audit 7 N6: a small cap, so a broken check fails by assertion, not by memory.
        assert!(parse_event_ids_capped("1-11", 10).is_err());
        assert_eq!(parse_event_ids_capped("1-10", 10).map(|v| v.len()), Ok(10));
        assert!(
            parse_event_ids_capped("1-5 7-12", 10).is_err(),
            "the cap counts all tokens"
        );
        // The public parse keeps the 10,000 cap.
        assert!(parse_event_ids("1-10001").is_err());
        assert_eq!(parse_event_ids("1-10000").map(|v| v.len()), Ok(10_000));
    }

    #[test]
    fn an_empty_form_is_no_filter() {
        let form = FilterForm::default();
        assert!(form.is_empty());
        assert_eq!(form.to_filter(&Utc), Ok(Filter::default()));
    }

    #[test]
    fn the_form_maps_every_control_to_its_filter_field() {
        let form = FilterForm {
            text: "logon".into(),
            from: "1970-01-01 00:00:01".into(),
            to: "1970-01-01 00:00:02.5".into(),
            levels: vec![1, 2],
            event_ids: "4625".into(),
            channels: vec!["Security".into()],
            providers: vec!["P".into()],
            computers: vec!["WS-014".into()],
            users: vec!["jdoe".into()],
        };
        let filter = form.to_filter(&Utc).expect("valid");
        assert_eq!(filter.text.as_deref(), Some("logon"));
        assert_eq!(filter.time_range, Some((1_000_000_000, 2_500_000_000)));
        assert_eq!(filter.levels, [1, 2]);
        assert_eq!(filter.event_codes, [4625]);
        assert_eq!(filter.channels, ["Security"]);
        assert_eq!(filter.providers, ["P"]);
        assert_eq!(filter.hosts, ["WS-014"]);
        assert_eq!(filter.users, ["jdoe"]);
    }

    #[test]
    fn an_open_end_of_the_range_is_unbounded() {
        let from_only = FilterForm {
            from: "1970-01-01 00:00:01".into(),
            ..FilterForm::default()
        };
        assert_eq!(
            from_only.to_filter(&Utc).expect("valid").time_range,
            Some((1_000_000_000, i64::MAX))
        );
        let to_only = FilterForm {
            to: "1970-01-01 00:00:01".into(),
            ..FilterForm::default()
        };
        assert_eq!(
            to_only.to_filter(&Utc).expect("valid").time_range,
            Some((i64::MIN, 1_000_000_000))
        );
    }

    #[test]
    fn wrong_fields_are_reported_and_no_filter_is_built() {
        let form = FilterForm {
            from: "yesterday".into(),
            to: "2024-01-01 00:00:00".into(),
            event_ids: "x".into(),
            ..FilterForm::default()
        };
        let errors = form.to_filter(&Utc).expect_err("invalid");
        assert_eq!(errors.from, Some("Use YYYY-MM-DD HH:MM:SS"));
        assert_eq!(errors.to, None);
        assert!(errors.event_ids.is_some());
    }

    #[test]
    fn whitespace_text_is_no_text_filter() {
        let form = FilterForm {
            text: "   ".into(),
            ..FilterForm::default()
        };
        assert_eq!(form.to_filter(&Utc).expect("valid").text, None);
    }

    #[test]
    fn active_filters_are_named_in_bar_order_and_clear_one_at_a_time() {
        // Plan 4.3: `Event ID 4625 · Computer WS-014 · From 2026-11-30 08:00:00`.
        let mut form = FilterForm {
            from: "2026-11-30 08:00:00".into(),
            event_ids: "4625".into(),
            computers: vec!["WS-014".into()],
            ..FilterForm::default()
        };
        let names: Vec<_> = form.active().into_iter().map(|(_, n)| n).collect();
        assert_eq!(
            names,
            [
                "From 2026-11-30 08:00:00",
                "Event ID 4625",
                "Computer WS-014"
            ]
        );
        form.clear(Kind::EventId);
        assert_eq!(form.active().len(), 2);
        assert!(form.event_ids.is_empty());
        form.clear(Kind::From);
        form.clear(Kind::Computer);
        assert!(form.is_empty());
    }
}
