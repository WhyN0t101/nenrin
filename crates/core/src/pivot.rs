//! Filters that pivot from one row to related rows by exact equality of stored fields.

use crate::filter::Filter;
use crate::store::RowView;

/// Half-width of [`Pivot::TimeWindow`]: 5 minutes.
pub const WINDOW_NS: i64 = 5 * 60 * 1_000_000_000;

/// What the pivoted rows share with the source row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pivot {
    SameComputer,
    SameUser,
    /// Same provider and same event id.
    SameProviderAndEvent,
    /// Within [`WINDOW_NS`] either side of the row time, bounds included.
    TimeWindow,
}

/// Why no filter could be built; the app shows it in words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PivotError {
    /// Status unknown or out of range, or the window would leave the `i64` range.
    #[error("the row has no usable time")]
    NoTime,
    /// The row holds no value for the field the pivot needs.
    #[error("the row has no value for this field")]
    NoValue,
}

/// The filter that selects rows equal to `row` in the field(s) of `pivot`, and nothing else.
pub fn pivot_filter(row: &RowView<'_>, pivot: Pivot) -> Result<Filter, PivotError> {
    let text = |v: Option<&str>| v.map(str::to_string).ok_or(PivotError::NoValue);
    let mut filter = Filter::default();
    match pivot {
        Pivot::SameComputer => filter.hosts = vec![text(row.host())?],
        Pivot::SameUser => filter.users = vec![text(row.user())?],
        Pivot::SameProviderAndEvent => {
            filter.providers = vec![text(row.provider())?];
            filter.event_codes = vec![row.event_code().ok_or(PivotError::NoValue)?];
        }
        Pivot::TimeWindow => {
            if !row.ts_status().has_instant() {
                return Err(PivotError::NoTime);
            }
            let t = row.ts_utc_ns();
            let from = t.checked_sub(WINDOW_NS).ok_or(PivotError::NoTime)?;
            let to = t.checked_add(WINDOW_NS).ok_or(PivotError::NoTime)?;
            filter.time_range = Some((from, to));
        }
    }
    Ok(filter)
}
