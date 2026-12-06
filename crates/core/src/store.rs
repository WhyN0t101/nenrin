//! In-memory struct-of-arrays event store (`docs/02-architecture.md` section 4, v0.1 subset).
//!
//! Columns are indexed by a `u32` row id in insertion order. Categorical strings are interned,
//! message text lives in one arena. `order` is the display permutation sorted by
//! `(ts_utc_ns, row_id)` with unknown and out-of-range timestamps last.

use rustc_hash::FxHashMap;

use crate::model::{Event, EventFlags, Severity};
use crate::time::{TsPrecision, TsStatus};

/// "Absent" for interned ids and `event_code`.
pub const ABSENT: u32 = u32::MAX;
const NO_LEVEL: u16 = u16::MAX;

/// Why a store operation was refused; every variant is recoverable.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum StoreError {
    #[error("store row limit reached")]
    TooManyRows,
    #[error("message arena limit reached")]
    ArenaFull,
    #[error("an interner holds its maximum number of distinct strings")]
    TooManyStrings,
    #[error("cannot reserve memory for the requested capacity")]
    OutOfMemory,
}

/// Capacity limits of a store. The defaults are the format limits (`u32` row ids and arena
/// offsets, with [`ABSENT`] reserved); tests lower them to reach the overflow guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoreLimits {
    /// Most rows the store accepts.
    pub max_rows: u32,
    /// Most bytes of message text the arena accepts.
    pub max_arena_bytes: u32,
    /// Most distinct strings each interner accepts.
    pub max_strings: u32,
}

impl Default for StoreLimits {
    fn default() -> Self {
        Self {
            max_rows: ABSENT,
            max_arena_bytes: u32::MAX,
            max_strings: ABSENT,
        }
    }
}

/// Maps strings to dense `u32` ids; `get` never inserts so filters cannot grow it.
#[derive(Debug, Default)]
pub struct Interner {
    ids: FxHashMap<Box<str>, u32>,
    strings: Vec<Box<str>>,
}

impl Interner {
    /// Returns the id of `s`, inserting it when new and under `max_strings`.
    fn intern(&mut self, s: &str, max_strings: u32) -> Result<u32, StoreError> {
        if let Some(&id) = self.ids.get(s) {
            return Ok(id);
        }
        let id = u32::try_from(self.strings.len())
            .ok()
            .filter(|&id| id != ABSENT && id < max_strings)
            .ok_or(StoreError::TooManyStrings)?;
        let boxed: Box<str> = s.into();
        self.strings.push(boxed.clone());
        self.ids.insert(boxed, id);
        Ok(id)
    }

    /// Id of `s` when it was interned, otherwise `None`.
    pub fn get(&self, s: &str) -> Option<u32> {
        self.ids.get(s).copied()
    }

    /// The string for `id`, or `None` when the id is out of range.
    pub fn resolve(&self, id: u32) -> Option<&str> {
        self.strings.get(id as usize).map(|s| &**s)
    }

    /// Number of distinct strings held.
    pub fn len(&self) -> usize {
        self.strings.len()
    }

    /// True when no string has been interned.
    pub fn is_empty(&self) -> bool {
        self.strings.is_empty()
    }
}

/// Columnar event store; rows are appended through [`StoreBuilder`] and sorted once in
/// [`StoreBuilder::build`].
#[derive(Debug, Default)]
pub struct Store {
    pub(crate) ts_utc_ns: Vec<i64>,
    pub(crate) ts_raw: Vec<u64>,
    pub(crate) ts_status: Vec<TsStatus>,
    pub(crate) ts_precision: Vec<TsPrecision>,
    pub(crate) source_ix: Vec<u16>,
    pub(crate) chunk_index: Vec<u32>,
    pub(crate) event_record_id: Vec<u64>,
    pub(crate) event_code: Vec<u32>,
    pub(crate) provider: Vec<u32>,
    pub(crate) channel: Vec<u32>,
    pub(crate) host: Vec<u32>,
    pub(crate) user: Vec<u32>,
    pub(crate) domain: Vec<u32>,
    pub(crate) level: Vec<u16>,
    pub(crate) severity: Vec<Severity>,
    pub(crate) flags: Vec<EventFlags>,
    pub(crate) msg_offset: Vec<u32>,
    pub(crate) msg_len: Vec<u32>,
    pub(crate) arena: String,
    pub(crate) providers: Interner,
    pub(crate) channels: Interner,
    pub(crate) hosts: Interner,
    pub(crate) users: Interner,
    pub(crate) domains: Interner,
    pub(crate) order: Vec<u32>,
    /// `order[..known]` holds rows whose status has an instant, sorted by time.
    pub(crate) known: usize,
}

