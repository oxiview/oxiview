//! Read-only inspection snapshots, geometric picking, and top-most highlight state.
//!
//! All inspection queries run on the owning window thread (`!Send`) and read only
//! committed geometry, style, semantic, and interaction state without scheduling
//! frames or triggering layout or painting.

mod highlight;

use super::{
    Node, NodeId, SemanticRole, UiDiagnostics, UiError, UiTree, View, interaction::ArmedInput,
};
use oxiview_base::{Point, Rect, Size};
use oxiview_layout::LayoutBox;
use oxiview_style::{Display, Edges, FlexDirection, Length, Overflow};
use std::collections::HashSet;

/// Options controlling what [`UiTree::inspect`] captures from committed tree state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[must_use]
pub struct InspectOptions {
    /// Include nodes suppressed by `hidden` or [`Display::None`] after visible paint-order nodes.
    pub include_hidden: bool,
    /// Optional inclusive maximum structural depth (`0` = root only).
    pub max_depth: Option<usize>,
}

impl InspectOptions {
    /// Includes or excludes suppressed nodes from the snapshot.
    pub const fn with_hidden(mut self, include_hidden: bool) -> Self {
        self.include_hidden = include_hidden;
        self
    }

    /// Limits captured nodes to those at or above `max_depth` (`0` = root only).
    pub const fn with_max_depth(mut self, max_depth: Option<usize>) -> Self {
        self.max_depth = max_depth;
        self
    }
}

/// Structural and content classification of a retained UI node in an [`InspectSnapshot`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InspectNodeKind {
    /// Persistent root of the UI tree.
    Root,
    /// Ordinary layout and styling box.
    Container,
    /// Retained text paragraph node.
    Text,
    /// Retained editable text node.
    Editor,
    /// Scrollable viewport container.
    ScrollViewport,
    /// Overlay surface root.
    Overlay,
    /// External GPU texture consumer node.
    ExternalTexture,
    /// Hosted native child view node.
    NativeView,
    /// Window underlay surface node.
    Underlay,
}

impl InspectNodeKind {
    /// Returns a lowercase canonical name for display in developer tooling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Root => "root",
            Self::Container => "container",
            Self::Text => "text",
            Self::Editor => "editor",
            Self::ScrollViewport => "scroll-viewport",
            Self::Overlay => "overlay",
            Self::ExternalTexture => "external-texture",
            Self::NativeView => "native-view",
            Self::Underlay => "underlay",
        }
    }
}

/// Committed box-model geometry of a node in logical window coordinates.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BoxModel {
    /// Resolved outer margin edges in logical points (may be negative).
    pub margin: Edges<f64>,
    /// Resolved border widths in logical points.
    pub border: Edges<f64>,
    /// Resolved padding widths in logical points.
    pub padding: Edges<f64>,
    /// Inner content-box rectangle in logical window coordinates.
    pub content: Rect,
}

impl BoxModel {
    /// Returns the padding-box rectangle derived by insetting `bounds` by `border`.
    pub fn padding_rect(&self, bounds: Rect) -> Rect {
        inset_rect(bounds, self.border)
    }

    /// Returns the margin-box rectangle derived by expanding `bounds` by `margin`.
    pub fn margin_rect(&self, bounds: Rect) -> Rect {
        expand_rect(bounds, self.margin)
    }
}

/// Summary of committed layout and visual properties for one inspected node.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InspectStyleSummary {
    /// Layout family (`Flex`, `Grid`, `Block`, `None`).
    pub display: Display,
    /// Flex main-axis direction.
    pub flex_direction: FlexDirection,
    /// Preferred border-box width.
    pub width: Length,
    /// Preferred border-box height.
    pub height: Length,
    /// Minimum border-box width.
    pub min_width: Length,
    /// Minimum border-box height.
    pub min_height: Length,
    /// Maximum border-box width.
    pub max_width: Length,
    /// Maximum border-box height.
    pub max_height: Length,
    /// Overflow clipping behavior.
    pub overflow: Overflow,
    /// Optional stacking level (`None` is auto).
    pub z_index: Option<i32>,
    /// Whether this node is a compositing layer / repaint boundary root.
    pub repaint_boundary: bool,
    /// Effective group opacity in `[0.0, 1.0]`.
    pub opacity: f64,
}

