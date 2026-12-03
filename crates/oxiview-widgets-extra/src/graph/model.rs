//! Workflow nodes, typed endpoints and deterministic document edits.
use oxiview_base::{Point, Rect, Size};
use std::collections::{BTreeMap, BTreeSet};

/// Payload accepted or produced by a workflow port.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PortType {
    /// Flow payload.
    Flow,
    /// Tensor payload.
    Tensor,
    /// Text payload.
    Text,
    /// Number payload.
    Number,
    /// Boolean payload.
    Boolean,
    /// Json payload.
    Json,
    /// Any payload.
    Any,
}
impl PortType {
    /// Stable categorical palette slot.
    pub const fn palette_slot(self) -> usize {
        self as usize
    }
    /// Short visible type annotation.
    pub const fn tag(self) -> &'static str {
        ["FLW", "TSR", "TXT", "NUM", "BLN", "JSN", "ANY"][self.palette_slot()]
    }
    /// Whether a connection can carry values between these two types.
    pub fn compatible(self, other: Self) -> bool {
        self == other || self == Self::Any || other == Self::Any
    }
}
/// Named endpoint on a node.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GraphPort {
    /// Stable local identifier.
    pub id: String,
    /// Visible name.
    pub label: String,
    /// Payload type.
    pub port_type: PortType,
}
impl GraphPort {
    /// Creates a typed port.
    #[must_use]
    pub fn new(id: impl Into<String>, label: impl Into<String>, port_type: PortType) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            port_type,
        }
    }
}
/// A retained workflow card in world coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct GraphNode {
    /// Stable node identifier.
    pub id: String,
    /// Visible header.
    pub title: String,
    /// Top left world position.
    pub origin: Point,
    /// Card dimensions.
    pub size: Size,
    /// Optional category badge.
    pub kind_badge: Option<String>,
    /// Categorical header accent.
    pub accent_slot: usize,
    /// Left-hand ports in display order.
    pub inputs: Vec<GraphPort>,
    /// Right-hand ports in display order.
    pub outputs: Vec<GraphPort>,
}
impl GraphNode {
    /// Creates a 224 by 148 point card.
    #[must_use]
    pub fn new(id: impl Into<String>, title: impl Into<String>, origin: Point) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            origin,
            size: Size::new(224., 148.),
            kind_badge: None,
            accent_slot: 0,
            inputs: vec![],
            outputs: vec![],
        }
    }
    /// Sets the header badge.
    #[must_use]
    pub fn kind_badge(mut self, value: impl Into<String>) -> Self {
        self.kind_badge = Some(value.into());
        self
    }
    /// Sets the card dimensions.
    #[must_use]
    pub fn size(mut self, value: Size) -> Self {
        self.size = value;
        self
    }
    /// Sets the header accent slot.
    #[must_use]
    pub fn accent_slot(mut self, value: usize) -> Self {
        self.accent_slot = value;
        self
    }
    /// Sets the input ports.
    #[must_use]
    pub fn inputs(mut self, value: Vec<GraphPort>) -> Self {
        self.inputs = value;
        self
    }
    /// Sets the output ports.
    #[must_use]
    pub fn outputs(mut self, value: Vec<GraphPort>) -> Self {
        self.outputs = value;
        self
    }
    pub(super) fn rect(&self) -> Rect {
        Rect::from_origin_size(self.origin, self.size)
    }
    pub(super) fn anchor(&self, index: usize, output: bool) -> Point {
        Point::new(
            self.origin.x() + if output { self.size.width() } else { 0. },
            self.origin.y() + HEADER + ROW * (index as f64 + 0.5),
        )
    }
}
pub(super) const HEADER: f64 = 32.;
pub(super) const ROW: f64 = 24.;
/// Directed connection from one output to one input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphWire {
    /// Source node identifier.
    pub from_node: String,
    /// Source output identifier.
    pub from_port: String,
    /// Destination node identifier.
    pub to_node: String,
    /// Destination input identifier.
    pub to_port: String,
}
impl GraphWire {
    /// Identifies both endpoints of a directed connection.
    #[must_use]
    pub fn new(
        from_node: impl Into<String>,
        from_port: impl Into<String>,
        to_node: impl Into<String>,
        to_port: impl Into<String>,
    ) -> Self {
        Self {
            from_node: from_node.into(),
            from_port: from_port.into(),
            to_node: to_node.into(),
            to_port: to_port.into(),
        }
    }
}
/// Nodes and connections in stable display order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GraphDocument {
    nodes: Vec<GraphNode>,
    wires: Vec<GraphWire>,
}
impl GraphDocument {
    /// Imports nodes and wires, applying the same validation as interactive connections.
    #[must_use]
    pub fn new(mut nodes: Vec<GraphNode>, wires: Vec<GraphWire>) -> Self {
        let mut unique = BTreeSet::new();
        nodes.retain(|n| unique.insert(n.id.clone()));
        let mut doc = Self {
            nodes,
            wires: vec![],
        };
        for w in wires {
            doc.connect(&w.from_node, &w.from_port, &w.to_node, &w.to_port);
        }
        doc
    }
    /// Nodes in paint order.
    pub fn nodes(&self) -> &[GraphNode] {
        &self.nodes
    }
    /// Wires in paint order.
    pub fn wires(&self) -> &[GraphWire] {
        &self.wires
    }
    /// Finds a node by stable identifier.
    pub fn node(&self, id: &str) -> Option<&GraphNode> {
        self.nodes.iter().find(|n| n.id == id)
    }
    /// Tests endpoint existence, direction, payload and directed acyclicity.
    pub fn can_connect(&self, a: &str, p: &str, b: &str, q: &str) -> bool {
        let Some(out) = self
            .node(a)
            .and_then(|n| n.outputs.iter().find(|v| v.id == p))
        else {
            return false;
        };
        let Some(input) = self
            .node(b)
            .and_then(|n| n.inputs.iter().find(|v| v.id == q))
        else {
            return false;
        };
        if a == b
            || !out.port_type.compatible(input.port_type)
            || self
                .wires
                .iter()
                .any(|w| w.from_node == a && w.from_port == p && w.to_node == b && w.to_port == q)
        {
            return false;
        }
        let mut next: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for w in &self.wires {
            next.entry(&w.from_node).or_default().push(&w.to_node);
        }
        !reachable(b, &next).contains(a)
    }
    /// Connects valid endpoints, replacing the previous source of the input.
    pub fn connect(&mut self, a: &str, p: &str, b: &str, q: &str) -> bool {
        if !self.can_connect(a, p, b, q) {
            return false;
        }
        self.wires.retain(|w| w.to_node != b || w.to_port != q);
        self.wires.push(GraphWire::new(a, p, b, q));
        true
    }
    /// Removes the indexed wire.
    pub fn disconnect_wire(&mut self, index: usize) -> bool {
        if index >= self.wires.len() {
            return false;
        }
        self.wires.remove(index);
        true
    }
    /// Removes all wires incident to the named port and returns their count.
    pub fn disconnect_port(&mut self, id: &str, port: &str) -> usize {
        let len = self.wires.len();
        self.wires.retain(|w| {
            !(w.from_node == id && w.from_port == port || w.to_node == id && w.to_port == port)
        });
        len - self.wires.len()
    }
    /// Translates selected origins and optionally rounds them to a positive world grid.
    pub fn move_nodes(&mut self, ids: &BTreeSet<String>, delta_world: Point, snap: Option<f64>) {
        let coord = |at: f64, d: f64| {
            let v = at + d;
            let result = snap
                .filter(|s| s.is_finite() && *s > 0.)
                .map_or(v, |s| (v / s).round() * s);
            if result.is_finite() { result } else { at }
        };
        for n in self.nodes.iter_mut().filter(|n| ids.contains(&n.id)) {
            n.origin = Point::new(
                coord(n.origin.x(), delta_world.x()),
                coord(n.origin.y(), delta_world.y()),
            );
        }
    }
    /// Removes selected nodes and their incident wires.
    pub fn remove_nodes(&mut self, ids: &BTreeSet<String>) {
        self.nodes.retain(|n| !ids.contains(&n.id));
        self.wires
            .retain(|w| !ids.contains(&w.from_node) && !ids.contains(&w.to_node));
    }
    /// Bounding rectangle of all cards.
    pub fn world_bounds(&self) -> Rect {
        bounds(self.nodes.iter().map(GraphNode::rect))
    }
    /// World anchor of the named input port.
    pub fn input_port_world_pos(&self, id: &str, port: &str) -> Option<Point> {
        let n = self.node(id)?;
        Some(n.anchor(n.inputs.iter().position(|p| p.id == port)?, false))
    }
    /// World anchor of the named output port.
    pub fn output_port_world_pos(&self, id: &str, port: &str) -> Option<Point> {
        let n = self.node(id)?;
        Some(n.anchor(n.outputs.iter().position(|p| p.id == port)?, true))
    }
}
pub(super) fn bounds(rects: impl Iterator<Item = Rect>) -> Rect {
    rects
        .reduce(|a, b| {
            let [x, y, r, s] = a.edges();
            let [l, t, u, v] = b.edges();
            Rect::new(x.min(l), y.min(t), r.max(u), s.max(v))
        })
        .unwrap_or_default()
}
pub(super) fn reachable<'a>(
    start: &'a str,
    next: &BTreeMap<&str, Vec<&'a str>>,
) -> BTreeSet<&'a str> {
    let mut seen = BTreeSet::new();
    let mut stack = vec![start];
    while let Some(id) = stack.pop() {
        if seen.insert(id)
            && let Some(children) = next.get(id)
        {
            stack.extend(children);
        }
    }
    seen
}
