//! Retained layered topology viewer.
use super::{
    DagDirection, DagEdge, DagLayout, DagNode, EdgeCurve, compute_dag_layout,
    dag_card::{CardState, card},
    dag_layout::Lineage,
    routing::Stroke,
    surface::{Surface, derived, optional},
};
use crate::{
    Error,
    canvas::{Viewport2D, ui},
};
use oxiview_base::{Point, Rect, Size};
use oxiview_core::{Action, NodeId, View, component, keyed_for, node};
use oxiview_platform::{KeyCode, LogicalKey};
use oxiview_reactive::{Signal, signal};
use oxiview_style::{AppearanceMode, linear::TypeRole};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

#[derive(Clone, Debug)]
enum Source {
    Fixed(Vec<DagNode>, Vec<DagEdge>),
    Live(Signal<Vec<DagNode>>, Signal<Vec<DagEdge>>),
}
pub(super) type Activation = Rc<dyn Fn(String)>;
/// Interactive, automatically layered topology viewer.
#[derive(Clone)]
#[must_use]
pub struct DagView {
    source: Source,
    camera: Option<Signal<Viewport2D>>,
    direction: Option<Signal<DagDirection>>,
    curve: Option<Signal<EdgeCurve>>,
    selected: Option<Signal<Option<String>>>,
    lineage: bool,
    appearance: Option<Signal<AppearanceMode>>,
    mini: bool,
    hud: bool,
    activate: Option<Activation>,
    label: String,
}
impl std::fmt::Debug for DagView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DagView")
            .field("label", &self.label)
            .field("source", &self.source)
            .finish_non_exhaustive()
    }
}
impl DagView {
    /// Creates a viewer for fixed topology data.
    pub fn new(nodes: Vec<DagNode>, edges: Vec<DagEdge>) -> Self {
        Self {
            source: Source::Fixed(nodes, edges),
            camera: None,
            direction: None,
            curve: None,
            selected: None,
            lineage: true,
            appearance: None,
            mini: true,
            hud: true,
            activate: None,
            label: "DAG".into(),
        }
    }
    /// Tracks externally updated nodes and edges.
    pub fn reactive(nodes: Signal<Vec<DagNode>>, edges: Signal<Vec<DagEdge>>) -> Self {
        Self {
            source: Source::Live(nodes, edges),
            ..Self::new(vec![], vec![])
        }
    }
    /// Uses an external world camera.
    #[must_use = "use the returned graph builder or mount the view"]
    pub fn viewport(mut self, value: Signal<Viewport2D>) -> Self {
        self.camera = Some(value);
        self
    }
    /// Tracks the connection routing style.
    #[must_use = "use the returned graph builder or mount the view"]
    pub fn edge_curve(mut self, value: Signal<EdgeCurve>) -> Self {
        self.curve = Some(value);
        self
    }
    /// Tracks the application appearance.
    #[must_use = "use the returned graph builder or mount the view"]
    pub fn appearance(mut self, value: Signal<AppearanceMode>) -> Self {
        self.appearance = Some(value);
        self
    }
    /// Toggles the world overview.
    #[must_use = "use the returned graph builder or mount the view"]
    pub fn show_minimap(mut self, value: bool) -> Self {
        self.mini = value;
        self
    }
    /// Sets the accessible canvas name.
    #[must_use = "use the returned graph builder or mount the view"]
    pub fn label(mut self, value: impl Into<String>) -> Self {
        self.label = value.into();
        self
    }
    /// Tracks the forward flow direction.
    #[must_use = "use the returned graph builder or mount the view"]
    pub fn direction(mut self, value: Signal<DagDirection>) -> Self {
        self.direction = Some(value);
        self
    }
    /// Publishes and observes the selected identifier.
    #[must_use = "use the returned graph builder or mount the view"]
    pub fn selected_node(mut self, value: Signal<Option<String>>) -> Self {
        self.selected = Some(value);
        self
    }
    /// Highlights ancestors and descendants of the selection.
    #[must_use = "use the returned graph builder or mount the view"]
    pub fn highlight_lineage(mut self, value: bool) -> Self {
        self.lineage = value;
        self
    }
    /// Toggles camera controls.
    #[must_use = "use the returned graph builder or mount the view"]
    pub fn show_hud(mut self, value: bool) -> Self {
        self.hud = value;
        self
    }
    /// Handles card activation.
    #[must_use = "use the returned graph builder or mount the view"]
    pub fn on_activate_node(mut self, value: impl Fn(String) + 'static) -> Self {
        self.activate = Some(Rc::new(value));
        self
    }
    /// Builds the retained viewer.
    #[must_use = "use the returned graph builder or mount the view"]
    pub fn view(self) -> View {
        component(move || self.build().map_err(Error::into_ui_error))
    }
    fn build(self) -> Result<View, Error> {
        let (nodes, edges) = match self.source {
            Source::Fixed(n, e) => (signal(n)?, signal(e)?),
            Source::Live(n, e) => (n, e),
        };
        let direction = optional(self.direction)?;
        let selected = optional(self.selected)?;
        let curve = optional(self.curve)?;
        let layout = derived(move || {
            Ok(compute_dag_layout(
                &nodes.get()?,
                &edges.get()?,
                direction.get()?,
                80.,
                32.,
            ))
        })?;
        let rects = derived(move || layout.with(|l| l.positions.values().copied().collect()))?;
        let surface = Surface::new(self.camera, rects, self.appearance, self.hud)?;
        let lineage = derived(move || {
            let edges = edges.get()?;
            Ok(selected
                .get()?
                .filter(|_| self.lineage)
                .map(|s| Lineage::new(&s, &edges)))
        })?;
        let registry = registry(layout)?;
        let mounted = registry.clone();
        let cards = keyed_for(
            nodes,
            |n| (n.id.clone(), n.size.width().to_bits()),
            move |item| {
                let data = item
                    .get()
                    .map_err(Error::from)
                    .map_err(Error::into_ui_error)?;
                Ok(card(
                    data,
                    item,
                    CardState {
                        layout,
                        selected,
                        lineage,
                        activate: self.activate.clone(),
                        mounted: mounted.clone(),
                    },
                ))
            },
        );
        let labels = edge_labels(edges, layout, direction)?;
        let canvas = surface
            .canvas(
                node().style(ui::layer_style()).child(cards).child(labels),
                self.label,
            )
            .paint_world(move |camera, size, p| {
                let mut out = vec![];
                if let (Ok(layout), Ok(axis), Ok(curve), Ok(lineage), Ok(edges)) = (
                    layout.get(),
                    direction.get(),
                    curve.get(),
                    lineage.get(),
                    edges.get(),
                ) {
                    for e in edges {
                        let Some((a, b)) = anchors(&layout, &e, axis) else {
                            continue;
                        };
                        let related = lineage.as_ref().is_some_and(|s| s.follows(&e));
                        let ink = if lineage.is_some() && !related {
                            p.border_subtle
                        } else if related || e.active {
                            p.accent
                        } else {
                            p.border_strong
                        };
                        Stroke {
                            ink,
                            width: 1.5,
                            dashed: e.active,
                            curve,
                            axis,
                        }
                        .paint(a, b, camera, size, &mut out);
                    }
                }
                out
            })
            .view();
        let canvas = navigation(canvas, registry, layout, selected);
        let view = surface.mount(canvas, self.mini, self.hud.then(|| surface.toolbar([])));
        Ok(view
            .keymap(ui::keys(vec![(
                "clear",
                LogicalKey::Named(KeyCode::Escape),
            )])?)
            .on_action(Action::new("clear", "Clear selection"), move |_, _, _| {
                let _ = selected.set(None);
            }))
    }
}
pub(super) type Registry = Rc<RefCell<BTreeMap<String, NodeId>>>;
fn navigation(
    mut canvas: View,
    registry: Registry,
    layout: Signal<DagLayout>,
    selected: Signal<Option<String>>,
) -> View {
    for (action, dx, dy) in [
        ("left", -1., 0.),
        ("right", 1., 0.),
        ("up", 0., -1.),
        ("down", 0., 1.),
    ] {
        let registry = registry.clone();
        canvas = canvas.on_action(Action::new(action, "Navigate nodes"), move |_, tree, q| {
            let Ok(layout) = layout.get() else { return };
            let target = {
                let mounted = registry.borrow();
                let focus = mounted
                    .iter()
                    .find(|(_, id)| Some(**id) == tree.focused_node())
                    .map(|(key, _)| key.clone())
                    .or_else(|| selected.get().ok().flatten());
                neighbor(&layout, focus.as_deref(), dx, dy)
                    .and_then(|key| mounted.get(key).map(|id| (key.clone(), *id)))
            };
            if let Some((key, id)) = target {
                q.focus(id);
                let _ = selected.set(Some(key));
            }
        });
    }
    canvas
}
fn center(r: Rect) -> Point {
    let [l, t, u, b] = r.edges();
    Point::new((l + u) * 0.5, (t + b) * 0.5)
}
fn neighbor<'a>(
    layout: &'a DagLayout,
    focus: Option<&str>,
    dx: f64,
    dy: f64,
) -> Option<&'a String> {
    let Some(origin) = focus
        .and_then(|id| layout.positions.get(id))
        .copied()
        .map(center)
    else {
        return layout.positions.keys().next();
    };
    layout
        .positions
        .iter()
        .filter_map(|(id, r)| {
            let p = center(*r);
            let x = p.x() - origin.x();
            let y = p.y() - origin.y();
            let along = x * dx + y * dy;
            (along > 0.).then_some((id, along + 2. * (x * dy - y * dx).abs()))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id)
}
fn anchors(layout: &DagLayout, e: &DagEdge, d: DagDirection) -> Option<(Point, Point)> {
    let a = layout.positions.get(&e.from)?;
    let b = layout.positions.get(&e.to)?;
    let port = |r: Rect, out: bool| {
        let [l, t, u, b] = r.edges();
        let p = center(r);
        match d {
            DagDirection::LeftToRight => Point::new(if out { u } else { l }, p.y()),
            DagDirection::TopToBottom => Point::new(p.x(), if out { b } else { t }),
        }
    };
    Some((port(*a, true), port(*b, false)))
}
fn edge_labels(
    edges: Signal<Vec<DagEdge>>,
    layout: Signal<DagLayout>,
    direction: Signal<DagDirection>,
) -> Result<View, Error> {
    let labels = derived(move || {
        Ok(edges
            .get()?
            .into_iter()
            .enumerate()
            .filter_map(|(i, e)| Some((i, e.label.clone()?, e)))
            .collect())
    })?;
    Ok(keyed_for(
        labels,
        |v| v.0,
        move |item| {
            Ok(ui::label("", TypeRole::CaptionXs, "extra-muted")
                .bind_text(move || Ok(item.get()?.1))
                .bind_style(move || {
                    let mut s = ui::layer_style();
                    if let Some((a, b)) = anchors(&layout.get()?, &item.get()?.2, direction.get()?)
                    {
                        s = ui::absolute(
                            Point::new((a.x() + b.x()) * 0.5 - 28., (a.y() + b.y()) * 0.5 - 16.),
                            Size::new(80., 16.),
                        );
                        s.hit_test = false;
                    }
                    Ok(s)
                }))
        },
    ))
}

fn registry(layout: Signal<DagLayout>) -> Result<Registry, Error> {
    let registry: Registry = Rc::new(RefCell::new(BTreeMap::new()));
    let active = registry.clone();
    oxiview_reactive::effect(move || {
        layout.with(|l| {
            active
                .borrow_mut()
                .retain(|id, _| l.positions.contains_key(id));
        })
    })?;
    Ok(registry)
}
