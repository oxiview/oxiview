//! Validated profiler spans, containment relationships and covered-time accounting.

use crate::Error;
use std::collections::{BTreeMap, HashMap};

/// A measured interval in microseconds from trace time zero.
#[derive(Clone, Debug, PartialEq)]
pub struct FlameSpan {
    /// Stable identifier used by focus and selection.
    pub id: String,
    /// Human-readable stack frame or operation.
    pub label: String,
    /// Categorical palette key.
    pub category: String,
    /// Root-relative call depth, starting at zero.
    pub depth: usize,
    /// Start time in microseconds.
    pub start_us: f64,
    /// Inclusive elapsed time in microseconds.
    pub duration_us: f64,
    /// Exclusive time in microseconds, derived when absent.
    pub self_us: Option<f64>,
    /// Optional inspector detail.
    pub detail: Option<String>,
}
impl FlameSpan {
    pub(super) fn end(&self) -> f64 {
        self.start_us + self.duration_us
    }
    pub(super) fn matches(&self, query: &str) -> bool {
        self.label.to_lowercase().contains(query) || self.category.to_lowercase().contains(query)
    }
}
/// Validated trace in input order with indexed frame relationships.
#[derive(Clone, Debug)]
pub struct FlameTrace {
    pub(super) spans: Vec<FlameSpan>,
    ids: HashMap<String, usize>,
    pub(super) category_slots: Vec<usize>,
    pub(super) parents: Vec<Option<usize>>,
    pub(super) children: Vec<Vec<usize>>,
    pub(super) roots: Vec<usize>,
    total: f64,
    depth: usize,
}
impl FlameTrace {
    /// Validates unique identifiers and finite nonnegative times, deriving missing exclusive times.
    ///
    /// # Errors
    /// Returns an error for duplicate identifiers, overflowing endpoints or invalid timing values.
    pub fn new(mut spans: Vec<FlameSpan>) -> Result<Self, Error> {
        let mut ids = HashMap::new();
        let mut categories = HashMap::new();
        let mut category_slots = Vec::with_capacity(spans.len());
        let mut levels = BTreeMap::<usize, Vec<usize>>::new();
        let mut total = 0.0_f64;
        let mut depth = 0;
        for (i, s) in spans.iter().enumerate() {
            if ![s.start_us, s.duration_us, s.end()]
                .into_iter()
                .all(|t| t.is_finite() && t >= 0.)
                || s.self_us
                    .is_some_and(|t| !t.is_finite() || t < 0. || t > s.duration_us)
            {
                return Err(Error::InvalidRange(s.id.clone()));
            }
            if ids.insert(s.id.clone(), i).is_some() {
                return Err(Error::InvalidData(format!("duplicate span {}", s.id)));
            }
            let next = categories.len();
            category_slots.push(*categories.entry(s.category.as_str()).or_insert(next));
            total = total.max(s.end());
            depth = depth.max(s.depth);
            levels.entry(s.depth).or_default().push(i);
        }
        for level in levels.values_mut() {
            level.sort_by(|&a, &b| spans[a].start_us.total_cmp(&spans[b].start_us));
        }
        let mut parents = vec![None; spans.len()];
        let mut children = vec![vec![]; spans.len()];
        let mut roots = vec![];
        for (&d, level) in &levels {
            let above = d.checked_sub(1).and_then(|key| levels.get(&key));
            for &i in level {
                let s = &spans[i];
                let parent = above.and_then(|indices| {
                    let n = indices.partition_point(|&j| spans[j].start_us <= s.start_us);
                    indices[..n]
                        .iter()
                        .rev()
                        .copied()
                        .find(|&j| spans[j].end() >= s.end())
                });
                parents[i] = parent;
                if let Some(j) = parent {
                    children[j].push(i);
                } else {
                    roots.push(i);
                }
            }
        }
        for (i, calls) in children.iter().enumerate() {
            if spans[i].self_us.is_none() {
                let covered = coverage(calls.iter().map(|&j| &spans[j]));
                spans[i].self_us = Some((spans[i].duration_us - covered).max(0.));
            }
        }
        roots.sort_by(|&a, &b| spans[a].start_us.total_cmp(&spans[b].start_us));
        Ok(Self {
            spans,
            ids,
            category_slots,
            parents,
            children,
            roots,
            total,
            depth,
        })
    }
    /// All spans, including derived exclusive times, in input order.
    pub fn spans(&self) -> &[FlameSpan] {
        &self.spans
    }
    /// Time from zero to the last span endpoint in microseconds.
    pub fn total_duration_us(&self) -> f64 {
        self.total
    }
    /// Largest zero-based depth (zero for empty traces).
    pub fn max_depth(&self) -> usize {
        self.depth
    }
    pub(super) fn index(&self, id: &str) -> Option<usize> {
        self.ids.get(id).copied()
    }
    /// Union of matching intervals in microseconds, counting nested matches once.
    pub fn matched_time_us(&self, query: &str) -> f64 {
        if query.is_empty() {
            return 0.;
        }
        let q = query.to_lowercase();
        let mut matches: Vec<_> = self.spans.iter().filter(|s| s.matches(&q)).collect();
        matches.sort_by(|a, b| a.start_us.total_cmp(&b.start_us));
        coverage(matches)
    }
}
fn coverage<'a>(ordered: impl IntoIterator<Item = &'a FlameSpan>) -> f64 {
    let mut covered = 0.;
    let mut end = 0.0_f64;
    for s in ordered {
        covered += (s.end() - end.max(s.start_us)).max(0.);
        end = end.max(s.end());
    }
    covered
}
