//! Collections: [`Counter`], [`Interval`], [`IntervalSet`], [`UnionFind`] (KIT.md §2).
//!
//! `DefaultMap` is not provided: Rust's `map.entry(k).or_default()` / `or_insert_with` covers it.

use super::hash::FastMap;
use std::hash::Hash;

/// A multiset: key → count.
#[derive(Debug, Clone)]
pub struct Counter<K: Hash + Eq> {
    counts: FastMap<K, i64>,
}

impl<K: Hash + Eq> Default for Counter<K> {
    fn default() -> Self {
        Counter { counts: FastMap::default() }
    }
}

impl<K: Hash + Eq> Counter<K> {
    pub fn new() -> Self {
        Self::default()
    }
    /// Add `n` (may be negative) to `k`'s count.
    pub fn add(&mut self, k: K, n: i64) {
        *self.counts.entry(k).or_insert(0) += n;
    }
    /// Add one.
    pub fn inc(&mut self, k: K) {
        self.add(k, 1);
    }
    /// The count (0 when absent).
    pub fn get(&self, k: &K) -> i64 {
        self.counts.get(k).copied().unwrap_or(0)
    }
    /// Number of distinct keys.
    pub fn len(&self) -> usize {
        self.counts.len()
    }
    pub fn is_empty(&self) -> bool {
        self.counts.is_empty()
    }
    /// Sum of all counts.
    pub fn total(&self) -> i64 {
        self.counts.values().sum()
    }
    pub fn iter(&self) -> impl Iterator<Item = (&K, &i64)> {
        self.counts.iter()
    }
    /// `(key, count)` sorted by count descending, then key ascending.
    pub fn most_common(&self) -> Vec<(K, i64)>
    where
        K: Ord + Clone,
    {
        let mut v: Vec<(K, i64)> = self.counts.iter().map(|(k, &c)| (k.clone(), c)).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        v
    }
}

impl<K: Hash + Eq> FromIterator<K> for Counter<K> {
    fn from_iter<I: IntoIterator<Item = K>>(iter: I) -> Self {
        let mut c = Counter::new();
        for k in iter {
            c.inc(k);
        }
        c
    }
}

impl<K: Hash + Eq> Extend<K> for Counter<K> {
    fn extend<I: IntoIterator<Item = K>>(&mut self, iter: I) {
        for k in iter {
            self.inc(k);
        }
    }
}

/// An inclusive integer interval `[lo, hi]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Interval {
    pub lo: i64,
    pub hi: i64,
}

impl Interval {
    pub fn new(lo: i64, hi: i64) -> Self {
        Interval { lo, hi }
    }
    /// `hi - lo + 1` (0 if empty).
    pub fn len(&self) -> i64 {
        (self.hi - self.lo + 1).max(0)
    }
    pub fn is_empty(&self) -> bool {
        self.hi < self.lo
    }
    pub fn contains(&self, x: i64) -> bool {
        self.lo <= x && x <= self.hi
    }
    pub fn intersect(&self, o: &Interval) -> Option<Interval> {
        let (lo, hi) = (self.lo.max(o.lo), self.hi.min(o.hi));
        (lo <= hi).then_some(Interval { lo, hi })
    }
    /// Sorted union; overlapping **or adjacent** intervals coalesce. Empty intervals are dropped.
    pub fn merge(list: &[Interval]) -> Vec<Interval> {
        let mut v: Vec<Interval> = list.iter().copied().filter(|i| !i.is_empty()).collect();
        v.sort();
        let mut out: Vec<Interval> = Vec::with_capacity(v.len());
        for i in v {
            match out.last_mut() {
                Some(last) if i.lo <= last.hi.saturating_add(1) => last.hi = last.hi.max(i.hi),
                _ => out.push(i),
            }
        }
        out
    }
}

impl From<(i64, i64)> for Interval {
    fn from((lo, hi): (i64, i64)) -> Self {
        Interval { lo, hi }
    }
}

/// A set of integers stored as sorted, disjoint, non-adjacent intervals.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IntervalSet {
    items: Vec<Interval>,
}

impl IntervalSet {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn add(&mut self, i: Interval) {
        if i.is_empty() {
            return;
        }
        self.items.push(i);
        self.items = Interval::merge(&self.items);
    }
    pub fn remove(&mut self, r: Interval) {
        if r.is_empty() {
            return;
        }
        let mut out = Vec::with_capacity(self.items.len() + 1);
        for &i in &self.items {
            if i.intersect(&r).is_none() {
                out.push(i);
                continue;
            }
            if i.lo < r.lo {
                out.push(Interval::new(i.lo, r.lo - 1));
            }
            if i.hi > r.hi {
                out.push(Interval::new(r.hi + 1, i.hi));
            }
        }
        self.items = out;
    }
    /// Number of integers in the set.
    pub fn total(&self) -> i64 {
        self.items.iter().map(Interval::len).sum()
    }
    pub fn contains(&self, x: i64) -> bool {
        let i = self.items.partition_point(|i| i.hi < x);
        self.items.get(i).is_some_and(|i| i.contains(x))
    }
    pub fn intervals(&self) -> &[Interval] {
        &self.items
    }
}

impl FromIterator<Interval> for IntervalSet {
    fn from_iter<I: IntoIterator<Item = Interval>>(iter: I) -> Self {
        IntervalSet { items: Interval::merge(&iter.into_iter().collect::<Vec<_>>()) }
    }
}

/// Disjoint-set union over `0..n` with path compression and union by size.
#[derive(Debug, Clone)]
pub struct UnionFind {
    parent: Vec<usize>,
    size: Vec<usize>,
    groups: usize,
}

impl UnionFind {
    pub fn new(n: usize) -> Self {
        UnionFind { parent: (0..n).collect(), size: vec![1; n], groups: n }
    }
    pub fn find(&mut self, x: usize) -> usize {
        let mut r = x;
        while self.parent[r] != r {
            r = self.parent[r];
        }
        let mut c = x;
        while self.parent[c] != r {
            let next = self.parent[c];
            self.parent[c] = r;
            c = next;
        }
        r
    }
    /// Merge the groups of `a` and `b`; true if they were separate.
    pub fn union(&mut self, a: usize, b: usize) -> bool {
        let (mut a, mut b) = (self.find(a), self.find(b));
        if a == b {
            return false;
        }
        if self.size[a] < self.size[b] {
            std::mem::swap(&mut a, &mut b);
        }
        self.parent[b] = a;
        self.size[a] += self.size[b];
        self.groups -= 1;
        true
    }
    /// Size of `x`'s group.
    pub fn size(&mut self, x: usize) -> usize {
        let r = self.find(x);
        self.size[r]
    }
    /// Number of groups.
    pub fn groups(&self) -> usize {
        self.groups
    }
    pub fn same(&mut self, a: usize, b: usize) -> bool {
        self.find(a) == self.find(b)
    }
    /// Sizes of all groups, descending.
    pub fn group_sizes(&mut self) -> Vec<usize> {
        let roots: Vec<usize> = (0..self.parent.len()).filter(|&i| self.find(i) == i).collect();
        let mut v: Vec<usize> = roots.into_iter().map(|i| self.size[i]).collect();
        v.sort_unstable_by(|a, b| b.cmp(a));
        v
    }
}
