//! The Groups tab as plain data (design 5.6): the columns, the labels, and how a click edits
//! the filter form. The view is in `pane.rs`; the counting is core `group_counts`.

use nenrin_core::group::{GroupCounts, GroupKey};

use crate::{
    form::{FilterForm, level_word, parse_event_ids},
    shell::group_thousands,
    tracker::FilterTracker,
};

/// Groups listed before the rest go to "Other".
pub const LIMIT: usize = 50;

/// The Groups tab's counts and which count request is current. A count that was started for
/// an earlier dataset or result is dropped when it arrives (audit 8a F3).
#[derive(Debug, Default)]
pub struct GroupRun {
    pub counts: Option<GroupCounts>,
    pub busy: bool,
    track: FilterTracker,
}

impl GroupRun {
    /// A new count starts; every earlier one is stale from now on.
    pub fn request(&mut self) -> u64 {
        self.busy = true;
        self.track.request()
    }

    /// The count of `generation` finished; false when it is stale and must be dropped.
    pub fn finish(&mut self, generation: u64, counts: GroupCounts) -> bool {
        if !self.track.finish(generation) {
            return false;
        }
        self.counts = Some(counts);
        self.busy = false;
        true
    }

    /// A new dataset: no count of the old one may show or arrive.
    pub fn reset(&mut self) {
        self.track.reset();
        self.counts = None;
        self.busy = false;
    }
}

/// A column the tab can group by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    Level,
    EventId,
    Channel,
    Provider,
    Computer,
    User,
}

impl Column {
    pub const ALL: [Column; 6] = [
        Column::Level,
        Column::EventId,
        Column::Channel,
        Column::Provider,
        Column::Computer,
        Column::User,
    ];

    /// Label of this column's button in the Groups tab chooser.
    pub fn name(self) -> &'static str {
        match self {
            Self::Level => "Level",
            Self::EventId => "Event ID",
            Self::Channel => "Channel",
            Self::Provider => "Provider",
            Self::Computer => "Computer",
            Self::User => "User",
        }
    }

    /// Core group key the tab counts by.
    pub fn key(self) -> GroupKey {
        match self {
            Self::Level => GroupKey::Level,
            Self::EventId => GroupKey::EventId,
            Self::Channel => GroupKey::Channel,
            Self::Provider => GroupKey::Provider,
            Self::Computer => GroupKey::Computer,
            Self::User => GroupKey::User,
        }
    }
}

/// The text of a group row: the EVTX word for a level, the value itself otherwise.
pub fn row_label(column: Column, value: &str) -> String {
    match (column, value.parse::<u8>()) {
        (Column::Level, Ok(level)) => level_word(level).to_string(),
        _ => value.to_string(),
    }
}

/// True when `value` is already one of the values the form filters this column by.
pub fn in_filter(form: &FilterForm, column: Column, value: &str) -> bool {
    match column {
        Column::Level => value
            .parse()
            .is_ok_and(|level: u8| form.levels.contains(&level)),
        Column::EventId => value.parse().is_ok_and(|id: u32| {
            parse_event_ids(&form.event_ids).is_ok_and(|ids| ids.contains(&id))
        }),
        Column::Channel => form.channels.iter().any(|v| v == value),
        Column::Provider => form.providers.iter().any(|v| v == value),
        Column::Computer => form.computers.iter().any(|v| v == value),
        Column::User => form.users.iter().any(|v| v == value),
    }
}

/// The form after a click on group `value`: added when absent (OR within the field), removed
/// when present. An Event ID box that does not parse is left as it is.
pub fn toggled(form: &FilterForm, column: Column, value: &str) -> FilterForm {
    let present = in_filter(form, column, value);
    let mut next = form.clone();
    let flip = |list: &mut Vec<String>| {
        if present {
            list.retain(|v| v != value);
        } else {
            list.push(value.to_string());
        }
    };
    match column {
        Column::Level => {
            let Ok(level) = value.parse::<u8>() else {
                return next;
            };
            if present {
                next.levels.retain(|l| *l != level);
            } else {
                next.levels.push(level);
            }
        }
        Column::EventId => {
            let (Ok(mut ids), Ok(id)) = (parse_event_ids(&form.event_ids), value.parse::<u32>())
            else {
                return next;
            };
            if present {
                ids.retain(|i| *i != id);
            } else {
                ids.push(id);
            }
            next.event_ids = ids
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(", ");
        }
        Column::Channel => flip(&mut next.channels),
        Column::Provider => flip(&mut next.providers),
        Column::Computer => flip(&mut next.computers),
        Column::User => flip(&mut next.users),
    }
    next
}

/// Width of a count bar as a share of the largest group.
pub fn share(count: u64, largest: u64) -> f32 {
    if largest == 0 {
        0.0
    } else {
        count as f32 / largest as f32
    }
}

