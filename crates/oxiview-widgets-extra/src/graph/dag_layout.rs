//! Deterministic layered placement and directed lineage queries.
use super::model::{bounds, reachable};
use oxiview_base::{Point, Rect, Size};
use std::collections::{BTreeMap, BTreeSet};

/// Forward flow axis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DagDirection {
    /// Layer columns with outputs on the right.
    #[default]
    LeftToRight,
    /// Layer rows with outputs at the bottom.
    TopToBottom,
}
impl DagDirection {
    pub(super) fn point(self, along: f64, across: f64) -> Point {
        match self {
            Self::LeftToRight => Point::new(along, across),
            Self::TopToBottom => Point::new(across, along),
        }
    }
    pub(super) fn axes(self, p: Point) -> (f64, f64) {
        match self {
            Self::LeftToRight => (p.x(), p.y()),
            Self::TopToBottom => (p.y(), p.x()),
        }
    }
}
/// Execution status displayed by a DAG card.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DagNodeStatus {
    /// Awaiting execution.
    #[default]
    Idle,
    /// Currently executing.
    Running,
    /// Completed successfully.
    Success,
    /// Completed with a warning.
    Warning,
    /// Execution failed.
    Error,
}
impl DagNodeStatus {
    /// Visible status abbreviation.
    pub const fn tag(self) -> &'static str {
        match self {
            Self::Idle => "IDLE",
            Self::Running => "RUN",
            Self::Success => "OK",
            Self::Warning => "WARN",
            Self::Error => "ERR",
        }
    }
    pub(super) fn theme(self) -> &'static str {
        match self {
            Self::Idle | Self::Running => "extra-badge",
            Self::Success => "extra-badge-ok",
            Self::Warning => "extra-badge-warn",
            Self::Error => "extra-badge-err",
        }
    }
}
/// One flowchart card.
#[derive(Clone, Debug, PartialEq)]
pub struct DagNode {
    /// Stable identifier.
    pub id: String,
    /// Visible heading.
    pub title: String,
    /// Secondary description.
    pub subtitle: Option<String>,
    /// Execution status.
    pub status: DagNodeStatus,
    /// Optional measured value.
    pub metric: Option<String>,
    /// Card dimensions in world points.
    pub size: Size,
}
impl DagNode {
    /// Creates an idle node with default dimensions.
    #[must_use]
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            subtitle: None,
            status: Default::default(),
            metric: None,
            size: Size::new(184., 64.),
        }
    }
    /// Sets the card subtitle.
    #[must_use]
    pub fn subtitle(mut self, value: impl Into<String>) -> Self {
        self.subtitle = Some(value.into());
        self
    }
    /// Sets the card metric.
    #[must_use]
    pub fn metric(mut self, value: impl Into<String>) -> Self {
        self.metric = Some(value.into());
        self
    }
    /// Sets the card size.
    #[must_use]
    pub fn size(mut self, value: Size) -> Self {
        self.size = value;
        self
    }
    /// Sets the card status.
    #[must_use]
    pub fn status(mut self, value: DagNodeStatus) -> Self {
        self.status = value;
        self
    }
}
/// Directed flowchart edge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DagEdge {
    /// Source identifier.
    pub from: String,
    /// Destination identifier.
    pub to: String,
    /// Optional caption.
    pub label: Option<String>,
    /// Whether to draw a streaming stroke.
    pub active: bool,
}
impl DagEdge {
    /// Creates an inactive directed edge.
    #[must_use]
    pub fn new(from: impl Into<String>, to: impl Into<String>) -> Self {
        Self {
            from: from.into(),
            to: to.into(),
            label: None,
            active: false,
        }
    }
    /// Sets the edge caption.
    #[must_use]
    pub fn label(mut self, value: impl Into<String>) -> Self {
        self.label = Some(value.into());
        self
    }
    /// Enables a dashed accent stroke.
    #[must_use]
    pub fn active(mut self, value: bool) -> Self {
        self.active = value;
        self
    }
}
/// World-space placement and bounds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DagLayout {
    /// Node rectangles keyed by identifier.
    pub positions: BTreeMap<String, Rect>,
    /// Union of the placed rectangles.
    pub bounds: Rect,
}
/// Includes the selected node, all its ancestors and all its descendants.
pub fn dag_lineage(selected: &str, edges: &[DagEdge]) -> BTreeSet<String> {
    let lineage = Lineage::new(selected, edges);
    lineage
        .ancestors
        .into_iter()
        .chain(lineage.descendants)
        .collect()
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Lineage {
    ancestors: BTreeSet<String>,
    descendants: BTreeSet<String>,
}
impl Lineage {
    pub(super) fn new(selected: &str, edges: &[DagEdge]) -> Self {
        let mut forward = BTreeMap::<_, Vec<_>>::new();
        let mut backward = BTreeMap::<_, Vec<_>>::new();
        for e in edges {
            forward
                .entry(e.from.as_str())
                .or_default()
                .push(e.to.as_str());
            backward
                .entry(e.to.as_str())
                .or_default()
                .push(e.from.as_str());
        }

        Self {
            ancestors: reachable(selected, &backward)
                .into_iter()
                .map(str::to_owned)
                .collect(),
            descendants: reachable(selected, &forward)
                .into_iter()
                .map(str::to_owned)
                .collect(),
        }
    }
    pub(super) fn contains(&self, id: &str) -> bool {
        self.ancestors.contains(id) || self.descendants.contains(id)
    }
    pub(super) fn follows(&self, e: &DagEdge) -> bool {
        self.ancestors.contains(&e.to) || self.descendants.contains(&e.from)
    }
}
struct Layers {
    groups: Vec<Vec<usize>>,
    incoming: Vec<Vec<usize>>,
    outgoing: Vec<Vec<usize>>,
}
impl Layers {
    fn new(nodes: &[DagNode], edges: &[DagEdge]) -> Self {
        let index: BTreeMap<_, _> = nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.id.as_str(), i))
            .collect();
        let mut incoming = vec![vec![]; nodes.len()];
        let mut outgoing = incoming.clone();
        for e in edges {
            if let (Some(&a), Some(&b)) = (index.get(e.from.as_str()), index.get(e.to.as_str()))
                && a != b
            {
                outgoing[a].push(b);
                incoming[b].push(a);
            }
        }
        let mut degree: Vec<_> = incoming.iter().map(Vec::len).collect();
        let mut pending: BTreeSet<_> = (0..nodes.len()).collect();
        let mut ready: BTreeSet<_> = pending
            .iter()
            .copied()
            .filter(|i| degree[*i] == 0)
            .collect();
        let mut ranks = vec![0; nodes.len()];
        let mut groups = Vec::<Vec<usize>>::new();
        // When a cycle blocks Kahn's queue, cut incoming edges of the first remaining node.
        while let Some(i) = ready.pop_first().or_else(|| pending.first().copied()) {
            pending.remove(&i);
            groups.resize_with(groups.len().max(ranks[i] + 1), Vec::new);
            groups[ranks[i]].push(i);
            for &j in outgoing[i].iter().filter(|j| pending.contains(j)) {
                ranks[j] = ranks[j].max(ranks[i] + 1);
                degree[j] -= 1;
                if degree[j] == 0 {
                    ready.insert(j);
                }
            }
        }
        Self {
            groups,
            incoming,
            outgoing,
        }
    }
    fn sweep(&mut self, reverse: bool) {
        let mut order: Vec<_> = (0..self.groups.len()).collect();
        if reverse {
            order.reverse();
        }
        let links = if reverse {
            &self.outgoing
        } else {
            &self.incoming
        };
        let mut placed = vec![None; links.len()];
        for layer in order {
            let group = &mut self.groups[layer];
            let scores: BTreeMap<_, _> = group
                .iter()
                .enumerate()
                .map(|(rank, &id)| {
                    let (sum, count) = links[id]
                        .iter()
                        .filter_map(|&j| placed[j])
                        .fold((0., 0usize), |(s, c), v| (s + v, c + 1));
                    (
                        id,
                        if count > 0 {
                            sum / count as f64
                        } else {
                            rank as f64
                        },
                    )
                })
                .collect();
            group.sort_by(|a, b| scores[a].total_cmp(&scores[b]));
            for (i, &id) in group.iter().enumerate() {
                placed[id] = Some(i as f64);
            }
        }
    }
}
/// Places nodes in directed layers, reducing crossings with two barycentric sweeps.
/// Returned rectangles and both gaps are in world-space logical points. In left-to-right
/// layout, `layer_gap` separates layers horizontally and `node_gap` separates nodes
/// vertically within each layer. Top-to-bottom layout swaps those axes.
/// Negative and non-finite gaps are treated as zero.
pub fn compute_dag_layout(
    nodes: &[DagNode],
    edges: &[DagEdge],
    direction: DagDirection,
    layer_gap: f64,
    node_gap: f64,
) -> DagLayout {
    let nonnegative = |v: f64| if v.is_finite() { v.max(0.) } else { 0. };
    let mut layers = Layers::new(nodes, edges);
    layers.sweep(false);
    layers.sweep(true);
    let axes = |i: usize| {
        let size = nodes[i].size;
        direction.axes(Point::new(
            nonnegative(size.width()),
            nonnegative(size.height()),
        ))
    };
    let gap = nonnegative(node_gap);
    let spans: Vec<f64> = layers
        .groups
        .iter()
        .map(|g| g.iter().map(|&i| axes(i).1).sum::<f64>() + gap * g.len().saturating_sub(1) as f64)
        .collect();
    let widest = spans.iter().copied().fold(0., f64::max);
    let mut along = 0.;
    let mut positions = BTreeMap::new();
    for (group, span) in layers.groups.iter().zip(spans) {
        let depth = group.iter().map(|&i| axes(i).0).fold(0., f64::max);
        let mut across = (widest - span) * 0.5;
        for &i in group {
            let (a, b) = axes(i);
            let dim = direction.point(a, b);
            positions.insert(
                nodes[i].id.clone(),
                Rect::from_origin_size(
                    direction.point(along + (depth - a) * 0.5, across),
                    Size::new(dim.x(), dim.y()),
                ),
            );
            across += b + gap;
        }
        along += depth + nonnegative(layer_gap);
    }
    DagLayout {
        bounds: bounds(positions.values().copied()),
        positions,
    }
}
