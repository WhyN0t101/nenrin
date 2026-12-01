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

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum StoreError {
    #[error("store holds at most {} rows", u32::MAX - 1)]
    TooManyRows,
    #[error("message arena would exceed 4 GiB")]
    ArenaFull,
}

/// Maps strings to dense `u32` ids; `get` never inserts so filters cannot grow it.
#[derive(Debug, Default)]
pub struct Interner {
    ids: FxHashMap<Box<str>, u32>,
    strings: Vec<Box<str>>,
}

impl Interner {
    fn intern(&mut self, s: &str) -> Result<u32, StoreError> {
        if let Some(&id) = self.ids.get(s) {
            return Ok(id);
        }
        let id = u32::try_from(self.strings.len())
            .ok()
            .filter(|&id| id != ABSENT)
            .ok_or(StoreError::TooManyRows)?;
        let boxed: Box<str> = s.into();
        self.strings.push(boxed.clone());
        self.ids.insert(boxed, id);
        Ok(id)
    }

    pub fn get(&self, s: &str) -> Option<u32> {
        self.ids.get(s).copied()
    }

    pub fn resolve(&self, id: u32) -> Option<&str> {
        self.strings.get(id as usize).map(|s| &**s)
    }

    pub fn len(&self) -> usize {
        self.strings.len()
    }

    pub fn is_empty(&self) -> bool {
        self.strings.is_empty()
    }
}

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
    /// `order[..known]` holds rows with an `Ok` timestamp, sorted by time.
    pub(crate) known: usize,
}

impl Store {
    pub fn len(&self) -> usize {
        self.ts_utc_ns.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ts_utc_ns.is_empty()
    }

    /// Row ids in ascending display order (known timestamps, then the rest in row order).
    pub fn order(&self) -> &[u32] {
        &self.order
    }

    pub fn row(&self, id: u32) -> Option<RowView<'_>> {
        ((id as usize) < self.len()).then_some(RowView { store: self, id })
    }

    pub(crate) fn message(&self, i: usize) -> &str {
        let (Some(&off), Some(&len)) = (self.msg_offset.get(i), self.msg_len.get(i)) else {
            return "";
        };
        let start = off as usize;
        self.arena.get(start..start + len as usize).unwrap_or("")
    }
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
    pub fn id(&self) -> u32 {
        self.id
    }

    pub fn ts_utc_ns(&self) -> i64 {
        col!(self, ts_utc_ns).unwrap_or(crate::time::UNKNOWN_NS)
    }

    pub fn ts_raw(&self) -> u64 {
        col!(self, ts_raw).unwrap_or(0)
    }

    pub fn ts_status(&self) -> TsStatus {
        col!(self, ts_status).unwrap_or(TsStatus::Unknown)
    }

    pub fn ts_precision(&self) -> TsPrecision {
        col!(self, ts_precision).unwrap_or(TsPrecision::Unknown)
    }

    pub fn source_ix(&self) -> u16 {
        col!(self, source_ix).unwrap_or(0)
    }

    pub fn chunk_index(&self) -> u32 {
        col!(self, chunk_index).unwrap_or(0)
    }

    pub fn event_record_id(&self) -> u64 {
        col!(self, event_record_id).unwrap_or(0)
    }

    pub fn event_code(&self) -> Option<u32> {
        col!(self, event_code).filter(|&c| c != ABSENT)
    }

    pub fn provider(&self) -> Option<&'a str> {
        self.store.providers.resolve(col!(self, provider)?)
    }

    pub fn channel(&self) -> Option<&'a str> {
        self.store.channels.resolve(col!(self, channel)?)
    }

    pub fn host(&self) -> Option<&'a str> {
        self.store.hosts.resolve(col!(self, host)?)
    }

    pub fn user(&self) -> Option<&'a str> {
        self.store.users.resolve(col!(self, user)?)
    }

    pub fn domain(&self) -> Option<&'a str> {
        self.store.domains.resolve(col!(self, domain)?)
    }

    pub fn level(&self) -> Option<u8> {
        col!(self, level).and_then(|l| u8::try_from(l).ok())
    }

    pub fn severity(&self) -> Severity {
        col!(self, severity).unwrap_or(Severity::Unknown)
    }

    pub fn flags(&self) -> EventFlags {
        col!(self, flags).unwrap_or_default()
    }

    pub fn message(&self) -> &'a str {
        self.store.message(self.id as usize)
    }
}