impl Store {
    /// Number of rows.
    pub fn len(&self) -> usize {
        self.ts_utc_ns.len()
    }

    /// True when the store holds no rows.
    pub fn is_empty(&self) -> bool {
        self.ts_utc_ns.is_empty()
    }

    /// Row ids in ascending display order (known timestamps, then the rest in row order).
    pub fn order(&self) -> &[u32] {
        &self.order
    }

    /// Each distinct channel with its row count, most rows first, ties by name.
    pub fn channel_counts(&self) -> Vec<(&str, u64)> {
        facet_counts(&self.channels, &self.channel)
    }

    /// Each distinct provider with its row count, most rows first, ties by name.
    pub fn provider_counts(&self) -> Vec<(&str, u64)> {
        facet_counts(&self.providers, &self.provider)
    }

    /// Each distinct computer with its row count, most rows first, ties by name.
    pub fn host_counts(&self) -> Vec<(&str, u64)> {
        facet_counts(&self.hosts, &self.host)
    }

    /// Each distinct user with its row count, most rows first, ties by name.
    pub fn user_counts(&self) -> Vec<(&str, u64)> {
        facet_counts(&self.users, &self.user)
    }

    /// Borrowed view of one row, or `None` when `id` is out of range.
    pub fn row(&self, id: u32) -> Option<RowView<'_>> {
        ((id as usize) < self.len()).then_some(RowView { store: self, id })
    }

    /// Message text for row `i`; a corrupt offset or length yields `""` rather than a panic.
    pub(crate) fn message(&self, i: usize) -> &str {
        let (Some(&off), Some(&len)) = (self.msg_offset.get(i), self.msg_len.get(i)) else {
            return "";
        };
        let start = off as usize;
        let Some(end) = start.checked_add(len as usize) else {
            return "";
        };
        self.arena.get(start..end).unwrap_or("")
    }
}

/// Counts the rows per interned id of `column` and names them; rows with no value are not counted.
fn facet_counts<'a>(interner: &'a Interner, column: &[u32]) -> Vec<(&'a str, u64)> {
    let mut counts = vec![0_u64; interner.len()];
    for &id in column {
        if let Some(slot) = counts.get_mut(id as usize) {
            *slot += 1;
        }
    }
    let mut out: Vec<(&str, u64)> = counts
        .into_iter()
        .enumerate()
        .filter_map(|(id, n)| Some((interner.resolve(u32::try_from(id).ok()?)?, n)))
        .collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    out
}

/// Borrowed view of one row; strings are returned as `&str`, owned only at the edge.
#[derive(Debug, Clone, Copy)]
pub struct RowView<'a> {
    store: &'a Store,
    id: u32,
}

macro_rules! col {
    ($self:ident, $c:ident) => {
        $self.store.$c.get($self.id as usize).copied()
    };
}

impl<'a> RowView<'a> {
    /// Row id this view was made from.
    pub fn id(&self) -> u32 {
        self.id
    }

    /// UTC nanoseconds, or the sentinel when the column is missing.
    pub fn ts_utc_ns(&self) -> i64 {
        col!(self, ts_utc_ns).unwrap_or(crate::time::UNKNOWN_NS)
    }

    /// The original FILETIME, retained verbatim.
    pub fn ts_raw(&self) -> u64 {
        col!(self, ts_raw).unwrap_or(0)
    }

    /// Quality of the instant; drives sorting and range matching.
    pub fn ts_status(&self) -> TsStatus {
        col!(self, ts_status).unwrap_or(TsStatus::Unknown)
    }

