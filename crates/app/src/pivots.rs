//! Inspector pivots (design 5.5): the four "Find related" actions for one row, each built by
//! core `pivot_filter` from stored fields only, and how a pivot rewrites the filter form.

use nenrin_core::{
    filter::Filter,
    pivot::{Pivot, PivotError, pivot_filter},
    time::TsStatus,
};

use crate::{
    data::Dataset,
    form::FilterForm,
    strip::{is_ambiguous, range_texts},
    tz::{self, OffsetProvider},
};

/// One button: its text, and the filter it applies or the reason it cannot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PivotOption {
    pub pivot: Pivot,
    pub title: &'static str,
    /// The row's value shown in the button, empty when there is none.
    pub value: String,
    pub outcome: Result<Filter, String>,
}

const REPEATED_HOUR: &str = "Repeated local hour: switch to UTC for this pivot.";

/// The four options for store row `id` of `data`, `None` when the id is not in the store.
pub fn options(data: &Dataset, id: u32) -> Option<[PivotOption; 4]> {
    options_in(data, id, tz::provider(data.zone()))
}

/// [`options`] with the display zone given, so tests can use a zone with a clock change.
fn options_in(data: &Dataset, id: u32, zone: &dyn OffsetProvider) -> Option<[PivotOption; 4]> {
    let row = data.loaded.store.row(id)?;
    let status = row.ts_status();
    let make = |pivot, title, value: String, missing: &str| PivotOption {
        pivot,
        title,
        value,
        outcome: pivot_filter(&row, pivot).map_err(|error| match error {
            PivotError::NoTime => no_time_reason(status),
            PivotError::NoValue => missing.to_string(),
        }),
    };
    let text = |v: Option<&str>| v.unwrap_or_default().to_string();
    let provider_event = match (row.provider(), row.event_code()) {
        (Some(p), Some(e)) => format!("{p} \u{b7} {e}"),
        _ => String::new(),
    };
    let window_range = pivot_filter(&row, Pivot::TimeWindow)
        .ok()
        .and_then(|f| f.time_range);
    let window = window_range
        .and_then(|range| range_texts(range, zone))
        .map(|(from, to)| window_text(&from, &to))
        .unwrap_or_default();
    let mut time = make(Pivot::TimeWindow, "Within 5 minutes", window, "");
    // F5: From and To text cannot name the second reading of a repeated local hour.
    if window_range.is_some_and(|range| is_ambiguous(range, zone)) {
        time.outcome = Err(REPEATED_HOUR.to_string());
    }
    Some([
        make(
            Pivot::SameComputer,
            "Same computer",
            text(row.host()),
            "This event has no computer.",
        ),
        make(
            Pivot::SameUser,
            "Same user",
            text(row.user()),
            "This event has no user.",
        ),
        make(
            Pivot::SameProviderAndEvent,
            "Same provider and event ID",
            provider_event,
            "This event has no provider or no event ID.",
        ),
        time,
    ])
}

/// `2024-03-10 08:00:12 to 08:10:12`: the date once when both ends share it.
fn window_text(from: &str, to: &str) -> String {
    match (from.split_once(' '), to.split_once(' ')) {
        (Some((a, _)), Some((b, clock))) if a == b => format!("{from} to {clock}"),
        _ => format!("{from} to {to}"),
    }
}

fn no_time_reason(status: TsStatus) -> String {
    let why = match status {
        TsStatus::Unknown => "unknown time",
        TsStatus::OutOfRange => "out of range",
        _ => "too close to the limit of the time range",
    };
    format!("This event has no usable time ({why}).")
}

