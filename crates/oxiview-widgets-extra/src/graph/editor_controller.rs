//! Editing gestures and shared command state for retained workflow cards.
use super::{
    DagDirection, EdgeCurve, GraphDocument, GraphHistory, GraphWire, hit_test_edge, routing::Stroke,
};
use crate::{canvas::Viewport2D, palette::SeriesPalette};
use oxiview_base::{Point, Size};
use oxiview_core::{NodeId, UiTree};
use oxiview_platform::KeyModifiers;
use oxiview_reactive::Signal;
use oxiview_scene::Primitive;
use oxiview_style::linear::LinearPalette;
use std::{cell::Cell, collections::BTreeSet, rc::Rc};

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Pending {
    pub node: String,
    pub port: String,
    pub tip: Point,
}
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Translation {
    pub ids: BTreeSet<String>,
    pub delta: Point,
}
#[derive(Clone)]
pub(super) struct EditorController {
    pub history: GraphHistory,
    pub displayed: Signal<GraphDocument>,
    pub wires: Signal<Vec<ResolvedWire>>,
    pub preview: Signal<Option<Translation>>,
    pub selected: Signal<BTreeSet<String>>,
    pub wire: Signal<Option<GraphWire>>,
    pub pending: Signal<Option<Pending>>,
    pub camera: Signal<Viewport2D>,
    pub curve: Signal<EdgeCurve>,
    pub snap: Option<f64>,
    pub canvas: Rc<Cell<Option<NodeId>>>,
    pub modifiers: Option<Signal<KeyModifiers>>,
}
impl EditorController {
    pub(super) fn select(&self, id: &str, toggle: bool) {
        let _ = self.wire.set(None);
        let _ = self.selected.update(|ids| {
            if toggle {
                if !ids.remove(id) {
                    ids.insert(id.into());
                }
            } else if !ids.contains(id) {
                ids.clear();
                ids.insert(id.into());
            }
        });
    }
    pub(super) fn world(&self, p: Point, tree: &UiTree) -> Option<Point> {
        let origin = tree.bounds(self.canvas.get()?).ok()?.origin();
        Some(
            self.camera
                .get()
                .ok()?
                .view_to_world(Point::new(p.x() - origin.x(), p.y() - origin.y())),
        )
    }
    pub(super) fn start_wire(&self, node: &str, port: &str) {
        if let Ok(Some(tip)) = self.displayed.with(|d| d.output_port_world_pos(node, port)) {
            let _ = self.wire.set(None);
            let _ = self.pending.set(Some(Pending {
                node: node.into(),
                port: port.into(),
                tip,
            }));
        }
    }
    pub(super) fn connect(&self, node: &str, port: &str) {
        let (Ok(Some(p)), Ok(mut doc)) = (self.pending.get(), self.history.document().get()) else {
            return;
        };
        if doc.connect(&p.node, &p.port, node, port) {
            self.history.commit(doc);
        }
        let _ = self.pending.set(None);
    }
    pub(super) fn disconnect(&self, node: &str, port: &str) {
        if let Ok(mut doc) = self.history.document().get()
            && let Some(i) = doc
                .wires()
                .iter()
                .position(|w| w.to_node == node && w.to_port == port)
        {
            doc.disconnect_wire(i);
            self.history.commit(doc);
        }
    }
    pub(super) fn delete(&self) {
        let Ok(mut doc) = self.history.document().get() else {
            return;
        };
        if let Ok(Some(w)) = self.wire.get() {
            if let Some(i) = doc.wires().iter().position(|v| v == &w) {
                doc.disconnect_wire(i);
            }
        } else if let Ok(ids) = self.selected.get() {
            doc.remove_nodes(&ids);
        }
        self.history.commit(doc);
        self.clear();
    }
    pub(super) fn clear(&self) {
        let _ = self.pending.set(None);
        let _ = self.wire.set(None);
        let _ = self.selected.set(BTreeSet::new());
    }
    pub(super) fn pick(&self, p: Point) {
        self.clear();
        let (Ok(curve), Ok(v)) = (self.curve.get(), self.camera.get()) else {
            return;
        };
        let tolerance = (6. / v.zoom()).max(1.5);
        let wire = self.wires.with(|wires| {
            wires
                .iter()
                .rev()
                .find(|w| hit_test_edge(p, w.start, w.end, curve, tolerance))
                .map(|w| w.wire.clone())
        });
        if let Ok(wire) = wire {
            let _ = self.wire.set(wire);
        }
    }
    pub(super) fn paint(&self, v: Viewport2D, size: Size, p: LinearPalette) -> Vec<Primitive> {
        let Ok(curve) = self.curve.get() else {
            return vec![];
        };
        let selected = self.wire.get().ok().flatten();
        let series = SeriesPalette::for_palette(p);
        let mut out = vec![];
        let _ = self.wires.with(|wires| {
            for w in wires {
                let active = selected.as_ref() == Some(&w.wire);
                Stroke {
                    ink: if active {
                        p.accent
                    } else {
                        series.color(w.slot)
                    },
                    width: if active { 3. } else { 1.5 },
                    dashed: false,
                    curve,
                    axis: DagDirection::LeftToRight,
                }
                .paint(w.start, w.end, v, size, &mut out);
            }
        });
        if let Ok(Some(w)) = self.pending.get()
            && let Ok(Some(a)) = self
                .displayed
                .with(|d| d.output_port_world_pos(&w.node, &w.port))
        {
            Stroke {
                ink: p.accent,
                width: 1.5,
                dashed: true,
                curve,
                axis: DagDirection::LeftToRight,
            }
            .paint(a, w.tip, v, size, &mut out);
        }
        out
    }
}

#[derive(PartialEq)]
pub(super) struct ResolvedWire {
    wire: GraphWire,
    start: Point,
    end: Point,
    slot: usize,
}

pub(super) fn resolve_wires(doc: &GraphDocument) -> Vec<ResolvedWire> {
    let mut inputs = std::collections::HashMap::new();
    let mut outputs = std::collections::HashMap::new();
    for node in doc.nodes() {
        for (i, port) in node.inputs.iter().enumerate() {
            inputs
                .entry((&node.id, &port.id))
                .or_insert_with(|| node.anchor(i, false));
        }
        for (i, port) in node.outputs.iter().enumerate() {
            outputs
                .entry((&node.id, &port.id))
                .or_insert_with(|| (node.anchor(i, true), port.port_type.palette_slot()));
        }
    }
    doc.wires()
        .iter()
        .filter_map(|wire| {
            let &(start, slot) = outputs.get(&(&wire.from_node, &wire.from_port))?;
            let &end = inputs.get(&(&wire.to_node, &wire.to_port))?;
            Some(ResolvedWire {
                wire: wire.clone(),
                start,
                end,
                slot,
            })
        })
        .collect()
}
