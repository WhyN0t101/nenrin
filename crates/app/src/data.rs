//! A loaded set of EVTX files as the table sees it: the core store, its full-result order,
//! and the text of one row. The synthetic rows of the spike stay in `rows.rs`.

use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use nenrin_core::{
    filter::{Filter, FilterResult, SortDir},
    histogram::Histogram,
    load::Loaded,
    model::{Severity, SourceStatus},
    store::RowView,
    time::{NS_PER_TICK, TsStatus},
};

use crate::{
    rows::{Row, format_utc},
    strip,
    tz::{self, OffsetProvider, ZoneMode},
};

/// Shown in the Time column when the store holds no usable instant for the row (plan 3.2).
pub const UNKNOWN_TIME: &str = "unknown time";

/// Shown when the record held a time that does not fit the store's range (ADR-027).
pub const OUT_OF_RANGE_TIME: &str = "out of range";

const NANOS_PER_SEC: i64 = 1_000_000_000;

/// A loaded store, one filter result over it, and the zone its times are shown in.
/// Filtering or switching the zone builds a new `Dataset` that shares the store.
pub struct Dataset {
    pub loaded: Arc<Loaded>,
    pub paths: Vec<PathBuf>,
    result: Arc<FilterResult>,
    /// The filter that made `result`; export and its manifest repeat it exactly.
    filter: Filter,
    zone: ZoneMode,
    /// True for newest first. The table owns the order and writes it here when it flips, so
    /// the dataset stays shared and the view can be reproduced from it alone.
    descending: AtomicBool,
    /// The strip's histogram when the first scan made it together with `result`; the shell
    /// takes it so a load needs no second scan (audit 8a F1).
    first_histogram: Option<Arc<Histogram>>,
}

impl std::fmt::Debug for Dataset {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Dataset")
            .field("rows", &self.total())
            .field("paths", &self.paths)
            .finish_non_exhaustive()
    }
}

impl Dataset {
    /// The default (unfiltered) result over `loaded`, with the paths for the title bar.
    pub fn new(loaded: Loaded, paths: Vec<PathBuf>, result: FilterResult) -> Self {
        Self {
            loaded: Arc::new(loaded),
            paths,
            result: Arc::new(result),
            filter: Filter::default(),
            zone: ZoneMode::Utc,
            descending: AtomicBool::new(false),
            first_histogram: None,
        }
    }

    /// The first view of a store: the default result and the strip histogram from one scan,
    /// so nothing scans again after the load and only one result is alive. `None` when
    /// `cancel` was set.
    pub fn first(loaded: Loaded, paths: Vec<PathBuf>, cancel: &AtomicBool) -> Option<Self> {
        let (result, histogram) =
            loaded
                .store
                .filter_with_histogram(&Filter::default(), strip::BUCKETS, cancel)?;
        let mut data = Self::new(loaded, paths, result);
        data.first_histogram = Some(Arc::new(histogram));
        Some(data)
    }

    /// The histogram of the first scan, if this dataset came from [`Dataset::first`].
    pub fn first_histogram(&self) -> Option<Arc<Histogram>> {
        self.first_histogram.clone()
    }

    /// The same store under another filter and the result it produced.
    pub fn with_result(&self, filter: Filter, result: FilterResult) -> Self {
        Self {
            loaded: self.loaded.clone(),
            paths: self.paths.clone(),
            result: Arc::new(result),
            filter,
            zone: self.zone,
            descending: AtomicBool::new(self.descending.load(Ordering::Relaxed)),
            first_histogram: None,
        }
    }

    /// The rows the filter selects, in ascending display order.
    pub fn result(&self) -> &FilterResult {
        &self.result
    }

    /// The filter whose result is shown.
    pub fn filter(&self) -> &Filter {
        &self.filter
    }

    /// The display order of the Time column.
    pub fn sort(&self) -> SortDir {
        if self.descending.load(Ordering::Relaxed) {
            SortDir::Desc
        } else {
            SortDir::Asc
        }
    }