/// The form after `pivot` with its `filter`: the fields the pivot names are replaced, every
/// other control stays (design 4.5). `None` when the time cannot be written as text.
pub fn applied(
    form: &FilterForm,
    pivot: Pivot,
    filter: &Filter,
    zone: &dyn OffsetProvider,
) -> Option<FilterForm> {
    let mut next = form.clone();
    match pivot {
        Pivot::SameComputer => next.computers = filter.hosts.clone(),
        Pivot::SameUser => next.users = filter.users.clone(),
        Pivot::SameProviderAndEvent => {
            next.providers = filter.providers.clone();
            next.event_ids = filter
                .event_codes
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(", ");
        }
        Pivot::TimeWindow => {
            let (from, to) = range_texts(filter.time_range?, zone)?;
            next.from = from;
            next.to = to;
        }
    }
    Some(next)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::test_dataset;

    const SEC: i64 = 1_000_000_000;

    fn dataset() -> Dataset {
        test_dataset(&[
            (1_710_054_000 * SEC, TsStatus::Ok),
            (0, TsStatus::Unknown),
            (0, TsStatus::OutOfRange),
        ])
    }

    #[test]
    fn a_row_with_a_time_offers_four_pivots_with_their_values() {
        let data = dataset();
        let options = options(&data, 0).expect("row");
        let values: Vec<_> = options.iter().map(|o| o.value.as_str()).collect();
        assert_eq!(
            values,
            [
                "H",
                "jdoe",
                "P \u{b7} 4624",
                "2024-03-10 06:55:00 to 07:05:00"
            ]
        );
        assert!(options.iter().all(|o| o.outcome.is_ok()));
    }

    #[test]
    fn a_row_without_a_usable_time_disables_only_the_time_pivot_and_says_why() {
        let data = dataset();
        let unknown = options(&data, 1).expect("row");
        assert_eq!(
            unknown[3].outcome,
            Err("This event has no usable time (unknown time).".to_string())
        );
        assert!(unknown[..3].iter().all(|o| o.outcome.is_ok()));
        let out = options(&data, 2).expect("row");
        assert_eq!(
            out[3].outcome,
            Err("This event has no usable time (out of range).".to_string())
        );
        assert_eq!(unknown[3].value, "");
    }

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
    fn the_time_pivot_is_disabled_in_the_repeated_local_hour_only() {
        // 2024-11-03: 05:30 UTC is the first 01:30 Eastern, 06:30 UTC the second; noon is plain.
        let data = test_dataset(&[
            (1_730_615_400 * SEC, TsStatus::Ok),
            (1_730_611_800 * SEC, TsStatus::Ok),
            (1_730_646_000 * SEC, TsStatus::Ok),
        ]);
        let second = options_in(&data, 0, &Eastern).expect("row");
        assert_eq!(
            second[3].outcome,
            Err("Repeated local hour: switch to UTC for this pivot.".to_string())
        );
        assert!(second[..3].iter().all(|o| o.outcome.is_ok()));
        let utc = options_in(&data, 0, &crate::tz::Utc).expect("row");
        assert!(utc[3].outcome.is_ok());
        let first = options_in(&data, 1, &Eastern).expect("row");
        assert!(first[3].outcome.is_ok());
        let noon = options_in(&data, 2, &Eastern).expect("row");
        assert!(noon[3].outcome.is_ok());
    }

    #[test]
    fn a_row_outside_the_store_has_no_options() {
        assert!(options(&dataset(), 99).is_none());
    }

    #[test]
    fn the_time_pivot_writes_the_fields_in_the_displayed_zone() {
        // 06:55 to 07:05 UTC on 2024-03-10 is 01:55 EST to 03:05 EDT: the clocks jump at 07:00.
        struct Eastern;
        impl OffsetProvider for Eastern {
            fn offset_secs(&self, utc_secs: i64) -> i32 {
                if utc_secs >= 1_710_054_000 {
                    -4 * 3600
                } else {
                    -5 * 3600
                }
            }
        }
        let data = dataset();
        let time = &options(&data, 0).expect("row")[3];
        let form = applied(
            &FilterForm::default(),
            time.pivot,
            time.outcome.as_ref().expect("ok"),
            &Eastern,
        )
        .expect("form");
        assert_eq!(
            (form.from.as_str(), form.to.as_str()),
            ("2024-03-10 01:55:00", "2024-03-10 03:05:00")
        );
    }

    #[test]
    fn a_pivot_replaces_only_the_fields_it_names() {
        let form = FilterForm {
            text: "logon".into(),
            computers: vec!["OLD".into()],
            users: vec!["keep".into()],
            event_ids: "1".into(),
            ..FilterForm::default()
        };
        let data = dataset();
        let pick = |i: usize| {
            let o = &options(&data, 0).expect("row")[i];
            applied(
                &form,
                o.pivot,
                o.outcome.as_ref().expect("ok"),
                &crate::tz::Utc,
            )
            .expect("form")
        };
        let computer = pick(0);
        assert_eq!(computer.computers, ["H"]);
        assert_eq!((&computer.users, &computer.text), (&form.users, &form.text));
        let user = pick(1);
        assert_eq!(
            (&user.users[..], &user.computers),
            (&["jdoe".to_string()][..], &form.computers)
        );
        let event = pick(2);
        assert_eq!(
            (event.providers, event.event_ids.as_str()),
            (vec!["P".to_string()], "4624")
        );
        let time = pick(3);
        assert_eq!(
            (time.from.as_str(), time.to.as_str()),
            ("2024-03-10 06:55:00", "2024-03-10 07:05:00")
        );
        assert_eq!(time.computers, form.computers);
    }
}
