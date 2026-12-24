// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Which stretches of wall time already have a recording.

use std::collections::BTreeMap;

/// Merged, non-overlapping `[start, end)` ranges in UTC milliseconds.
#[derive(Debug, Clone, Default)]
pub struct Coverage {
    ranges: BTreeMap<i64, i64>,
}

impl Coverage {
    pub fn from_ranges(ranges: impl IntoIterator<Item = (i64, i64)>) -> Self {
        let mut c = Self::default();
        for (s, e) in ranges {
            c.add(s, e);
        }
        c
    }

    pub fn end(&self) -> Option<i64> {
        self.ranges.last_key_value().map(|(_, e)| *e)
    }

    pub fn add(&mut self, mut start: i64, mut end: i64) {
        if end <= start {
            return;
        }
        // Swallow every range that touches the new one.
        while let Some((&s, &e)) = self.ranges.range(..=end).next_back() {
            if e < start {
                break;
            }
            start = start.min(s);
            end = end.max(e);
            self.ranges.remove(&s);
        }
        self.ranges.insert(start, end);
    }

    pub fn remove(&mut self, start: i64, end: i64) {
        if end <= start {
            return;
        }
        while let Some((&s, &e)) = self.ranges.range(..end).next_back() {
            if e <= start {
                break;
            }
            self.ranges.remove(&s);
            if s < start {
                self.ranges.insert(s, start);
            }
            if e > end {
                self.ranges.insert(end, e);
            }
        }
    }

    /// The parts of `[start, end)` without a recording, in order.
    pub fn free_within(&self, start: i64, end: i64) -> Vec<(i64, i64)> {
        let mut out = Vec::new();
        if end <= start {
            return out;
        }
        let mut at = start;
        if let Some((_, &e)) = self.ranges.range(..=start).next_back() {
            at = at.max(e);
        }
        for (&s, &e) in self.ranges.range(start..end) {
            if s > at {
                out.push((at, s));
            }
            at = at.max(e);
        }
        if at < end {
            out.push((at, end));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_and_splits() {
        let mut c = Coverage::from_ranges([(0, 10), (20, 30), (10, 12)]);
        assert_eq!(c.free_within(0, 40), vec![(12, 20), (30, 40)]);
        c.add(12, 20);
        assert_eq!(c.free_within(-5, 31), vec![(-5, 0), (30, 31)]);
        c.remove(5, 25);
        assert_eq!(c.free_within(0, 30), vec![(5, 25)]);
        assert_eq!(c.end(), Some(30));
    }
}
