//! Interactive workflow canvas, keyboard commands and editing toolbar.
use super::{
    EdgeCurve, GraphDocument, GraphHistory, GraphNode,
    editor_controller::{EditorController, Translation, resolve_wires},
    node_card::card,
    surface::{Surface, derived, optional},
};
use crate::{
    Error,
    canvas::{Viewport2D, ui},
};
use oxiview_core::{
    Action, KeyBinding, KeyChord, Keymap, PointerEventKind, UiError, View, component, keyed_for,
};
use oxiview_platform::{KeyCode, KeyModifiers, LogicalKey, PointerButton};
use oxiview_reactive::{Signal, signal};
use oxiview_style::AppearanceMode;
use std::{collections::BTreeSet, rc::Rc};

pub(super) type Body = Rc<dyn Fn(&GraphNode) -> Option<View>>;
#[derive(Clone, Debug)]
enum Source {
    History(GraphHistory),
    Document(Signal<GraphDocument>),
}
/// Interactive typed workflow editor with retained node bodies and bounded history.
#[must_use]
#[derive(Clone)]
pub struct NodeEditor {
    source: Source,
    camera: Option<Signal<Viewport2D>>,
    selected: Option<Signal<BTreeSet<String>>>,
    curve: Option<Signal<EdgeCurve>>,
    snap: Option<f64>,
    body: Option<Body>,
    appearance: Option<Signal<AppearanceMode>>,
    mini: bool,
    toolbar: bool,
    label: String,
    modifiers: Option<Signal<KeyModifiers>>,
}
impl std::fmt::Debug for NodeEditor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NodeEditor")
            .field("label", &self.label)
            .field("source", &self.source)
            .finish_non_exhaustive()
    }
}
impl NodeEditor {
    /// Creates an editor sharing the supplied undo/redo controller.
    pub fn new(history: GraphHistory) -> Self {
        Self::with_source(Source::History(history))
    }
    /// Creates an editor for an existing document signal and a fresh history.
    pub fn from_signal(doc: Signal<GraphDocument>) -> Self {
        Self::with_source(Source::Document(doc))
    }
    fn with_source(source: Source) -> Self {
        Self {
            source,
            camera: None,
            selected: None,
            curve: None,
            snap: Some(12.),
            body: None,
            appearance: None,
            mini: true,
            toolbar: true,
            label: "Workflow editor".into(),
            modifiers: None,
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
    /// Shares the selected node identifiers.
    #[must_use = "use the returned graph builder or mount the view"]
    pub fn selected_nodes(mut self, value: Signal<BTreeSet<String>>) -> Self {
        self.selected = Some(value);
        self
    }
    /// Sets the release-time alignment interval.
    #[must_use = "use the returned graph builder or mount the view"]
    pub fn snap_grid(mut self, value: Option<f64>) -> Self {
        self.snap = value;
        self
    }
    /// Mounts retained controls below the port rows.
    #[must_use = "use the returned graph builder or mount the view"]
    pub fn node_body(mut self, value: impl Fn(&GraphNode) -> Option<View> + 'static) -> Self {
        self.body = Some(Rc::new(value));
        self
    }
    /// Toggles editing and camera controls.
    #[must_use = "use the returned graph builder or mount the view"]
    pub fn show_toolbar(mut self, value: bool) -> Self {
        self.toolbar = value;
        self
    }
    /// Supplies native modifier state for Shift-click selection.
    #[must_use = "use the returned graph builder or mount the view"]
    pub fn modifiers(mut self, value: Signal<KeyModifiers>) -> Self {
        self.modifiers = Some(value);
        self
    }
    /// Builds the retained workflow editor.
    #[must_use = "use the returned graph builder or mount the view"]
    pub fn view(self) -> View {
        component(move || self.build().map_err(Error::into_ui_error))
    }
    fn build(self) -> Result<View, Error> {
        let history = match self.source {
            Source::History(h) => h,
            Source::Document(d) => GraphHistory::from_signal(d)?,
        };
        let doc = history.document();
        let preview = signal(None::<Translation>)?;
        let displayed = derived(move || {
            let mut current = doc.get()?;
            if let Some(offset) = preview.get()? {
                current.move_nodes(&offset.ids, offset.delta, None);
            }
            Ok(current)
        })?;
        let nodes = derived(move || displayed.with(|d| d.nodes().to_vec()))?;
        let rects = derived(move || nodes.with(|ns| ns.iter().map(GraphNode::rect).collect()))?;
        let surface = Surface::new(self.camera, rects, self.appearance, self.toolbar)?;
        let state = EditorController {
            history,
            displayed,
            wires: derived(move || displayed.with(resolve_wires))?,
            preview,
            selected: optional(self.selected)?,
            wire: signal(None)?,
            pending: signal(None)?,
            camera: surface.camera,
            curve: optional(self.curve)?,
            snap: self.snap,
            canvas: Default::default(),
            modifiers: self.modifiers,
        };
        let controls = state.clone();
        let painting = state.clone();
        let mounted = state.canvas.clone();
        // A changed port declaration rebuilds its card; moving a node preserves every child.
        let cards = keyed_for(
            nodes,
            |n| {
                (
                    n.id.clone(),
                    n.inputs.clone(),
                    n.outputs.clone(),
                    n.kind_badge.clone(),
                    n.size.width().to_bits(),
                    n.size.height().to_bits(),
                )
            },
            move |item| card(item, controls.clone(), self.body.as_ref(), self.appearance),
        );
        let canvas = surface
            .canvas(cards, self.label)
            .paint_world(move |v, size, p| painting.paint(v, size, p))
            .view()
            .on_mount(move |id| mounted.set(Some(id)));
        let toolbar = self.toolbar.then(|| {
            let undo = state.history.clone();
            let redo = undo.clone();
            let delete = state.clone();
            surface.toolbar([
                ui::button("Undo", move || {
                    undo.undo();
                })
                .bind_disabled({
                    let can = state.history.can_undo();
                    move || Ok(!can.get()?)
                }),
                ui::button("Redo", move || {
                    redo.redo();
                })
                .bind_disabled({
                    let can = state.history.can_redo();
                    move || Ok(!can.get()?)
                }),
                ui::button("Delete Selected", move || delete.delete()),
            ])
        });
        let root = surface.mount(canvas, self.mini, toolbar);
        let gestures = state.clone();
        let root = root.on_pointer(move |e, tree, _| {
            if e.kind == PointerEventKind::Down
                && e.button == Some(PointerButton::Primary)
                && Some(e.target) == gestures.canvas.get()
                && let Some(p) = gestures.world(e.position, tree)
            {
                gestures.pick(p);
            }
            if e.kind == PointerEventKind::Move
                && let Ok(Some(mut pending)) = gestures.pending.get()
                && let Some(p) = gestures.world(e.position, tree)
            {
                pending.tip = p;
                let _ = gestures.pending.set(Some(pending));
            }
        });
        edit_actions(root, state).map_err(Error::from)
    }
}
fn edit_actions(mut root: View, state: EditorController) -> Result<View, UiError> {
    let mut bindings = vec![];
    for (name, key) in [
        ("delete", KeyCode::Delete),
        ("delete", KeyCode::Backspace),
        ("clear", KeyCode::Escape),
    ] {
        bindings.push(KeyBinding::new(
            name,
            [KeyChord::logical(
                LogicalKey::Named(key),
                Default::default(),
            )],
        ));
    }
    for meta in [false, true] {
        for shift in [false, true] {
            let mods = KeyModifiers {
                meta,
                control: !meta,
                shift,
                ..Default::default()
            };
            for ch in if shift { &["z", "Z"][..] } else { &["z"][..] } {
                bindings.push(KeyBinding::new(
                    if shift { "redo" } else { "undo" },
                    [KeyChord::logical(LogicalKey::Character((*ch).into()), mods)],
                ));
            }
        }
    }
    for name in ["undo", "redo", "clear", "delete"] {
        let s = state.clone();
        root = root.on_action(Action::new(name, name), move |_, _, _| match name {
            "undo" => {
                s.history.undo();
            }
            "redo" => {
                s.history.redo();
            }
            "clear" => s.clear(),
            _ => s.delete(),
        });
    }
    Ok(root.keymap(Keymap::new(bindings).map_err(|e| UiError::Style(e.to_string()))?))
}
