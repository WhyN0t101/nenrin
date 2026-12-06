//! Scan-based filters over a [`Store`]. AND across fields, OR within a field; an empty field
//! is no constraint.
//!
//! Case-insensitive text search runs on all cores and needs no index. An ASCII message is
//! searched in place for an ASCII needle, anchored on the needle's rarest byte; any other
//! message is lowercased into a per-thread buffer and searched with `memchr::memmem`. Both
//! indexes measured in P1 break the 1.5 GiB gate at 5M rows: a lowercased arena copy adds
//! about 1.1 GB and a token index about 530 MB of postings.

use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};

use memchr::memmem;
use rayon::prelude::*;

use crate::store::{ABSENT, Interner, Store};

/// The constraints a row must satisfy; built by the filter form or a pivot, taken by every scan
/// and recorded in the export manifest.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Filter {
    /// Inclusive `(from, to)` in ns UTC. Rows whose status is `Unknown` or `OutOfRange` never match a range.
    pub time_range: Option<(i64, i64)>,
    pub event_codes: Vec<u32>,
    pub channels: Vec<String>,
    pub providers: Vec<String>,
    pub hosts: Vec<String>,
    pub users: Vec<String>,
    pub levels: Vec<u8>,
    /// Case-insensitive substring of the message; empty means no constraint. Case-insensitive
    /// means simple Unicode lowercase per `char`, not full case folding: `ß` does not match
    /// `ss` and `İ` lowercases to `i` plus a combining dot.
    pub text: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// Display order of the known-time prefix.
pub enum SortDir {
    Asc,
    Desc,
}

/// Matching row ids in ascending display order: known timestamps by time, then the rest by row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterResult {
    pub(crate) ids: Vec<u32>,
    /// `ids[..known]` have a known timestamp.
    pub(crate) known: usize,
}

impl FilterResult {
    /// Number of matching rows.
    pub fn count(&self) -> usize {
        self.ids.len()
    }

    /// All ids in display order for `dir`.
    pub fn ids(&self, dir: SortDir) -> Vec<u32> {
        self.rows(dir, 0..self.ids.len())
    }

    /// Row id at display position `pos` for `dir`, or `None` past the end. Allocates nothing.
    pub fn get(&self, dir: SortDir, pos: usize) -> Option<u32> {
        let at = match dir {
            SortDir::Desc if pos < self.known => self.known - 1 - pos,
            _ => pos,
        };
        self.ids.get(at).copied()
    }