/// Effective interaction and semantic state flags of an inspected node.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent inspector state flags mirroring InteractionState"
)]
pub struct InspectStateFlags {
    /// Node is on the effective pointer hover path.
    pub hovered: bool,
    /// Node is currently armed for pointer or keyboard activation.
    pub pressed: bool,
    /// Node holds logical focus in this tree.
    pub focused: bool,
    /// Node or an ancestor is disabled.
    pub disabled: bool,
    /// Node's retained semantics mark it as selected.
    pub selected: bool,
}

/// Plain-data observation of one live UI node in paint order.
#[derive(Clone, Debug, PartialEq)]
pub struct InspectNode {
    /// Stable retained node identity.
    pub id: NodeId,
    /// Structural parent, or `None` for the root.
    pub parent: Option<NodeId>,
    /// Zero-based structural depth from the root (`0` for root).
    pub depth: usize,
    /// Structural and content classification of the node.
    pub kind: InspectNodeKind,
    /// Optional debug name or theme widget role.
    pub debug_name: Option<String>,
    /// Retained semantic role, if semantics are attached.
    pub semantic_role: Option<SemanticRole>,
    /// Retained accessible name/label, if semantics define a non-empty label.
    pub semantic_name: Option<String>,
    /// Committed border box in logical window coordinates after enclosing scroll offsets.
    pub bounds: Rect,
    /// Committed box-model edges and inner content box in logical window coordinates.
    pub box_model: BoxModel,
    /// Summary of key layout and visual style properties.
    pub style: InspectStyleSummary,
    /// Effective interaction and semantic state flags.
    pub state: InspectStateFlags,
    /// Whether this node is currently eligible to receive logical focus.
    pub focusable: bool,
    /// Current scroll offset in logical points if this node is a scroll viewport.
    pub scroll_offset: Option<Point>,
}

/// Read-only point-in-time snapshot of a [`UiTree`]'s committed state.
///
/// Capturing a snapshot reads only committed geometry, styles, semantics, and
/// interaction state without running layout, painting, timing, or scheduling.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InspectSnapshot {
    /// Committed logical viewport size in logical points.
    pub viewport: Size,
    /// Live nodes in final paint order (base tree followed by active overlays).
    pub nodes: Vec<InspectNode>,
    /// Cumulative committed-work diagnostics at the time of inspection.
    pub diagnostics: UiDiagnostics,
}

impl InspectSnapshot {
    /// Finds a node record by identity.
    pub fn node(&self, id: NodeId) -> Option<&InspectNode> {
        self.nodes.iter().find(|entry| entry.id == id)
    }
}

/// Specification for the top-most inspector box-model highlight overlay.
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub struct InspectHighlight {
    /// Retained UI node to highlight in logical window coordinates.
    pub node: NodeId,
    /// Optional custom label; defaults to `<name/kind> <w>×<h>` when `None`.
    pub label: Option<String>,
    /// Whether to shade the outer margin area around the border box.
    pub show_margin: bool,
    /// Whether to shade the padding area inside the border box.
    pub show_padding: bool,
}

impl InspectHighlight {
    /// Highlights `node` with margin and padding bands enabled and an automatic label.
    pub const fn new(node: NodeId) -> Self {
        Self {
            node,
            label: None,
            show_margin: true,
            show_padding: true,
        }
    }

    /// Sets an explicit label for the highlight badge.
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Controls whether the margin band is shaded.
    pub const fn with_margin(mut self, show_margin: bool) -> Self {
        self.show_margin = show_margin;
        self
    }

    /// Controls whether the padding band is shaded.
    pub const fn with_padding(mut self, show_padding: bool) -> Self {
        self.show_padding = show_padding;
        self
    }
}

impl View {
    /// Assigns an optional developer-facing debug name to this node when mounted.
    pub fn debug_name(self, name: impl Into<String>) -> Self {
        let name = name.into();
        self.on_setup(move |tree, id| tree.set_debug_name(id, Some(name)))
    }
}

impl UiTree {
    /// Assigns or clears an optional developer-facing debug name on a live node.
    ///
    /// Does not invalidate layout or painting.
    ///
    /// # Errors
    /// Returns an error if `id` is stale, reserved, or belongs to another tree.
    pub fn set_debug_name(&mut self, id: NodeId, name: Option<String>) -> Result<(), UiError> {
        self.node(id)?;
        match name {
            Some(name) if !name.is_empty() => {
                self.arena.debug_names.insert(id.slot, name);
            }
            _ => {
                self.arena.debug_names.remove(id.slot);
            }
        }
        Ok(())
    }