    /// Resolution of the source timestamp.
    pub fn ts_precision(&self) -> TsPrecision {
        col!(self, ts_precision).unwrap_or(TsPrecision::Unknown)
    }

    /// Index of the source file in the load.
    pub fn source_ix(&self) -> u16 {
        col!(self, source_ix).unwrap_or(0)
    }

    /// Chunk number in the source file.
    pub fn chunk_index(&self) -> u32 {
        col!(self, chunk_index).unwrap_or(0)
    }

    /// EVTX record id within the chunk.
    pub fn event_record_id(&self) -> u64 {
        col!(self, event_record_id).unwrap_or(0)
    }

    /// EVTX event id, or `None` when absent.
    pub fn event_code(&self) -> Option<u32> {
        col!(self, event_code).filter(|&c| c != ABSENT)
    }

    /// Provider name, interned in the store.
    pub fn provider(&self) -> Option<&'a str> {
        self.store.providers.resolve(col!(self, provider)?)
    }

    /// Channel name, interned in the store.
    pub fn channel(&self) -> Option<&'a str> {
        self.store.channels.resolve(col!(self, channel)?)
    }

    /// Computer name, interned in the store.
    pub fn host(&self) -> Option<&'a str> {
        self.store.hosts.resolve(col!(self, host)?)
    }

    /// Account name without the domain, interned in the store.
    pub fn user(&self) -> Option<&'a str> {
        self.store.users.resolve(col!(self, user)?)
    }

    /// Account domain, interned in the store.
    pub fn domain(&self) -> Option<&'a str> {
        self.store.domains.resolve(col!(self, domain)?)
    }

    /// Raw EVTX level, or `None` when absent.
    pub fn level(&self) -> Option<u8> {
        col!(self, level).and_then(|l| u8::try_from(l).ok())
    }

    /// Normalised severity.
    pub fn severity(&self) -> Severity {
        col!(self, severity).unwrap_or(Severity::Unknown)
    }

    /// Recovery / partial-parse flags.
    pub fn flags(&self) -> EventFlags {
        col!(self, flags).unwrap_or_default()
    }

    /// Message text borrowed from the arena.
    pub fn message(&self) -> &'a str {
        self.store.message(self.id as usize)
    }
}

/// Appends events, then [`StoreBuilder::build`] sorts the time order once.
#[derive(Debug, Default)]
pub struct StoreBuilder {
    store: Store,
    limits: StoreLimits,
}

impl StoreBuilder {
    /// An empty builder with default limits.
    pub fn new() -> Self {
        Self::default()
    }

    /// Replaces the capacity limits; call before the first `push`.
    pub fn with_limits(mut self, limits: StoreLimits) -> Self {
        self.limits = limits;
        self
    }

    /// Reserves for `rows` events and `arena_bytes` of message text, which avoids the
    /// transient doubling of every column while growing. Fails instead of aborting when the
    /// memory cannot be had.
    pub fn with_capacity(rows: usize, arena_bytes: usize) -> Result<Self, StoreError> {
        fn reserve<T>(v: &mut Vec<T>, n: usize) -> Result<(), StoreError> {
            v.try_reserve_exact(n).map_err(|_| StoreError::OutOfMemory)
        }
        let mut b = Self::default();
        let s = &mut b.store;
        reserve(&mut s.ts_utc_ns, rows)?;
        reserve(&mut s.ts_raw, rows)?;
        reserve(&mut s.ts_status, rows)?;
        reserve(&mut s.ts_precision, rows)?;
        reserve(&mut s.source_ix, rows)?;
        reserve(&mut s.chunk_index, rows)?;
        reserve(&mut s.event_record_id, rows)?;
        reserve(&mut s.event_code, rows)?;
        reserve(&mut s.provider, rows)?;
        reserve(&mut s.channel, rows)?;
        reserve(&mut s.host, rows)?;
        reserve(&mut s.user, rows)?;
        reserve(&mut s.domain, rows)?;
        reserve(&mut s.level, rows)?;
        reserve(&mut s.severity, rows)?;
        reserve(&mut s.flags, rows)?;
        reserve(&mut s.msg_offset, rows)?;
        reserve(&mut s.msg_len, rows)?;
        s.arena
            .try_reserve_exact(arena_bytes)
            .map_err(|_| StoreError::OutOfMemory)?;
        Ok(b)
    }

