//! Retained workflow headers, typed ports and embedded control slots.
use super::{
    GraphNode, GraphPort,
    editor::Body,
    editor_controller::{EditorController, Translation},
    model::{HEADER, ROW},
    surface::{at, full},
};
use crate::{Error, canvas::ui, palette::SeriesPalette};
use oxiview_base::{Point, Rect, Size};
use oxiview_core::{
    Action, ActionSource, FocusPolicy, NodeId, NodeSemantics, PointerEventKind, SemanticRole,
    UiError, UiTree, View, node,
};
use oxiview_platform::PointerButton;
use oxiview_reactive::Signal;
use oxiview_scene::{Brush, Primitive};
use oxiview_style::{AppearanceMode, Display, linear::TypeRole};
use std::{cell::Cell, collections::BTreeSet, rc::Rc};

pub(super) fn card(
    item: Signal<GraphNode>,
    s: EditorController,
    body: Option<&Body>,
    appearance: Option<Signal<AppearanceMode>>,
) -> Result<View, UiError> {
    let data = item
        .get()
        .map_err(Error::from)
        .map_err(Error::into_ui_error)?;
    let selected = s.selected;
    let id = data.id.clone();
    let mut style = full();
    style.layout.border_width = oxiview_style::Edges::all(1.);
    let mut card = node()
        .theme_type("extra-node")
        .style_patch(ui::layout_patch(style))
        .bind_semantics(move || {
            Ok(Some(
                NodeSemantics::new(SemanticRole::Group, item.get()?.title)
                    .with_selected(selected.with(|v| v.contains(&id))?),
            ))
        })
        .child(header(&data, item, s.clone(), appearance));
    for (output, ports) in [(false, &data.inputs), (true, &data.outputs)] {
        for (i, port) in ports.iter().enumerate() {
            card = card.child(port_view(&data, port, i, output, s.clone(), appearance));
            if !output {
                card = card.child(disconnect(&data, port, i, s.clone()));
            }
        }
    }
    let top = HEADER + ROW * data.inputs.len().max(data.outputs.len()) as f64 + 4.;
    if let Some(view) = body.and_then(|body| body(&data)) {
        card = card.child(at(
            node().child(view),
            8.,
            top,
            data.size.width() - 16.,
            data.size.height() - top - 4.,
        ));
    }
    Ok(node().child(card).bind_style(move || {
        let n = item.get()?;
        Ok(ui::absolute(n.origin, n.size))
    }))
}
struct Drag {
    start: Point,
    collapse_on_click: bool,
    ids: BTreeSet<String>,
    moved: bool,
}
impl Drag {
    fn apply(&mut self, p: Point, s: &EditorController, release: bool) {
        let dx = p.x() - self.start.x();
        let dy = p.y() - self.start.y();
        if !self.moved && dx.hypot(dy) < 2. {
            return;
        }
        self.moved = true;
        let Ok(v) = s.camera.get() else { return };
        let delta = Point::new(dx / v.zoom(), dy / v.zoom());
        if release {
            if let Ok(mut doc) = s.history.document().get() {
                doc.move_nodes(&self.ids, delta, s.snap);
                s.history.commit(doc);
            }
        } else {
            let _ = s.preview.set(Some(Translation {
                ids: self.ids.clone(),
                delta,
            }));
        }
    }
}
fn header(
    data: &GraphNode,
    item: Signal<GraphNode>,
    s: EditorController,
    appearance: Option<Signal<AppearanceMode>>,
) -> View {
    let id = data.id.clone();
    let keyboard = id.clone();
    let select = s.clone();
    let mut drag: Option<Drag> = None;
    let width = data.size.width();
    let mut h = node()
        .theme_type("extra-node-header")
        .focusable(FocusPolicy::Tab)
        .bind_semantics(move || {
            Ok(Some(NodeSemantics::new(
                SemanticRole::Button,
                item.get()?.title,
            )))
        })
        .activate_with("select")
        .on_action(Action::new("select", "Select node"), move |e, _, _| {
            if e.source != ActionSource::Pointer {
                select.select(&keyboard, false);
            }
        })
        .on_pointer(move |e, _, q| match e.kind {
            PointerEventKind::Down if e.button == Some(PointerButton::Primary) => {
                let shift = s.modifiers.is_some_and(|m| m.get().is_ok_and(|v| v.shift));
                s.select(&id, shift);
                let _ = s.pending.set(None);
                if let Ok(ids) = s.selected.get()
                    && ids.contains(&id)
                {
                    drag = Some(Drag {
                        start: e.position,
                        collapse_on_click: !shift,
                        ids,
                        moved: false,
                    });
                    q.capture(e.current_target);
                }
                q.focus(e.current_target);
            }
            PointerEventKind::Move => {
                if let Some(d) = &mut drag {
                    d.apply(e.position, &s, false);
                }
            }
            PointerEventKind::Up if e.button == Some(PointerButton::Primary) => {
                if let Some(mut d) = drag.take() {
                    d.apply(e.position, &s, true);
                    if !d.moved && d.collapse_on_click {
                        let _ = s.selected.set(BTreeSet::from([id.clone()]));
                    }
                    let _ = s.preview.set(None);
                    q.release_capture(e.current_target);
                }
            }
            PointerEventKind::Cancel => {
                drag = None;
                let _ = s.preview.set(None);
                q.release_capture(e.current_target);
            }
            _ => {}
        });
    h = h.child(at(
        ui::label("", TypeRole::TitleSm, "extra-text").bind_text(move || Ok(item.get()?.title)),
        8.,
        6.,
        width - 16.,
        20.,
    ));
    if let Some(kind) = &data.kind_badge {
        h = h.child(at(
            ui::label(kind, TypeRole::CaptionXs, "extra-muted"),
            width * 0.64,
            6.,
            width * 0.34,
            20.,
        ));
    }
    let h = ui::scene(h, appearance, move |size, p| {
        Ok(vec![Primitive::Fill(
            Rect::new(0., 0., 3., size.height()),
            Default::default(),
            Brush::Solid(SeriesPalette::for_palette(p).color(item.get()?.accent_slot)),
        )])
    });
    at(h, 0., 0., width, HEADER)
}
fn port_view(
    data: &GraphNode,
    port: &GraphPort,
    i: usize,
    output: bool,
    s: EditorController,
    appearance: Option<Signal<AppearanceMode>>,
) -> View {
    let id = data.id.clone();
    let pid = port.id.clone();
    let parent = id.clone();
    let key = pid.clone();
    let keyboard = s.clone();
    let name = format!("{} {}", port.port_type.tag(), port.label);
    let action = if output { "start-wire" } else { "connect" };
    let mut down = None;
    let w = data.size.width() * 0.5;
    let x = if output { w } else { -4. };
    let view = if output {
        node()
    } else {
        node().attachment(InputTarget {
            node: id.clone(),
            port: pid.clone(),
            canvas: s.canvas.clone(),
        })
    };
    let view = view
        .theme_type("extra-pill")
        .focusable(FocusPolicy::Tab)
        .semantics(NodeSemantics::new(SemanticRole::Button, &name))
        .activate_with(action)
        .on_action(Action::new(action, action), move |e, _, _| {
            if e.source == ActionSource::Pointer {
                return;
            }
            if output {
                keyboard.start_wire(&parent, &key);
            } else {
                keyboard.connect(&parent, &key);
            }
        })
        .on_pointer(move |e, tree, q| match e.kind {
            PointerEventKind::Down if e.button == Some(PointerButton::Primary) => {
                q.focus(e.current_target);
                if output {
                    down = Some(e.position);
                    s.start_wire(&id, &pid);
                    q.capture(e.current_target);
                } else {
                    s.connect(&id, &pid);
                }
            }
            PointerEventKind::Up if e.button == Some(PointerButton::Primary) && output => {
                q.release_capture(e.current_target);
                if let Some(start) = down.take()
                    && (start.x() - e.position.x()).hypot(start.y() - e.position.y()) >= 3.
                {
                    if let Some(target) = input_target(tree, e.position, &s) {
                        s.connect(&target.node, &target.port);
                    } else {
                        let _ = s.pending.set(None);
                    }
                }
            }
            PointerEventKind::Cancel if output => {
                down = None;
                let _ = s.pending.set(None);
                q.release_capture(e.current_target);
            }
            _ => {}
        })
        .child(at(
            ui::label(name, TypeRole::CaptionXs, "extra-text"),
            10.,
            3.,
            w - 16.,
            18.,
        ));
    let slot = port.port_type.palette_slot();
    let view = ui::scene(view, appearance, move |size, p| {
        let x = if output { size.width() - 4. } else { 4. };
        let y = size.height() * 0.5;
        Ok(vec![Primitive::Fill(
            Rect::new(x - 3., y - 3., x + 3., y + 3.),
            oxiview_base::CornerRadii::uniform(3.),
            Brush::Solid(SeriesPalette::for_palette(p).color(slot)),
        )])
    });
    at(view, x, HEADER + i as f64 * ROW, w + 4., ROW)
}
fn disconnect(data: &GraphNode, port: &GraphPort, i: usize, s: EditorController) -> View {
    let id = data.id.clone();
    let pid = port.id.clone();
    let state = s.clone();
    let node_id = id.clone();
    let port_id = pid.clone();
    let x = data.size.width() * 0.5 - 20.;
    node()
        .theme_type("extra-pill")
        .focusable(FocusPolicy::Tab)
        .semantics(NodeSemantics::new(
            SemanticRole::Button,
            format!("Disconnect {}", port.label),
        ))
        .activate_with("disconnect")
        .on_action(
            Action::new("disconnect", "Disconnect input"),
            move |_, _, _| state.disconnect(&id, &pid),
        )
        .child(ui::label("×", TypeRole::LabelSm, "extra-muted"))
        .bind_style(move || {
            let mut style =
                ui::absolute(Point::new(x, HEADER + ROW * i as f64), Size::new(20., ROW));
            if !s.displayed.with(|d| {
                d.wires()
                    .iter()
                    .any(|w| w.to_node == node_id && w.to_port == port_id)
            })? {
                style.layout.display = Display::None;
            }
            Ok(style)
        })
}

struct InputTarget {
    node: String,
    port: String,
    canvas: Rc<Cell<Option<NodeId>>>,
}
fn input_target<'t>(
    tree: &'t UiTree,
    p: Point,
    state: &EditorController,
) -> Option<&'t InputTarget> {
    let mut hit = tree.hit_test(p).ok().flatten();
    while let Some(id) = hit {
        if let Some(target) = tree.attachment::<InputTarget>(id).ok()? {
            return Rc::ptr_eq(&target.canvas, &state.canvas).then_some(target);
        }
        hit = tree.parent(id).ok()?;
    }
    None
}