/// Appends events, then [`StoreBuilder::build`] sorts the time order once.
#[derive(Debug, Default)]
pub struct StoreBuilder {
    store: Store,
}

impl StoreBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Reserves for `rows` events and `arena_bytes` of message text, which avoids the
    /// transient doubling of every column while growing.
    pub fn with_capacity(rows: usize, arena_bytes: usize) -> Self {
        let mut b = Self::default();
        let s = &mut b.store;
        s.ts_utc_ns.reserve_exact(rows);
        s.ts_raw.reserve_exact(rows);
        s.ts_status.reserve_exact(rows);
        s.ts_precision.reserve_exact(rows);
        s.source_ix.reserve_exact(rows);
        s.chunk_index.reserve_exact(rows);
        s.event_record_id.reserve_exact(rows);
        s.event_code.reserve_exact(rows);
        s.provider.reserve_exact(rows);
        s.channel.reserve_exact(rows);
        s.host.reserve_exact(rows);
        s.user.reserve_exact(rows);
        s.domain.reserve_exact(rows);
        s.level.reserve_exact(rows);
        s.severity.reserve_exact(rows);
        s.flags.reserve_exact(rows);
        s.msg_offset.reserve_exact(rows);
        s.msg_len.reserve_exact(rows);
        s.arena.reserve_exact(arena_bytes);
        b
    }

    pub fn len(&self) -> usize {
        self.store.len()
    }

    pub fn is_empty(&self) -> bool {
        self.store.is_empty()
    }

    /// Appends one event. An `event_code` equal to [`ABSENT`] cannot be represented; it is
    /// stored as absent and the row gets `PARTIAL_PARSE`.
    pub fn push(&mut self, e: &Event) -> Result<u32, StoreError> {
        let row = u32::try_from(self.store.len())
            .ok()
            .filter(|&r| r != ABSENT)
            .ok_or(StoreError::TooManyRows)?;
        let msg_offset =
            u32::try_from(self.store.arena.len()).map_err(|_| StoreError::ArenaFull)?;
        let msg_len = u32::try_from(e.message.len()).map_err(|_| StoreError::ArenaFull)?;
        msg_offset
            .checked_add(msg_len)
            .ok_or(StoreError::ArenaFull)?;

        let s = &mut self.store;
        let opt = |i: &mut Interner, v: &Option<String>| match v {
            Some(v) => i.intern(v),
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

    pub fn build(mut self) -> Store {
        let s = &mut self.store;
        // Unknown and out-of-range rows sort after every known one, ties by row id.
        let mut keys: Vec<(bool, i64, u32)> = s
            .ts_utc_ns
            .iter()
            .zip(&s.ts_status)
            .enumerate()
            .map(|(row, (&ts, &st))| (st != TsStatus::Ok, ts, row as u32))
            .collect();
        keys.sort_unstable();
        s.known = keys.partition_point(|k| !k.0);
        s.order = keys.into_iter().map(|k| k.2).collect();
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
            build(StoreBuilder::with_capacity(1, 0)),
        );
        assert_eq!(a.order(), b.order());
        assert_eq!(
            a.row(2).expect("row").message(),
            b.row(2).expect("row").message()
        );
    }

    #[test]
    fn empty_store_builds() {
        let s = StoreBuilder::new().build();
        assert!(s.is_empty());
        assert!(s.order().is_empty());
    }
}