    /// Number of events pushed so far.
    pub fn len(&self) -> usize {
        self.store.len()
    }

    /// True when no event has been pushed.
    pub fn is_empty(&self) -> bool {
        self.store.is_empty()
    }

    /// Appends one event. An `event_code` equal to [`ABSENT`] cannot be represented; it is
    /// stored as absent and the row gets `PARTIAL_PARSE`.
    pub fn push(&mut self, e: &Event) -> Result<u32, StoreError> {
        let limits = self.limits;
        let row = u32::try_from(self.store.len())
            .ok()
            .filter(|&r| r != ABSENT && r < limits.max_rows)
            .ok_or(StoreError::TooManyRows)?;
        let msg_offset =
            u32::try_from(self.store.arena.len()).map_err(|_| StoreError::ArenaFull)?;
        let msg_len = u32::try_from(e.message.len()).map_err(|_| StoreError::ArenaFull)?;
        msg_offset
            .checked_add(msg_len)
            .filter(|&end| end <= limits.max_arena_bytes)
            .ok_or(StoreError::ArenaFull)?;

        let s = &mut self.store;
        let opt = |i: &mut Interner, v: &Option<String>| match v {
            Some(v) => i.intern(v, limits.max_strings),
            None => Ok(ABSENT),
        };
        let provider = opt(&mut s.providers, &e.provider)?;
        let channel = opt(&mut s.channels, &e.channel)?;
        let host = opt(&mut s.hosts, &e.host)?;
        let user = opt(&mut s.users, &e.user)?;
        let domain = opt(&mut s.domains, &e.domain)?;

        let mut flags = e.provenance.flags;
        if e.event_code == Some(ABSENT) {
            flags.insert(EventFlags::PARTIAL_PARSE);
        }
        s.ts_utc_ns.push(e.ts.ts_utc_ns);
        s.ts_raw.push(e.ts_raw);
        s.ts_status.push(e.ts.status);
        s.ts_precision.push(e.ts.precision);
        s.source_ix.push(e.provenance.source_ix);
        s.chunk_index.push(e.provenance.locator.chunk_index);
        s.event_record_id.push(e.provenance.locator.event_record_id);
        s.event_code.push(e.event_code.unwrap_or(ABSENT));
        s.provider.push(provider);
        s.channel.push(channel);
        s.host.push(host);
        s.user.push(user);
        s.domain.push(domain);
        s.level.push(e.level.map_or(NO_LEVEL, u16::from));
        s.severity.push(e.severity);
        s.flags.push(flags);
        s.msg_offset.push(msg_offset);
        s.msg_len.push(msg_len);
        s.arena.push_str(&e.message);
        Ok(row)
    }

    /// Sorts the display order once and returns the finished store.
    pub fn build(mut self) -> Store {
        let s = &mut self.store;
        // Sorts row ids in place, reading the keys from the columns: a separate key vector
        // would add 16 bytes per row to the load peak. Unknown and out-of-range rows sort
        // after every known one, in row order.
        let key = |row: &u32| {
            let i = *row as usize;
            let known = s.ts_status.get(i).is_some_and(|st| st.has_instant());
            // The stored value of a row without an instant is a sentinel that may differ
            // between rows; it must not order them, `FilterResult` and `position_of` expect
            // row order.
            let ts = if known {
                s.ts_utc_ns.get(i).copied().unwrap_or(i64::MIN)
            } else {
                0
            };
            (!known, ts, *row)
        };
        let mut order: Vec<u32> = (0..s.ts_utc_ns.len() as u32).collect();
        order.sort_unstable_by_key(key);
        s.known = order.partition_point(|r| !key(r).0);
        s.order = order;
        self.store
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Locator, PARSER_VERSION, Provenance};
    use crate::time::{Instant, TsPrecision};