    /// Records the display order the table now shows.
    pub fn set_sort(&self, dir: SortDir) {
        self.descending
            .store(dir == SortDir::Desc, Ordering::Relaxed);
    }

    /// The same store and result with times shown in `zone`.
    pub fn with_zone(&self, zone: ZoneMode) -> Self {
        Self {
            loaded: self.loaded.clone(),
            paths: self.paths.clone(),
            result: self.result.clone(),
            filter: self.filter.clone(),
            zone,
            descending: AtomicBool::new(self.descending.load(Ordering::Relaxed)),
            first_histogram: self.first_histogram.clone(),
        }
    }

    /// The zone the Time column shows.
    pub fn zone(&self) -> ZoneMode {
        self.zone
    }

    /// Rows the current filter shows.
    pub fn shown(&self) -> usize {
        self.result.count()
    }

    /// Rows in the store, including any the filter hides.
    pub fn total(&self) -> usize {
        self.loaded.store.len()
    }

    /// Store row id shown at display position `pos` for `dir`.
    pub fn id_at(&self, pos: usize, dir: SortDir) -> Option<u32> {
        self.result.get(dir, pos)
    }

    /// Display position of store row `id` for `dir`; binary search, no allocation.
    pub fn position_of(&self, id: u32, dir: SortDir) -> Option<usize> {
        self.loaded.store.position_of(&self.result, id, dir)
    }

    /// Converts store row `id` into the strings the table shows.
    pub fn row(&self, id: u32) -> Option<Row> {
        let view = self.loaded.store.row(id)?;
        Some(row_text(&view, tz::provider(self.zone)))
    }

    /// Sources that did not load completely: damaged files and lost parser processes.
    pub fn partial_sources(&self) -> usize {
        self.loaded
            .reports
            .iter()
            .filter(|report| matches!(report.status, SourceStatus::Partial | SourceStatus::Failed))
            .count()
    }

    /// Issues counted by the parser (exact), not the capped stored list.
    pub fn issue_total(&self) -> u64 {
        self.loaded
            .reports
            .iter()
            .flat_map(|report| report.issue_counts.values())
            .sum()
    }
}

/// `YYYY-MM-DD HH:MM:SS.fffffff` UTC for an instant in nanoseconds.
pub fn format_instant(ns: i64) -> String {
    let secs = ns.div_euclid(NANOS_PER_SEC);
    let ticks = ns.rem_euclid(NANOS_PER_SEC) / NS_PER_TICK;
    format_utc(secs, ticks as u32)
}

/// Joins a domain and user as `DOMAIN\user`, or whichever half exists.
fn account(user: Option<&str>, domain: Option<&str>) -> String {
    match (domain, user) {
        (Some(domain), Some(user)) => format!("{domain}\\{user}"),
        (None, Some(user)) => user.to_string(),
        (Some(domain), None) => domain.to_string(),
        (None, None) => String::new(),
    }
}

/// Converts one store row into the strings the table shows.
fn row_text(view: &RowView<'_>, zone: &dyn OffsetProvider) -> Row {
    let time = match view.ts_status() {
        status if status.has_instant() => format_instant(tz::to_wall_ns(view.ts_utc_ns(), zone)),
        TsStatus::OutOfRange => OUT_OF_RANGE_TIME.to_string(),
        _ => UNKNOWN_TIME.to_string(),
    };
    let log_always = view.level() == Some(0);
    Row {
        time,
        severity: if log_always {
            Severity::Info
        } else {
            view.severity()
        },
        log_always,
        event_id: view.event_code(),
        provider: view.provider().unwrap_or_default().to_string(),
        channel: view.channel().unwrap_or_default().to_string(),
        computer: view.host().unwrap_or_default().to_string(),
        user: account(view.user(), view.domain()),
        message: view.message().to_string(),
    }
}