    /// Page of ids at display positions `range` (clamped) for `dir`. Descending reverses only
    /// the known prefix; rows without a known timestamp stay last, in row order.
    pub fn rows(&self, dir: SortDir, range: Range<usize>) -> Vec<u32> {
        let end = range.end.min(self.ids.len());
        let start = range.start.min(end);
        (start..end).filter_map(|pos| self.get(dir, pos)).collect()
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

#[derive(Clone)]
/// Reusable substring matcher; the buffer is per thread so parallel scans do not allocate
/// per row.
struct TextMatcher {
    finder: memmem::Finder<'static>,
    /// Lowercased needle and the index of its rarest byte, when the needle is ASCII.
    ascii: Option<(Vec<u8>, usize)>,
    buf: Vec<u8>,
}

/// Index of the byte of `needle` least likely in event text, so that it anchors few
/// candidate positions. Letters are ranked by English frequency, rarest last; spaces are
/// the most common byte and other symbols sit mid-table.
fn rarest_byte(needle: &[u8]) -> usize {
    const BY_FREQUENCY: &[u8] = b"etaoinshrdlcumwfgypbvkjxqz";
    let rank = |b: u8| match b {
        b' ' => 0,
        b'a'..=b'z' => BY_FREQUENCY
            .iter()
            .position(|&f| f == b)
            .map_or(0, |p| p + 1),
        _ => 13,
    };
    (0..needle.len())
        .max_by_key(|&i| needle.get(i).map_or(0, |&b| rank(b)))
        .unwrap_or(0)
}

impl TextMatcher {
    /// Builds the lowercase needle and the ASCII fast path.
    fn new(needle: &str) -> Self {
        let lower = simple_lowercase(needle);
        let ascii = lower.is_ascii().then(|| {
            let bytes = lower.as_bytes().to_vec();
            let anchor = rarest_byte(&bytes);
            (bytes, anchor)
        });
        Self {
            finder: memmem::Finder::new(lower.as_bytes()).into_owned(),
            ascii,
            buf: Vec::new(),
        }
    }

    /// Case-insensitive substring test; ASCII messages are scanned in place.
    fn matches(&mut self, message: &str) -> bool {
        if message.is_ascii() {
            // The lowercase of ASCII text is ASCII, so a non-ASCII needle cannot occur in it.
            return self.ascii.as_ref().is_some_and(|(needle, anchor)| {
                ascii_contains(message.as_bytes(), needle, *anchor)
            });
        }
        self.buf.clear();
        lowercase_into(&mut self.buf, message);
        self.finder.find(&self.buf).is_some()
    }
}

/// Appends [`simple_lowercase`] of `s` to `buf`. ASCII runs are lowercased in bulk; only the
/// other characters are decoded one by one.
fn lowercase_into(buf: &mut Vec<u8>, s: &str) {
    let mut utf8 = [0_u8; 4];
    let mut rest = s;
    while !rest.is_empty() {
        let run = rest
            .bytes()
            .position(|b| !b.is_ascii())
            .unwrap_or(rest.len());
        // An ASCII byte is always a char boundary, so both halves exist.
        let (ascii, tail) = (rest.get(..run).unwrap_or(""), rest.get(run..).unwrap_or(""));
        let start = buf.len();
        buf.extend_from_slice(ascii.as_bytes());
        if let Some(added) = buf.get_mut(start..) {
            added.make_ascii_lowercase();
        }
        let mut chars = tail.chars();
        if let Some(c) = chars.next() {
            for l in c.to_lowercase() {
                buf.extend_from_slice(l.encode_utf8(&mut utf8).as_bytes());
            }
        }
        rest = chars.as_str();
    }
}

/// Whether ASCII `hay` contains lowercase ASCII `needle`, ignoring ASCII case, without
/// copying `hay`: find each case of the anchor byte, then compare the window around it.
fn ascii_contains(hay: &[u8], needle: &[u8], anchor: usize) -> bool {
    let Some(&a) = needle.get(anchor) else {
        return true; // empty needle
    };
    let window = |p: usize| {
        p.checked_sub(anchor)
            .and_then(|start| hay.get(start..start.checked_add(needle.len())?))
            .is_some_and(|w| w.eq_ignore_ascii_case(needle))
    };
    let upper = a.to_ascii_uppercase();
    if upper == a {
        memchr::memchr_iter(a, hay).any(window)
    } else {
        memchr::memchr2_iter(a, upper, hay).any(window)
    }
}

/// Whether a constrained field accepts `value`; `None` is unconstrained and `ABSENT` never
/// matches.
fn accepts(set: &Option<Vec<u32>>, value: u32) -> bool {
    set.as_ref()
        .is_none_or(|ids| value != ABSENT && ids.contains(&value))
}

impl Store {
    /// Rows matching `filter`, in ascending display order.
    pub fn filter(&self, filter: &Filter) -> FilterResult {
        self.filter_cancellable(filter, &AtomicBool::new(false))
            .unwrap_or_else(|| FilterResult {
                ids: Vec::new(),
                known: 0,
            })
    }

    /// Like [`Store::filter`], and stops once `cancel` is set: the flag is read before each
    /// block of 4096 candidate rows, so a cancelled scan returns `None` after at most one more
    /// block per thread instead of finishing the whole set.
    pub fn filter_cancellable(&self, filter: &Filter, cancel: &AtomicBool) -> Option<FilterResult> {
        let none = FilterResult {
            ids: Vec::new(),
            known: 0,
        };
        let channels = compile(&filter.channels, &self.channels);
        let providers = compile(&filter.providers, &self.providers);
        let hosts = compile(&filter.hosts, &self.hosts);
        let users = compile(&filter.users, &self.users);
        // A constrained field whose values are all unknown matches nothing.
        if [&channels, &providers, &hosts, &users]
            .iter()
            .any(|c| c.as_ref().is_some_and(Vec::is_empty))
        {
            return Some(none);
        }
        let codes = (!filter.event_codes.is_empty()).then_some(&filter.event_codes);
        let levels: Option<Vec<u16>> = (!filter.levels.is_empty())
            .then(|| filter.levels.iter().map(|&l| u16::from(l)).collect());
        let text = filter
            .text
            .as_deref()
            .filter(|t| !t.is_empty())
            .map(TextMatcher::new);

        let candidates = match filter.time_range {
            None => self.order.as_slice(),
            Some(range) => self.rows_in_range(range),
        };
        let facets = |row: u32| {
            let i = row as usize;
            let at = |col: &[u32]| col.get(i).copied().unwrap_or(ABSENT);
            codes.is_none_or(|c| {
                let code = at(&self.event_code);
                code != ABSENT && c.contains(&code)
            }) && accepts(&channels, at(&self.channel))
                && accepts(&providers, at(&self.provider))
                && accepts(&hosts, at(&self.host))
                && accepts(&users, at(&self.user))
                && levels
                    .as_ref()
                    .is_none_or(|l| self.level.get(i).is_some_and(|lv| l.contains(lv)))
        };
        // Only text search pays for threads; the facet scan alone is faster on one (P1
        // measures). Collecting the chunks in index order keeps candidate order.
        let cancelled = || cancel.load(Ordering::Relaxed);
        let ids: Vec<u32> = match text {
            None => {
                let mut ids = Vec::new();
                for block in candidates.chunks(4096) {
                    if cancelled() {
                        return None;
                    }
                    ids.extend(block.iter().copied().filter(|&r| facets(r)));
                }
                ids
            }
            Some(text) => candidates
                .par_chunks(4096)
                .map_init(
                    || text.clone(),
                    |text, chunk| {
                        if cancelled() {
                            return Vec::new();
                        }
                        chunk
                            .iter()
                            .copied()
                            .filter(|&r| facets(r) && text.matches(self.message(r as usize)))
                            .collect::<Vec<u32>>()
                    },
                )
                .collect::<Vec<_>>()
                .concat(),
        };
        if cancelled() {
            return None;
        }
        // Known rows precede the rest in `order`, and filtering keeps that order.
        let known = ids.partition_point(|&row| {
            self.ts_status
                .get(row as usize)
                .is_some_and(|st| st.has_instant())
        });
        Some(FilterResult { ids, known })
    }

    /// Display position of row `id` within `result` for `dir`, or `None` when `result` does not
    /// hold it. `result` must come from this store's [`Store::filter`]. Binary search on the
    /// display keys, so it allocates nothing and costs O(log n).
    pub fn position_of(&self, result: &FilterResult, id: u32, dir: SortDir) -> Option<usize> {
        let has_instant = self.ts_status.get(id as usize)?.has_instant();
        let (known, rest) = result.ids.split_at_checked(result.known)?;
        if !has_instant {
            // Rows without an instant follow the known ones in row order, in both directions.
            let at = rest.partition_point(|&r| r < id);
            return (rest.get(at) == Some(&id)).then_some(result.known + at);
        }
        let key = |r: u32| (self.ts_utc_ns.get(r as usize).copied(), r);
        let at = known.partition_point(|&r| key(r) < key(id));
        if known.get(at) != Some(&id) {
            return None;
        }
        match dir {
            SortDir::Asc => Some(at),
            SortDir::Desc => result.known.checked_sub(at + 1),
        }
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