    pub(crate) fn event(ts: i64, status: TsStatus, id: u64) -> Event {
        Event {
            ts: Instant {
                ts_utc_ns: ts,
                precision: TsPrecision::Ns100,
                status,
            },
            ts_raw: id,
            tz_offset_min: Some(0),
            event_code: Some(4624),
            provider: Some("P".into()),
            channel: Some("Security".into()),
            host: Some("H".into()),
            user: None,
            domain: None,
            level: Some(4),
            severity: Severity::Info,
            message: format!("msg {id}"),
            provenance: Provenance {
                source_id: [0; 16],
                source_ix: 3,
                locator: Locator {
                    chunk_index: 2,
                    event_record_id: id,
                },
                ingest_run: 0,
                parser_version: PARSER_VERSION,
                flags: EventFlags::default(),
            },
        }
    }

    #[test]
    fn row_view_round_trips_an_event() {
        let mut b = StoreBuilder::new();
        let id = b.push(&event(10, TsStatus::Ok, 7)).expect("push");
        let s = b.build();
        let r = s.row(id).expect("row");
        assert_eq!(
            (r.ts_utc_ns(), r.ts_raw(), r.source_ix(), r.chunk_index()),
            (10, 7, 3, 2)
        );
        assert_eq!(r.event_record_id(), 7);
        assert_eq!(r.event_code(), Some(4624));
        assert_eq!(r.provider(), Some("P"));
        assert_eq!(r.channel(), Some("Security"));
        assert_eq!(r.user(), None);
        assert_eq!(r.level(), Some(4));
        assert_eq!(r.severity(), Severity::Info);
        assert_eq!(r.message(), "msg 7");
        assert!(s.row(1).is_none());
    }

    #[test]
    fn strings_are_interned_once() {
        let mut b = StoreBuilder::new();
        for i in 0..5 {
            b.push(&event(i, TsStatus::Ok, i as u64)).expect("push");
        }
        let s = b.build();
        assert_eq!(s.hosts.len(), 1);
        assert_eq!(s.channels.len(), 1);
    }

    #[test]
    fn order_sorts_by_time_then_row_with_unknown_last() {
        let mut b = StoreBuilder::new();
        b.push(&event(30, TsStatus::Ok, 0)).expect("push"); // row 0
        b.push(&event(i64::MIN, TsStatus::OutOfRange, 1))
            .expect("push"); // row 1
        b.push(&event(10, TsStatus::Ok, 2)).expect("push"); // row 2
        b.push(&event(10, TsStatus::Ok, 3)).expect("push"); // row 3, ties after row 2
        b.push(&event(i64::MIN, TsStatus::Unknown, 4))
            .expect("push"); // row 4
        b.push(&event(i64::MAX, TsStatus::Ok, 5)).expect("push"); // row 5, known despite max ts
        let s = b.build();
        assert_eq!(s.order(), &[2, 3, 0, 5, 1, 4]);
        assert_eq!(s.known, 4);
    }

    #[test]
    fn rows_without_an_instant_stay_in_row_order_whatever_their_stored_value() {
        let mut b = StoreBuilder::new();
        b.push(&event(i64::MAX, TsStatus::OutOfRange, 0))
            .expect("push");
        b.push(&event(i64::MIN, TsStatus::Unknown, 1))
            .expect("push");
        b.push(&event(5, TsStatus::Ok, 2)).expect("push");
        b.push(&event(i64::MAX, TsStatus::Unknown, 3))
            .expect("push");
        b.push(&event(i64::MIN, TsStatus::OutOfRange, 4))
            .expect("push");
        let s = b.build();
        assert_eq!(s.order(), &[2, 0, 1, 3, 4]);
        assert_eq!(s.known, 1);
    }

    #[test]
    fn assumed_and_ambiguous_timezones_sort_among_known_rows() {
        let mut b = StoreBuilder::new();
        b.push(&event(30, TsStatus::Ok, 0)).expect("push");
        b.push(&event(20, TsStatus::AssumedTz, 1)).expect("push");
        b.push(&event(i64::MIN, TsStatus::Unknown, 2))
            .expect("push");
        b.push(&event(10, TsStatus::AmbiguousTz, 3)).expect("push");
        let s = b.build();
        assert_eq!(s.order(), &[3, 1, 0, 2]);
        assert_eq!(s.known, 3);
    }

