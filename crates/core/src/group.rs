//! Counts of rows per value of one column over a [`FilterResult`].

use rustc_hash::FxHashMap;

use crate::filter::FilterResult;
use crate::store::{ABSENT, Interner, Store};

/// Column to group by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupKey {
    /// Raw EVTX level; the label is the decimal number, as `Filter::levels` takes it.
    Level,
    /// Event id; the label is the decimal number, as `Filter::event_codes` takes it.
    EventId,
    Channel,
    Provider,
    Computer,
    User,
}

/// Group sizes, largest first, ties by label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupCounts {
    /// At most `limit` groups.
    pub groups: Vec<(String, u64)>,
    /// Rows in the groups beyond `limit`.
    pub other: u64,
    /// Rows with no value in the column (not in `groups` or `other`).
    pub without_value: u64,
}

const NO_LEVEL: u16 = u16::MAX;

impl Store {
    /// Counts the rows of `result` per value of `key`, keeping the `limit` largest groups.
    /// One pass over the ids; transient memory is one counter per distinct value. A row id
    /// that is not in this store counts as without a value.
    pub fn group_counts(&self, result: &FilterResult, key: GroupKey, limit: usize) -> GroupCounts {
        let mut counts: FxHashMap<u32, u64> = FxHashMap::default();
        let mut without_value = 0_u64;
        let mut add = |value: Option<u32>| match value {
            Some(v) => *counts.entry(v).or_insert(0) += 1,
            None => without_value += 1,
        };
        let interned =
            |col: &[u32], row: u32| col.get(row as usize).copied().filter(|&v| v != ABSENT);
        for &row in &result.ids {
            add(match key {
                GroupKey::Level => self
                    .level
                    .get(row as usize)
                    .filter(|&&l| l != NO_LEVEL)
                    .map(|&l| u32::from(l)),
                GroupKey::EventId => interned(&self.event_code, row),
                GroupKey::Channel => interned(&self.channel, row),
                GroupKey::Provider => interned(&self.provider, row),
                GroupKey::Computer => interned(&self.host, row),
                GroupKey::User => interned(&self.user, row),
            });
        }
        let interner: Option<&Interner> = match key {
            GroupKey::Level | GroupKey::EventId => None,
            GroupKey::Channel => Some(&self.channels),
            GroupKey::Provider => Some(&self.providers),
            GroupKey::Computer => Some(&self.hosts),
            GroupKey::User => Some(&self.users),
        };
        let mut groups: Vec<(String, u64)> = counts
            .into_iter()
            .map(|(v, n)| {
                let label = match interner {
                    None => v.to_string(),
                    Some(i) => i.resolve(v).unwrap_or_default().to_string(),
                };
                (label, n)
            })
            .collect();
        groups.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let other = groups.iter().skip(limit).map(|g| g.1).sum();
        groups.truncate(limit);
        GroupCounts {
            groups,
            other,
            without_value,
        }
    }
}