    /// Captures a read-only [`InspectSnapshot`] of committed tree state in paint order.
    ///
    /// Runs on the owning window thread (`!Send`). Performs no layout, painting,
    /// timing, or frame scheduling, and leaves all diagnostic counters unchanged.
    pub fn inspect(&self, options: InspectOptions) -> InspectSnapshot {
        let diagnostics = self.commands.diagnostics;
        let viewport = self.spatial.viewport;
        if self.arena.closed {
            return InspectSnapshot {
                viewport,
                nodes: Vec::new(),
                diagnostics,
            };
        }
        let mut order = Vec::new();
        if self.suppressed(self.arena.root).unwrap_or(true) {
            if options.include_hidden {
                self.collect_structural_order(self.arena.root, &mut order);
            }
        } else {
            let _ = self.flatten_context(self.arena.root, &mut order);
            if !self.spatial.overlays.is_empty() {
                for overlay_id in self.active_overlays() {
                    let _ = self.flatten_context(overlay_id, &mut order);
                }
            }
            if options.include_hidden {
                let mut seen: HashSet<NodeId> = order.iter().copied().collect();
                let mut structural = Vec::new();
                self.collect_structural_order(self.arena.root, &mut structural);
                for id in structural {
                    if seen.insert(id) {
                        order.push(id);
                    }
                }
            }
        }
        let mut nodes = Vec::with_capacity(order.len());
        for id in order {
            if let Some(entry) = self.inspect_node(id, options.max_depth) {
                nodes.push(entry);
            }
        }
        InspectSnapshot {
            viewport,
            nodes,
            diagnostics,
        }
    }

    /// Performs geometric hit testing in logical window coordinates against committed
    /// paint order, including nodes with `Style::hit_test == false`.
    ///
    /// Runs on the owning window thread (`!Send`). Performs no layout, painting, or
    /// state mutation, and ignores any active inspector highlight overlay.
    pub fn inspect_hit(&self, point: Point) -> Option<NodeId> {
        if self.arena.closed || !point.x().is_finite() || !point.y().is_finite() {
            return None;
        }
        if self.suppressed(self.arena.root).unwrap_or(true) {
            return None;
        }
        if !self.spatial.overlays.is_empty() {
            for overlay_id in self.active_overlays().into_iter().rev() {
                if let Some(hit) = self.inspect_hit_context(overlay_id, point) {
                    return Some(hit);
                }
            }
        }
        self.inspect_hit_context(self.arena.root, point)
    }

    /// Sets or clears the top-most inspector highlight overlay on this tree.
    ///
    /// Inserts no UI nodes and does not affect application hit testing. Requests
    /// exactly one paint frame when the highlight changes, and zero frames when
    /// setting the same highlight or clearing an already empty highlight.
    pub fn set_inspector_highlight(&mut self, highlight: Option<InspectHighlight>) {
        if self.visual.inspector_highlight == highlight {
            return;
        }
        self.visual.inspector_highlight = highlight;
        if let Some(cache) = &mut self.visual.paint_cache {
            cache.inspector_dirty = true;
        }
        self.set_paint_dirty(true);
    }

    /// Returns the currently configured inspector highlight, if any.
    pub fn inspector_highlight(&self) -> Option<&InspectHighlight> {
        self.visual.inspector_highlight.as_ref()
    }

    fn inspect_hit_context(&self, context_root: NodeId, point: Point) -> Option<NodeId> {
        let mut order = Vec::new();
        self.flatten_context(context_root, &mut order).ok()?;
        for id in order.into_iter().rev() {
            if self.hit_test_node_geometry(id, point).ok()? {
                return Some(id);
            }
        }
        None
    }