    #[test]
    fn reserved_event_code_is_stored_absent_and_flagged() {
        let mut e = event(1, TsStatus::Ok, 0);
        e.event_code = Some(ABSENT);
        let mut b = StoreBuilder::new();
        b.push(&e).expect("push");
        let s = b.build();
        let r = s.row(0).expect("row");
        assert_eq!(r.event_code(), None);
        assert!(r.flags().contains(EventFlags::PARTIAL_PARSE));
    }

    #[test]
    fn level_255_is_a_real_level() {
        let mut e = event(1, TsStatus::Ok, 0);
        e.level = Some(255);
        let mut b = StoreBuilder::new();
        b.push(&e).expect("push");
        assert_eq!(b.build().row(0).expect("row").level(), Some(255));
    }

    #[test]
    fn pre_sized_builder_gives_the_same_store() {
        let build = |mut b: StoreBuilder| {
            for i in 0..4 {
                b.push(&event(40 - i, TsStatus::Ok, i as u64))
                    .expect("push");
            }
            b.build()
        };
        let (a, b) = (
            build(StoreBuilder::new()),
            build(StoreBuilder::with_capacity(1, 0).expect("reserve")),
        );
        assert_eq!(a.order(), b.order());
        assert_eq!(
            (&a.arena, &a.msg_offset, &a.msg_len),
            (&b.arena, &b.msg_offset, &b.msg_len)
        );
        assert_eq!(
            a.row(2).expect("row").message(),
            b.row(2).expect("row").message()
        );
    }

    fn tiny(limits: StoreLimits) -> StoreBuilder {
        StoreBuilder::new().with_limits(limits)
    }

    #[test]
    fn row_limit_is_a_typed_error_and_leaves_the_store_intact() {
        let mut b = tiny(StoreLimits {
            max_rows: 2,
            ..StoreLimits::default()
        });
        b.push(&event(1, TsStatus::Ok, 0)).expect("push");
        b.push(&event(2, TsStatus::Ok, 1)).expect("push");
        assert_eq!(
            b.push(&event(3, TsStatus::Ok, 2)),
            Err(StoreError::TooManyRows)
        );
        assert_eq!(b.build().len(), 2);
    }

    #[test]
    fn arena_limit_is_a_typed_error_and_leaves_the_store_intact() {
        // "msg 0" is 5 bytes: two fit in 10, the third does not.
        let mut b = tiny(StoreLimits {
            max_arena_bytes: 10,
            ..StoreLimits::default()
        });
        b.push(&event(1, TsStatus::Ok, 0)).expect("push");
        b.push(&event(2, TsStatus::Ok, 1)).expect("push");
        assert_eq!(
            b.push(&event(3, TsStatus::Ok, 2)),
            Err(StoreError::ArenaFull)
        );
        let s = b.build();
        assert_eq!(s.len(), 2);
        assert_eq!(s.row(1).expect("row").message(), "msg 1");
    }

    #[test]
    fn interner_overflow_has_its_own_error_and_pushes_nothing() {
        let mut b = tiny(StoreLimits {
            max_strings: 1,
            ..StoreLimits::default()
        });
        b.push(&event(1, TsStatus::Ok, 0)).expect("push");
        let mut e = event(2, TsStatus::Ok, 1);
        e.host = Some("another host".into());
        assert_eq!(b.push(&e), Err(StoreError::TooManyStrings));
        assert_eq!(b.len(), 1);
    }

    #[test]
    fn absurd_capacity_is_an_error_not_an_abort() {
        assert_eq!(
            StoreBuilder::with_capacity(usize::MAX, 0).err(),
            Some(StoreError::OutOfMemory)
        );
        assert_eq!(
            StoreBuilder::with_capacity(0, usize::MAX).err(),
            Some(StoreError::OutOfMemory)
        );
    }

    #[test]
    fn message_accessor_survives_a_corrupt_offset() {
        let mut b = StoreBuilder::new();
        b.push(&event(1, TsStatus::Ok, 0)).expect("push");
        let mut s = b.build();
        s.msg_offset[0] = u32::MAX;
        s.msg_len[0] = u32::MAX;
        assert_eq!(s.message(0), "");
    }
}