/// The "Other" line, or `None` when nothing was cut off.
pub fn other_line(other: u64) -> Option<String> {
    (other > 0).then(|| {
        format!(
            "Other: {} events in smaller groups",
            group_thousands(other as usize)
        )
    })
}

/// The "Without a value" line, or `None` when every row has one.
pub fn without_value_line(count: u64) -> Option<String> {
    (count > 0).then(|| {
        format!(
            "Without a value: {} events",
            group_thousands(count as usize)
        )
    })
}

#[cfg(test)]
mod tests {
    fn none() -> GroupCounts {
        GroupCounts {
            groups: Vec::new(),
            other: 0,
            without_value: 0,
        }
    }

    #[test]
    fn a_count_started_before_a_new_dataset_is_dropped_when_it_arrives() {
        // Audit 8a F3: dataset A's count finished after B opened and showed A's numbers.
        let mut run = GroupRun::default();
        let old = run.request();
        run.reset();
        assert!(!run.finish(old, none()));
        assert!(run.counts.is_none());
        assert!(!run.busy, "nothing is counting for the new dataset yet");
    }

    #[test]
    fn the_newest_count_is_kept_and_ends_the_busy_state() {
        let mut run = GroupRun::default();
        let first = run.request();
        let second = run.request();
        assert!(!run.finish(first, none()));
        assert!(run.busy);
        assert!(run.finish(second, none()));
        assert!(run.counts.is_some() && !run.busy);
    }

    use super::*;

    #[test]
    fn a_click_adds_the_value_to_its_control_and_a_second_click_removes_it() {
        let form = FilterForm {
            computers: vec!["WS-014".into()],
            ..FilterForm::default()
        };
        let added = toggled(&form, Column::Computer, "WS-020");
        assert_eq!(added.computers, ["WS-014", "WS-020"]);
        assert!(in_filter(&added, Column::Computer, "WS-020"));
        let removed = toggled(&added, Column::Computer, "WS-020");
        assert_eq!(removed, form);
        // Other controls are untouched.
        assert!(added.users.is_empty() && added.event_ids.is_empty());
    }

    #[test]
    fn level_and_event_id_clicks_write_the_numbers_the_filter_takes() {
        let form = FilterForm::default();
        let with_level = toggled(&form, Column::Level, "2");
        assert_eq!(with_level.levels, [2]);
        let with_ids = toggled(
            &toggled(&form, Column::EventId, "4625"),
            Column::EventId,
            "4624",
        );
        assert_eq!(with_ids.event_ids, "4625, 4624");
        assert!(in_filter(&with_ids, Column::EventId, "4624"));
        let removed = toggled(&with_ids, Column::EventId, "4625");
        assert_eq!(removed.event_ids, "4624");
    }

    #[test]
    fn an_event_id_box_that_does_not_parse_is_not_rewritten() {
        let form = FilterForm {
            event_ids: "46x".into(),
            ..FilterForm::default()
        };
        assert_eq!(toggled(&form, Column::EventId, "4624"), form);
        assert!(!in_filter(&form, Column::EventId, "4624"));
    }

    #[test]
    fn a_range_in_the_event_id_box_counts_its_members_as_in_the_filter() {
        let form = FilterForm {
            event_ids: "4720-4722".into(),
            ..FilterForm::default()
        };
        assert!(in_filter(&form, Column::EventId, "4721"));
        assert_eq!(
            toggled(&form, Column::EventId, "4721").event_ids,
            "4720, 4722"
        );
    }

    #[test]
    fn group_level_words_equal_the_table_words_for_every_level() {
        // Plan section 6.4; level 0 reads Information as in the table; 9 is out of range.
        let expected = [
            (0_u8, "Information"),
            (1, "Critical"),
            (2, "Error"),
            (3, "Warning"),
            (4, "Information"),
            (5, "Verbose"),
            (9, "Unknown"),
        ];
        for (level, word) in expected {
            assert_eq!(row_label(Column::Level, &level.to_string()), word);
            let marker = crate::severity::label(crate::severity::of_level(Some(level)));
            assert_eq!(marker, word, "pane marker for level {level}");
        }
    }

    #[test]
    fn levels_show_their_words_and_other_columns_their_values() {
        assert_eq!(row_label(Column::Level, "2"), "Error");
        assert_eq!(row_label(Column::EventId, "4624"), "4624");
        assert_eq!(row_label(Column::User, "SYSTEM"), "SYSTEM");
    }

    #[test]
    fn the_extra_lines_appear_only_when_there_is_something_to_say() {
        assert_eq!(other_line(0), None);
        assert_eq!(
            other_line(1_204).as_deref(),
            Some("Other: 1,204 events in smaller groups")
        );
        assert_eq!(without_value_line(0), None);
        assert_eq!(
            without_value_line(3).as_deref(),
            Some("Without a value: 3 events")
        );
        assert_eq!(share(50, 200), 0.25);
        assert_eq!(share(5, 0), 0.0);
    }
}
