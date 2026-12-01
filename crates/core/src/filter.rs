//! Scan-based filters over a [`Store`]. AND across fields, OR within a field; an empty field
//! is no constraint.
//!
//! Case-insensitive text search lowercases each candidate message into a reused buffer and
//! searches it with `memchr::memmem`. That costs CPU per surviving row but no extra memory; a
//! lowercased arena copy would double the 600 MB arena at 5M rows. Revisit only if the 60 ms
//! gate is missed.

use std::ops::Range;

use memchr::memmem;

use crate::store::{ABSENT, Interner, Store};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Filter {
    /// Inclusive `(from, to)` in ns UTC. Rows whose status is `Unknown` or `OutOfRange` never match a range.
    pub time_range: Option<(i64, i64)>,
    pub event_codes: Vec<u32>,
    pub channels: Vec<String>,
    pub providers: Vec<String>,
    pub hosts: Vec<String>,
    pub levels: Vec<u8>,
    /// Case-insensitive substring of the message; empty means no constraint. Case-insensitive
    /// means simple Unicode lowercase per `char`, not full case folding: `ß` does not match
    /// `ss` and `İ` lowercases to `i` plus a combining dot.
    pub text: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortDir {
    Asc,
    Desc,
}

/// Matching row ids in ascending display order: known timestamps by time, then the rest by row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterResult {
    ids: Vec<u32>,
    /// `ids[..known]` have a known timestamp.
    known: usize,
}

impl FilterResult {
    pub fn count(&self) -> usize {
        self.ids.len()
    }

    /// All ids in display order for `dir`.
    pub fn ids(&self, dir: SortDir) -> Vec<u32> {
        self.rows(dir, 0..self.ids.len())
    }

    /// Page of ids at display positions `range` (clamped) for `dir`. Descending reverses only
    /// the known prefix; rows without a known timestamp stay last, in row order.
    pub fn rows(&self, dir: SortDir, range: Range<usize>) -> Vec<u32> {
        let end = range.end.min(self.ids.len());
        let start = range.start.min(end);
        (start..end)
            .filter_map(|pos| {
                let at = match dir {
                    SortDir::Desc if pos < self.known => self.known - 1 - pos,
                    _ => pos,
                };
                self.ids.get(at).copied()
            })
            .collect()
    }
}

/// Interned ids a filter accepts. `None` field = unconstrained; an empty set matches nothing.
fn compile(values: &[String], interner: &Interner) -> Option<Vec<u32>> {
    (!values.is_empty()).then(|| values.iter().filter_map(|v| interner.get(v)).collect())
}

/// Lowercases each `char` on its own. Unlike `str::to_lowercase` this has no context rule
/// (Greek final sigma), so a query is lowercased the same way as the text it is matched in.
fn simple_lowercase(s: &str) -> String {
    s.chars().flat_map(char::to_lowercase).collect()
}

struct TextMatcher {
    finder: memmem::Finder<'static>,
    buf: Vec<u8>,
}

impl TextMatcher {
    fn new(needle: &str) -> Self {
        Self {
            finder: memmem::Finder::new(simple_lowercase(needle).as_bytes()).into_owned(),
            buf: Vec::new(),
        }
    }

    fn matches(&mut self, message: &str) -> bool {
        self.buf.clear();
        if message.is_ascii() {
            self.buf
                .extend(message.bytes().map(|b| b.to_ascii_lowercase()));
        } else {
            let mut utf8 = [0_u8; 4];
            for c in message.chars().flat_map(char::to_lowercase) {
                self.buf
                    .extend_from_slice(c.encode_utf8(&mut utf8).as_bytes());
            }
        }
        self.finder.find(&self.buf).is_some()
    }
}

fn accepts(set: &Option<Vec<u32>>, value: u32) -> bool {
    set.as_ref()
        .is_none_or(|ids| value != ABSENT && ids.contains(&value))
}

impl Store {
    /// Rows matching `filter`, in ascending display order.
    pub fn filter(&self, filter: &Filter) -> FilterResult {
        let none = FilterResult {
            ids: Vec::new(),
            known: 0,
        };
        let channels = compile(&filter.channels, &self.channels);
        let providers = compile(&filter.providers, &self.providers);
        let hosts = compile(&filter.hosts, &self.hosts);
        // A constrained field whose values are all unknown matches nothing.
        if [&channels, &providers, &hosts]
            .iter()
            .any(|c| c.as_ref().is_some_and(Vec::is_empty))
        {
            return none;
        }
        let codes = (!filter.event_codes.is_empty()).then_some(&filter.event_codes);
        let levels: Option<Vec<u16>> = (!filter.levels.is_empty())
            .then(|| filter.levels.iter().map(|&l| u16::from(l)).collect());
        let mut text = filter
            .text
            .as_deref()
            .filter(|t| !t.is_empty())
            .map(TextMatcher::new);

        let candidates = match filter.time_range {
            None => self.order.as_slice(),
            Some(range) => self.rows_in_range(range),
        };
        let ids: Vec<u32> = candidates
            .iter()
            .copied()
            .filter(|&row| {
                let i = row as usize;
                let at = |col: &[u32]| col.get(i).copied().unwrap_or(ABSENT);
                codes.is_none_or(|c| {
                    let code = at(&self.event_code);
                    code != ABSENT && c.contains(&code)
                }) && accepts(&channels, at(&self.channel))
                    && accepts(&providers, at(&self.provider))
                    && accepts(&hosts, at(&self.host))
                    && levels
                        .as_ref()
                        .is_none_or(|l| self.level.get(i).is_some_and(|lv| l.contains(lv)))
                    && text.as_mut().is_none_or(|t| t.matches(self.message(i)))
            })
            .collect();
        // Known rows precede the rest in `order`, and filtering keeps that order.
        let known = ids.partition_point(|&row| {
            self.ts_status
                .get(row as usize)
                .is_some_and(|st| st.has_instant())
        });
        FilterResult { ids, known }
    }

    /// Slice of the time order holding rows with `from <= ts <= to` and a timestamp that has an instant.
    fn rows_in_range(&self, (from, to): (i64, i64)) -> &[u32] {
        let known = self.order.get(..self.known).unwrap_or_default();
        let ts = |row: &u32| {
            self.ts_utc_ns
                .get(*row as usize)
                .copied()
                .unwrap_or(i64::MIN)
        };
        let lo = known.partition_point(|r| ts(r) < from);
        let hi = known.partition_point(|r| ts(r) <= to);
        known.get(lo..hi.max(lo)).unwrap_or_default()
    }
}