/// A dataset of one event per `(ts_utc_ns, status)`, row id = position in `rows`.
#[cfg(test)]
pub fn test_dataset(rows: &[(i64, nenrin_core::time::TsStatus)]) -> Dataset {
    test_dataset_at_level(rows, 4)
}

/// [`test_dataset`] with every event at EVTX level `level`.
#[cfg(test)]
pub fn test_dataset_at_level(rows: &[(i64, nenrin_core::time::TsStatus)], level: u8) -> Dataset {
    use nenrin_core::{
        model::{Event, Locator, Provenance},
        store::StoreBuilder,
        time::{Instant, TsPrecision},
    };
    let mut builder = StoreBuilder::new();
    for (id, (ts, status)) in rows.iter().enumerate() {
        let event = Event {
            ts: Instant {
                ts_utc_ns: *ts,
                precision: TsPrecision::Ns100,
                status: *status,
            },
            ts_raw: id as u64,
            tz_offset_min: Some(0),
            event_code: Some(4624),
            provider: Some("P".into()),
            channel: Some("Security".into()),
            host: Some("H".into()),
            user: Some("jdoe".into()),
            domain: Some("CORP".into()),
            level: Some(level),
            severity: Severity::from_evtx_level(Some(level)),
            message: format!("msg {id}"),
            provenance: Provenance {
                source_id: [0; 16],
                source_ix: 0,
                locator: Locator {
                    chunk_index: 0,
                    event_record_id: id as u64,
                },
                ingest_run: 0,
                parser_version: 0,
                flags: Default::default(),
            },
        };
        builder.push(&event).expect("push");
    }
    let loaded = Loaded {
        store: builder.build(),
        reports: Vec::new(),
        fingerprints: Vec::new(),
        issues: Vec::new(),
    };
    let result = loaded.store.filter(&Filter::default());
    Dataset::new(loaded, Vec::new(), result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dataset_keeps_the_filter_and_sort_of_the_view_through_every_rebuild() {
        let data = test_dataset(&[(100, TsStatus::Ok), (200, TsStatus::Ok)]);
        assert_eq!(data.filter(), &Filter::default());
        assert_eq!(data.sort(), SortDir::Asc);
        let filter = Filter {
            event_codes: vec![4624],
            time_range: Some((150, 250)),
            ..Filter::default()
        };
        let result = data.loaded.store.filter(&filter);
        let filtered = data.with_result(filter.clone(), result);
        filtered.set_sort(SortDir::Desc);
        assert_eq!(filtered.filter(), &filter);
        let zoned = filtered.with_zone(ZoneMode::Local);
        assert_eq!((zoned.filter(), zoned.sort()), (&filter, SortDir::Desc));
        let refiltered = zoned.with_result(
            Filter::default(),
            zoned.loaded.store.filter(&Filter::default()),
        );
        assert_eq!(
            refiltered.sort(),
            SortDir::Desc,
            "a new filter keeps the order"
        );
        assert_eq!(
            data.sort(),
            SortDir::Asc,
            "the older dataset is not touched"
        );
    }

    #[test]
    fn a_result_applied_to_the_dataset_in_force_keeps_its_zone_and_order() {
        // Audit 8a F4: the shell applies a finished scan to the dataset on screen now, so a
        // zone toggle made during the scan is not undone.
        let start = test_dataset(&[(100, TsStatus::Ok)]);
        let on_screen = start.with_zone(ZoneMode::Local);
        on_screen.set_sort(SortDir::Desc);
        let filter = Filter {
            event_codes: vec![4624],
            ..Filter::default()
        };
        let shown = on_screen.with_result(filter.clone(), on_screen.loaded.store.filter(&filter));
        assert_eq!(
            (shown.zone(), shown.sort()),
            (ZoneMode::Local, SortDir::Desc)
        );
    }

    #[test]
    fn row_cells_show_the_store_fields_the_examiner_expects() {
        use nenrin_core::time::TsStatus;
        // Spec: plan 3.2 (27-char UTC time, `DOMAIN\user`, `unknown time`) and ADR-027
        // (out-of-range values are flagged, never shown as a date).
        let data = test_dataset(&[
            (1_704_067_200_123_456_700, TsStatus::Ok),
            (1_704_067_200_123_456_700, TsStatus::OutOfRange),
            (0, TsStatus::Unknown),
        ]);
        let ok = data.row(0).expect("row 0");
        assert_eq!(ok.time, "2024-01-01 00:00:00.1234567");
        assert_eq!(ok.user, "CORP\\jdoe");
        assert_eq!(ok.event_id, Some(4624));
        assert_eq!(ok.computer, "H");
        assert_eq!(ok.channel, "Security");
        // Audit 7 F8: an out-of-range time is named as such, not called unknown.
        assert_eq!(data.row(1).expect("row 1").time, "out of range");
        assert_eq!(data.row(2).expect("row 2").time, "unknown time");
    }

    #[test]
    fn the_time_cell_is_shifted_by_the_zone_offset_and_unknown_stays_unknown() {
        use nenrin_core::time::TsStatus;
        // 2024-01-01T00:00:00Z at UTC+02:00 reads 02:00:00 the same day (ADR-027: display only).
        let data = test_dataset(&[
            (1_704_067_200 * 1_000_000_000, TsStatus::Ok),
            (0, TsStatus::Unknown),
        ]);
        let view = |id| data.loaded.store.row(id).expect("row");
        let east = crate::tz::FixedOffset(2 * 3600);
        assert_eq!(
            row_text(&view(0), &east).time,
            "2024-01-01 02:00:00.0000000"
        );
        assert_eq!(row_text(&view(1), &east).time, "unknown time");
        assert_eq!(
            view(0).ts_utc_ns(),
            1_704_067_200 * 1_000_000_000,
            "the stored value is untouched"
        );
    }

    #[test]
    fn issue_total_sums_the_exact_counts_of_every_report() {
        use nenrin_core::model::{IssueCode, SourceReport, SourceStatus};
        let report = |counts: &[(IssueCode, u64)]| SourceReport {
            source_id: [0; 16],
            source_bytes: 0,
            records_ok: 0,
            records_skipped: 0,
            chunks_ok: 0,
            chunks_skipped: 0,
            chunks_empty: 0,
            issues: Vec::new(),
            issue_counts: counts.iter().copied().collect(),
            status: SourceStatus::Partial,
        };
        let mut data = test_dataset(&[]);
        let loaded = Arc::get_mut(&mut data.loaded).expect("unshared");
        loaded.reports = vec![
            report(&[(IssueCode::ChunkInvalid, 2), (IssueCode::RecordInvalid, 3)]),
            report(&[(IssueCode::FileDirty, 1)]),
        ];
        assert_eq!(data.issue_total(), 6);
        Arc::get_mut(&mut data.loaded)
            .expect("unshared")
            .reports
            .clear();
        assert_eq!(data.issue_total(), 0);
    }

    #[test]
    fn instants_print_with_seven_fraction_digits() {
        // 2024-01-01T00:00:00Z is 1_704_067_200 s after the Unix epoch; +123_456_700 ns is
        // 1_234_567 ticks of 100 ns.
        assert_eq!(
            format_instant(1_704_067_200 * 1_000_000_000 + 123_456_700),
            "2024-01-01 00:00:00.1234567"
        );
    }

    #[test]
    fn instants_before_1970_floor_toward_the_past() {
        // One tick before the Unix epoch is 23:59:59.9999999 on 1969-12-31.
        assert_eq!(format_instant(-100), "1969-12-31 23:59:59.9999999");
    }

    #[test]
    fn account_joins_domain_and_user_with_a_backslash() {
        assert_eq!(account(Some("jdoe"), Some("CORP")), "CORP\\jdoe");
        assert_eq!(account(Some("jdoe"), None), "jdoe");
        assert_eq!(account(None, Some("CORP")), "CORP");
        assert_eq!(account(None, None), "");
    }
}
