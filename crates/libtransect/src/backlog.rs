//! Queued rows indexed by position and by table. Removing a row takes it
//! out of both indexes, whether the writer takes it or another table evicts it.

use super::StoredRow;
use crate::TableDefinition;
use std::collections::{BTreeMap, BinaryHeap, VecDeque};

pub(super) type Name = (String, String);

pub(super) fn name(table: &TableDefinition) -> Name {
    (table.namespace.clone(), table.name.clone())
}

pub(super) struct Entry {
    pub(super) row: StoredRow,
    size: usize,
}

#[derive(Default)]
struct Occupancy {
    positions: VecDeque<i64>,
    bytes: usize,
}

impl Occupancy {
    fn units(&self, bytes: bool) -> usize {
        if bytes {
            self.bytes
        } else {
            self.positions.len()
        }
    }
}

#[derive(Default)]
pub(super) struct Backlog {
    rows: BTreeMap<i64, Entry>,
    tables: BTreeMap<Name, Occupancy>,
    bytes: usize,
}

#[derive(Clone, Copy)]
pub(super) struct Bounds {
    pub(super) rows: usize,
    pub(super) bytes: usize,
}

impl Backlog {
    pub(super) fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub(super) fn first(&self) -> Option<(i64, i64)> {
        self.rows
            .first_key_value()
            .map(|(pos, e)| (*pos, e.row.observed_time))
    }

    pub(super) fn depths(&self) -> impl Iterator<Item = (&Name, usize)> {
        self.tables
            .iter()
            .map(|(name, t)| (name, t.positions.len()))
    }

    fn can_fit(&self, size: usize, limit: Bounds) -> bool {
        self.rows.len() < limit.rows && size <= limit.bytes.saturating_sub(self.bytes)
    }

    fn fullest(&self, incoming: &Name, bytes: bool) -> bool {
        let own = self.tables.get(incoming).map_or(0, |t| t.units(bytes));
        self.tables.values().all(|t| t.units(bytes) <= own)
    }

    pub(super) fn make_room(
        &mut self,
        table: &TableDefinition,
        size: usize,
        limit: Bounds,
    ) -> Option<Vec<Entry>> {
        if self.can_fit(size, limit) {
            return Some(Vec::new());
        }
        let incoming = name(table);
        let bytes = size > limit.bytes.saturating_sub(self.bytes);
        if (bytes && self.fullest(&incoming, true))
            || (self.rows.len() >= limit.rows && self.fullest(&incoming, false))
        {
            return None;
        }
        // One eviction satisfies any row pressure. While more are needed
        // the byte limit is still exceeded, so the ranking unit stays valid.
        Some(self.evict(&incoming, size, limit, bytes))
    }

    fn evict(&mut self, incoming: &Name, size: usize, limit: Bounds, bytes: bool) -> Vec<Entry> {
        let mut donors: BinaryHeap<_> = self
            .tables
            .iter()
            .filter(|(n, _)| *n != incoming)
            .map(|(n, t)| (t.units(bytes), n.clone()))
            .collect();
        let mut evicted = Vec::new();
        while !self.can_fit(size, limit)
            && let Some((_, donor)) = donors.pop()
            && let Some(victim) = self.take_from(&donor)
        {
            evicted.push(victim);
            if let Some(t) = self.tables.get(&donor) {
                donors.push((t.units(bytes), donor));
            }
        }
        evicted
    }

    pub(super) fn insert(&mut self, row: StoredRow, size: usize) {
        let t = self.tables.entry(name(&row.table)).or_default();
        t.positions.push_back(row.position);
        t.bytes += size;
        self.bytes += size;
        self.rows.insert(row.position, Entry { row, size });
    }

    fn take_from(&mut self, table: &Name) -> Option<Entry> {
        let t = self.tables.get_mut(table)?;
        let pos = t.positions.pop_front()?;
        let entry = self.rows.remove(&pos)?;
        t.bytes -= entry.size;
        self.bytes -= entry.size;
        if t.positions.is_empty() {
            self.tables.remove(table);
        }
        Some(entry)
    }

    pub(super) fn batch(&mut self, limit: usize) -> Vec<StoredRow> {
        let mut bytes = 0usize;
        let mut rows = Vec::new();
        while rows.len() < 1024
            && let Some((_, e)) = self.rows.first_key_value()
        {
            if !rows.is_empty() && e.size > limit.saturating_sub(bytes) {
                break;
            }
            bytes += e.size;
            let table = name(&e.row.table);
            if let Some(entry) = self.take_from(&table) {
                rows.push(entry.row);
            }
        }
        rows
    }

    pub(super) fn losses(&self) -> impl Iterator<Item = (&TableDefinition, u64)> {
        self.tables.values().filter_map(|t| {
            let entry = self.rows.get(t.positions.front()?)?;
            Some((entry.row.table.as_ref(), t.positions.len() as u64))
        })
    }
}