    fn collect_structural_order(&self, root: NodeId, out: &mut Vec<NodeId>) {
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            let Ok(node) = self.node(id) else {
                continue;
            };
            out.push(id);
            for &child in node.children.iter().rev() {
                stack.push(child);
            }
        }
    }

    fn inspect_node(&self, id: NodeId, max_depth: Option<usize>) -> Option<InspectNode> {
        let node = self.node(id).ok()?;
        let depth = self.depth(id).ok()?.saturating_sub(1);
        if max_depth.is_some_and(|limit| depth > limit) {
            return None;
        }
        let bounds = self.bounds(id).ok()?;
        let box_model = compute_box_model(bounds, node.layout);
        let semantics = self.arena.semantics.get(id.slot);
        let semantic_role = semantics.map(|item| item.role.clone());
        let semantic_name = semantics
            .map(|item| item.label.as_str())
            .filter(|label| !label.is_empty())
            .map(str::to_owned);
        let state = InspectStateFlags {
            hovered: self.interaction.pointer.hover.contains(&id),
            pressed: self.interaction.state.armed.as_ref().is_some_and(|press| {
                press.target == id && !matches!(press.input, ArmedInput::Pointer { inside: false })
            }),
            focused: self.interaction.state.focused == Some(id),
            disabled: self.effectively_disabled(id).unwrap_or(false),
            selected: semantics.is_some_and(|item| item.selected == Some(true)),
        };
        let style = InspectStyleSummary {
            display: node.style.layout.display,
            flex_direction: node.style.layout.flex_direction,
            width: node.style.layout.width,
            height: node.style.layout.height,
            min_width: node.style.layout.min_width,
            min_height: node.style.layout.min_height,
            max_width: node.style.layout.max_width,
            max_height: node.style.layout.max_height,
            overflow: node.style.overflow,
            z_index: node.style.z_index,
            repaint_boundary: self.node_layer(id).is_some(),
            opacity: self.composite(node).opacity,
        };
        Some(InspectNode {
            id,
            parent: node.parent,
            depth,
            kind: self.node_kind(node),
            debug_name: self.node_debug_name(id),
            semantic_role,
            semantic_name,
            bounds,
            box_model,
            style,
            state,
            focusable: self.focus_eligible(id).unwrap_or(false),
            scroll_offset: self.spatial.viewports.get(id.slot).map(|vp| vp.offset),
        })
    }

    pub(super) fn node_kind(&self, node: &Node) -> InspectNodeKind {
        let id = node.id;
        if id == self.arena.root {
            InspectNodeKind::Root
        } else if self.is_overlay_node(id) {
            InspectNodeKind::Overlay
        } else if self
            .visual
            .underlay
            .as_ref()
            .is_some_and(|mount| mount.id == id)
        {
            InspectNodeKind::Underlay
        } else if self.visual.native_views.contains(Some(id)) {
            InspectNodeKind::NativeView
        } else if self.visual.external.contains(id) {
            InspectNodeKind::ExternalTexture
        } else if self.interaction.editors.contains(id.slot) {
            InspectNodeKind::Editor
        } else if self.arena.texts.contains(id.slot) {
            InspectNodeKind::Text
        } else if self.spatial.viewports.contains(id.slot) {
            InspectNodeKind::ScrollViewport
        } else {
            InspectNodeKind::Container
        }
    }

    pub(super) fn node_debug_name(&self, id: NodeId) -> Option<String> {
        if let Some(name) = self.arena.debug_names.get(id.slot) {
            return Some(name.clone());
        }
        self.visual
            .node_styles
            .get(id.slot)
            .and_then(|styles| styles.role_name())
            .map(str::to_owned)
    }
}

pub(super) fn compute_box_model(bounds: Rect, layout: LayoutBox) -> BoxModel {
    let margin = edges_from_layout(layout.margin);
    let border = edges_from_layout(layout.border);
    let padding = edges_from_layout(layout.padding);
    let padding_rect = inset_rect(bounds, border);
    let content = inset_rect(padding_rect, padding);
    BoxModel {
        margin,
        border,
        padding,
        content,
    }
}

fn edges_from_layout(edges: oxiview_layout::Edges<f64>) -> Edges<f64> {
    Edges {
        left: edges.left,
        right: edges.right,
        top: edges.top,
        bottom: edges.bottom,
    }
}

fn inset_rect(rect: Rect, edges: Edges<f64>) -> Rect {
    let [left, top, right, bottom] = rect.edges();
    let x0 = (left + edges.left.max(0.0)).min(right);
    let y0 = (top + edges.top.max(0.0)).min(bottom);
    let x1 = (right - edges.right.max(0.0)).max(x0);
    let y1 = (bottom - edges.bottom.max(0.0)).max(y0);
    Rect::new(x0, y0, x1, y1)
}

fn expand_rect(rect: Rect, edges: Edges<f64>) -> Rect {
    let [left, top, right, bottom] = rect.edges();
    let x0 = left - edges.left;
    let y0 = top - edges.top;
    let x1 = (right + edges.right).max(x0);
    let y1 = (bottom + edges.bottom).max(y0);
    Rect::new(x0, y0, x1, y1)
}
