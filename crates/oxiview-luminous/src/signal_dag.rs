//! Draggable 4-node reactive [`SignalPulseDag`] with real-time cubic Bézier wires,
//! multi-hop damped light packets, and zero-copy `2.5x` [`OpticalLoupe`] (`NodeKind::Reference`).

mod driver;
mod render;
mod styles;

use crate::error::Error;
use crate::palette::{LuminousPalette, LuminousSprings, LuminousTypeRole, luminous_text_style};
use driver::{handle_stage_pointer, paint_dag, step_dag_driver};
use oxiview_base::Point;
use oxiview_core::{
    Action, FocusPolicy, KeyBinding, KeyChord, Keymap, NodeId, NodeSemantics, PointerEventKind,
    SemanticRole, UiError, UiTree, View, node, text,
};
use oxiview_platform::{KeyModifiers, LogicalKey, PointerButton};
use oxiview_reactive::{ReactiveError, Signal, effect, signal};
use oxiview_style::motion::{Motion, MotionSpec};
use oxiview_widgets::TextField;
use render::{CARD_HEIGHT, STAGE_HEIGHT, filtered_row_count};
use std::{cell::RefCell, rc::Rc, time::Duration};
use styles::{
    dag_card_style, dag_root_style, loupe_badge_style, loupe_lens_style, loupe_overlay_style,
    overlay_fill_style, stage_content_style,
};

pub(crate) use render::port_curve;
pub use render::{DagNodeId, DagNodeState, LOUPE_MAGNIFICATION, OpticalLoupe, edge_bezier_path};

const PACKET_COUNT: usize = 3;
const COUNT_CELL: crate::readout::Readout =
    crate::readout::Readout::new(108., 16., oxiview_style::Alignment::Start);
const PACKET_STAGGER_MS: u64 = 110;
pub(super) const HOP_DURATION_MS: u64 = 280;
pub(super) const FLASH_DURATION_MS: u64 = 240;

pub(super) struct PulsePacket {
    pub(super) launch_at: Duration,
    pub(super) delivered_hops: [bool; 3],
}

#[derive(Clone, Copy)]
pub(super) struct DagDrag {
    pub(super) node: DagNodeId,
    pub(super) grab_offset: Point,
}

pub(super) struct DagState {
    language: crate::LuminousLanguage,
    pub(super) palette: LuminousPalette,
    pub(super) query: Signal<String>,
    pub(super) positions: [Point; 4],
    stage_width: f64,
    pub(super) card_nodes: [Option<NodeId>; 4],
    pub(super) node_flashes: [Option<Duration>; 4],
    pub(super) packets: Vec<PulsePacket>,
    pub(super) memo_hits: usize,
    pub(super) drag: Option<DagDrag>,
    pub(super) loupe: OpticalLoupe,
    pub(super) loupe_active: bool,
    pub(super) loupe_x: Option<Motion>,
    pub(super) loupe_y: Option<Motion>,
    pub(super) loupe_pos: Point,
    pub(super) last_tick: Duration,
    pub(super) root_node: Option<NodeId>,
    pub(super) stage_content_node: Option<NodeId>,
    pub(super) wires_node: Option<NodeId>,
    pub(super) memo_text_node: Option<NodeId>,
    pub(super) table_text_node: Option<NodeId>,
    pub(super) loupe_overlay_node: Option<NodeId>,
    pub(super) loupe_ref_node: Option<NodeId>,
}

impl DagState {
    fn new(palette: LuminousPalette, query: Signal<String>) -> Self {
        Self {
            language: crate::LuminousLanguage::default(),
            palette,
            query,
            positions: render::initial_positions(820.0),
            stage_width: 0.0,
            card_nodes: [None; 4],
            node_flashes: [None; 4],
            packets: Vec::new(),
            memo_hits: 0,
            drag: None,
            loupe: OpticalLoupe::default(),
            loupe_active: false,
            loupe_x: Motion::new(320.0).ok(),
            loupe_y: Motion::new(130.0).ok(),
            loupe_pos: Point::new(320.0, 130.0),
            last_tick: Duration::ZERO,
            root_node: None,
            stage_content_node: None,
            wires_node: None,
            memo_text_node: None,
            table_text_node: None,
            loupe_overlay_node: None,
            loupe_ref_node: None,
        }
    }

    pub(super) fn current_filtered_count(&self) -> usize {
        let q = self.query.get().unwrap_or_default();
        filtered_row_count(&q, self.memo_hits)
    }
}

/// Handle controlling and inspecting a mounted [`SignalPulseDag`].
#[derive(Clone)]
#[must_use]
pub struct SignalDagHandle {
    state: Rc<RefCell<DagState>>,
}

impl SignalDagHandle {
    /// Launches 3 staggered multi-hop light packets across edges `A -> B -> C -> D`.
    ///
    /// # Errors
    /// Returns a tree error if the animation driver or nodes cannot be updated.
    pub fn fire_pulse(&self, tree: &mut UiTree, at: Duration) -> Result<(), UiError> {
        let reduced = tree.reduced_motion();
        let root_id = {
            let mut guard = self
                .state
                .try_borrow_mut()
                .map_err(|_| UiError::HandlerBusy)?;
            let now = at.max(guard.last_tick);
            guard.last_tick = now;
            if reduced {
                guard.memo_hits = guard.memo_hits.saturating_add(PACKET_COUNT);
                guard.packets.clear();
                guard.node_flashes = [None; 4];
            } else {
                for i in 0..PACKET_COUNT {
                    let launch_at = now.saturating_add(Duration::from_millis(
                        (i as u64).saturating_mul(PACKET_STAGGER_MS),
                    ));
                    guard.packets.push(PulsePacket {
                        launch_at,
                        delivered_hops: [false; 3],
                    });
                }
            }
            guard.root_node
        };
        paint_dag(tree, &self.state, at)?;
        if !reduced
            && let Some(root) = root_id
            && tree.contains(root)
        {
            tree.wake_animation_driver(root)?;
        }
        Ok(())
    }

    /// Completes in-flight deliveries when a viewport stops showing this graph.
    /// The next pending tick draws its settled state without scheduling another frame.
    pub fn settle_pulses(&self) {
        if let Ok(mut graph) = self.state.try_borrow_mut() {
            let pending = graph
                .packets
                .iter()
                .filter(|packet| !packet.delivered_hops[0])
                .count();
            graph.memo_hits = graph.memo_hits.saturating_add(pending);
            graph.packets.clear();
            graph.node_flashes = [None; 4];
        }
    }

    /// Moves a DAG node card to `position` (stage-local) and recomputes cubic Bézier wires.
    ///
    /// # Errors
    /// Returns a tree error if the node style or wires cannot be updated.
    pub fn move_node(
        &self,
        tree: &mut UiTree,
        node_id: DagNodeId,
        position: Point,
    ) -> Result<(), UiError> {
        let at = {
            let mut guard = self
                .state
                .try_borrow_mut()
                .map_err(|_| UiError::HandlerBusy)?;
            guard.positions[node_id.index()] = Point::new(
                position.x().max(8.0),
                position.y().clamp(8.0, STAGE_HEIGHT - CARD_HEIGHT - 8.0),
            );
            guard.last_tick
        };
        paint_dag(tree, &self.state, at)
    }

    /// Tracks a logical window point using the scrolled stage bounds. Outside the stage
    /// the lens is hidden. `at` is monotonic input time.
    ///
    /// # Errors
    /// Returns a tree error if the live stage or lens cannot be updated.
    pub fn set_loupe_in_viewport(
        &self,
        tree: &mut UiTree,
        active: bool,
        point: Point,
        at: Duration,
    ) -> Result<(), UiError> {
        let Some(stage) = self.stage_content_node().filter(|id| tree.contains(*id)) else {
            return Ok(());
        };
        let [x0, y0, x1, y1] = tree.bounds(stage)?.edges();
        let visible =
            active && point.x() >= x0 && point.x() < x1 && point.y() >= y0 && point.y() < y1;
        if !visible && !self.is_loupe_active() {
            return Ok(());
        }
        self.set_loupe_active(
            tree,
            visible,
            Point::new(point.x() - x0, point.y() - y0),
            at,
        )
    }

    /// Activates or deactivates the `2.5x` circular [`OpticalLoupe`] at a stage-local
    /// logical point `position` and monotonic input time `at`,
    /// installing or clearing `UiTree::set_subtree_reference` on the loupe lens.
    ///
    /// # Errors
    /// Returns a tree error if the subtree reference or animation driver fails.
    pub fn set_loupe_active(
        &self,
        tree: &mut UiTree,
        active: bool,
        position: Point,
        at: Duration,
    ) -> Result<(), UiError> {
        let reduced = tree.reduced_motion();
        let (root_id, ref_id, stage_id, overlay_id, loupe, pos) = {
            let mut guard = self
                .state
                .try_borrow_mut()
                .map_err(|_| UiError::HandlerBusy)?;
            let now = at.max(guard.last_tick);
            guard.last_tick = now;
            let was_active = guard.loupe_active;
            guard.loupe_active = active;
            if active {
                if !was_active || reduced {
                    guard.loupe_pos = position;
                    guard.loupe_x = Motion::new(position.x()).ok();
                    guard.loupe_y = Motion::new(position.y()).ok();
                } else {
                    let spec = MotionSpec::Spring(LuminousSprings::LOUPE_FOLLOW);
                    if let Some(mx) = &mut guard.loupe_x {
                        let _ = mx.retarget(position.x(), spec, now);
                    }
                    if let Some(my) = &mut guard.loupe_y {
                        let _ = my.retarget(position.y(), spec, now);
                    }
                }
            }
            (
                guard.root_node,
                guard.loupe_ref_node,
                guard.stage_content_node,
                guard.loupe_overlay_node,
                guard.loupe,
                guard.loupe_pos,
            )
        };

        if let Some(r_id) = ref_id
            && tree.contains(r_id)
        {
            if active
                && let Some(s_id) = stage_id
                && tree.contains(s_id)
            {
                tree.set_subtree_reference(r_id, Some((s_id, loupe.magnification_affine(pos))))?;
            } else {
                tree.set_subtree_reference(r_id, None)?;
            }
        }
        if let Some(ov_id) = overlay_id
            && tree.contains(ov_id)
        {
            tree.set_style(ov_id, loupe_overlay_style(pos, active))?;
        }
        if active
            && !reduced
            && let Some(root) = root_id
            && tree.contains(root)
        {
            tree.wake_animation_driver(root)?;
        }
        Ok(())
    }

    /// Returns the live `Signal<String>` backing the embedded `TextField`.
    #[must_use]
    pub fn query_signal(&self) -> Signal<String> {
        self.state.borrow().query
    }

    /// Returns the current stage-local position of `node_id`.
    #[must_use]
    pub fn node_position(&self, node_id: DagNodeId) -> Point {
        self.state.borrow().positions[node_id.index()]
    }

    /// Returns the current `Memo<Filtered>` count.
    #[must_use]
    pub fn memo_filtered_count(&self) -> usize {
        self.state.borrow().current_filtered_count()
    }

    /// Returns the number of pulse arrivals recorded at `Memo<Filtered>`.
    #[must_use]
    pub fn memo_pulse_hits(&self) -> usize {
        self.state.borrow().memo_hits
    }

    /// Returns whether the [`OpticalLoupe`] is currently active.
    #[must_use]
    pub fn is_loupe_active(&self) -> bool {
        self.state.borrow().loupe_active
    }

    /// Returns the mounted node carrying `NodeKind::Reference` for [`OpticalLoupe`].
    #[must_use]
    pub fn loupe_reference_node(&self) -> Option<NodeId> {
        self.state.borrow().loupe_ref_node
    }

    /// Returns the mounted stage content node referenced by [`OpticalLoupe`].
    #[must_use]
    pub fn stage_content_node(&self) -> Option<NodeId> {
        self.state.borrow().stage_content_node
    }

    /// Returns the mounted cubic Bézier wire layer node.
    #[must_use]
    pub fn wires_node(&self) -> Option<NodeId> {
        self.state.borrow().wires_node
    }
}

/// Interactive 4-node reactive Signal DAG (`Signal<Query> -> Memo<Filtered> ->
/// OpticalGlassPass -> VirtualTable`) with draggable cards, cubic Bézier wires,
/// multi-hop light packets, and zero-copy `2.5x` [`OpticalLoupe`].
#[must_use]
pub struct SignalPulseDag {
    state: Rc<RefCell<DagState>>,
}

impl SignalPulseDag {
    /// Creates a new reactive Signal DAG bound to `query`.
    pub fn new(palette: LuminousPalette, query: Signal<String>) -> Self {
        Self {
            state: Rc::new(RefCell::new(DagState::new(palette, query))),
        }
    }

    /// Creates a new reactive Signal DAG with an internal initial query signal.
    ///
    /// # Errors
    /// Returns [`Error::InvalidGeometry`] if the reactive signal cannot be allocated.
    pub fn with_initial_query(
        palette: LuminousPalette,
        initial: impl Into<String>,
    ) -> Result<Self, Error> {
        let query = signal(initial.into()).map_err(|_| Error::InvalidGeometry)?;
        Ok(Self::new(palette, query))
    }

    /// Selects labels for the query, counters and optical loupe.
    pub fn language(self, lang: crate::LuminousLanguage) -> Self {
        self.state.borrow_mut().language = lang;
        self
    }

    /// Returns a cloneable handle for firing pulses, moving nodes, or toggling the loupe.
    pub fn handle(&self) -> SignalDagHandle {
        SignalDagHandle {
            state: Rc::clone(&self.state),
        }
    }

    /// Builds the retained [`View`].
    pub fn view(self) -> View {
        let palette = self.state.borrow().palette;
        let query = self.state.borrow().query;
        let (mount_root, mount_stage, mount_wires) = (
            Rc::clone(&self.state),
            Rc::clone(&self.state),
            Rc::clone(&self.state),
        );
        let (pointer_stage, driver_state, bind_state) = (
            Rc::clone(&self.state),
            Rc::clone(&self.state),
            Rc::clone(&self.state),
        );
        let setup_handle = self.handle();
        let layout_state = Rc::clone(&self.state);

        let wires_layer = node().style(overlay_fill_style()).on_mount(move |id| {
            if let Ok(mut guard) = mount_wires.try_borrow_mut() {
                guard.wires_node = Some(id);
            }
        });
        let cards: Vec<View> = DagNodeId::ALL
            .into_iter()
            .map(|dag_id| build_dag_card(&self.state, dag_id, palette, query))
            .collect();

        let stage_content = node()
            .style(stage_content_style())
            .on_layout_change(move |tree, _, bounds| {
                driver::layout_graph(tree, &layout_state, bounds.size())
            })
            .on_mount(move |id| {
                if let Ok(mut guard) = mount_stage.try_borrow_mut() {
                    guard.stage_content_node = Some(id);
                }
            })
            .on_pointer(move |event, tree, commands| {
                handle_stage_pointer(event, tree, commands, &pointer_stage);
            })
            .child(crate::DotGrid::Diagram.view(palette))
            .child(wires_layer)
            .children(cards);

        node()
            .style(dag_root_style(palette))
            .focusable(FocusPolicy::Tab)
            .semantics(NodeSemantics::new(
                SemanticRole::Region,
                "Reactive signal propagation DAG",
            ))
            .on_mount(move |id| {
                if let Ok(mut guard) = mount_root.try_borrow_mut() {
                    guard.root_node = Some(id);
                }
            })
            .on_setup(move |tree, root_id| install_loupe_shortcut(tree, root_id, setup_handle))
            .on_binding(move |root_id, sender| {
                effect(move || {
                    let _ = query.get()?;
                    let st = Rc::clone(&bind_state);
                    sender
                        .update(root_id, move |tree| {
                            let at = st.borrow().last_tick;
                            paint_dag(tree, &st, at)
                        })
                        .map_err(|error| ReactiveError::User(error.to_string()))
                })
                .map(|_| ())
                .map_err(|error| UiError::Reactive(error.to_string()))
            })
            .on_animation_frame(move |tree, _root_id, at| step_dag_driver(tree, at, &driver_state))
            .child(stage_content)
            .child(build_loupe_overlay(&self.state, palette))
    }
}

fn install_loupe_shortcut(
    tree: &mut UiTree,
    root_id: NodeId,
    handle: SignalDagHandle,
) -> Result<(), UiError> {
    let toggle_action = "oxiview.luminous.dag.toggle-loupe";
    tree.register_action(
        root_id,
        Action::new(toggle_action, "Toggle 2.5x Optical Loupe"),
        move |_, _, commands| {
            let active = !handle.is_loupe_active();
            let pos = handle.state.borrow().loupe_pos;
            let at = handle.state.borrow().last_tick;
            let h_apply = handle.clone();
            commands.update(root_id, move |tree| {
                h_apply.set_loupe_active(tree, active, pos, at)
            });
        },
    )?;
    let chord = KeyChord::logical(
        LogicalKey::Character("l".into()),
        KeyModifiers {
            shift: true,
            ..KeyModifiers::default()
        },
    );
    let keymap = Keymap::new([KeyBinding::new(toggle_action, [chord])])
        .map_err(|error| UiError::View(error.to_string()))?;
    tree.set_keymap(root_id, keymap)
}

fn build_dag_card(
    state: &Rc<RefCell<DagState>>,
    dag_id: DagNodeId,
    palette: LuminousPalette,
    query: Signal<String>,
) -> View {
    let lang = state.borrow().language;
    let pos = state.borrow().positions[dag_id.index()];
    let (mount_state, drag_state) = (Rc::clone(state), Rc::clone(state));
    let mono = |c| luminous_text_style(LuminousTypeRole::MonoMeta, c);

    let body_view = match dag_id {
        DagNodeId::Query => {
            let field = TextField::new(query.get().unwrap_or_default())
                .with_placeholder(lang.text("Filter query…", "过滤查询…"));
            field.bound_view(
                lang.text("Signal query", "信号查询"),
                mono(palette.text_primary),
                query,
            )
        }
        DagNodeId::Memo => {
            let st = Rc::clone(state);
            COUNT_CELL.view().on_mount(move |id| {
                if let Ok(mut guard) = st.try_borrow_mut() {
                    guard.memo_text_node = Some(id);
                }
            })
        }
        DagNodeId::GlassPass => text(
            lang.text("σ=18pt · Squircle SDF", "σ=18pt · 超椭圆 SDF"),
            mono(palette.text_secondary),
        ),
        DagNodeId::VirtualTable => {
            let st = Rc::clone(state);
            COUNT_CELL.view().on_mount(move |id| {
                if let Ok(mut guard) = st.try_borrow_mut() {
                    guard.table_text_node = Some(id);
                }
            })
        }
    };

    node()
        .style(dag_card_style(palette, dag_id, pos, 0.0))
        .semantics(NodeSemantics::new(SemanticRole::Region, dag_id.title()))
        .on_mount(move |id| {
            if let Ok(mut guard) = mount_state.try_borrow_mut() {
                guard.card_nodes[dag_id.index()] = Some(id);
            }
        })
        .on_pointer(move |event, _, commands| {
            if event.kind == PointerEventKind::Down && event.button == Some(PointerButton::Primary)
            {
                if let Ok(mut guard) = drag_state.try_borrow_mut() {
                    guard.drag = Some(DagDrag {
                        node: dag_id,
                        grab_offset: event.local_position,
                    });
                }
                commands.stop_propagation();
            }
        })
        .child(text(
            dag_id.title(),
            mono(match dag_id {
                DagNodeId::Query => palette.text_primary,
                DagNodeId::Memo => palette.iris,
                DagNodeId::GlassPass => palette.cyan,
                DagNodeId::VirtualTable => palette.emerald,
            }),
        ))
        .child(body_view)
}

fn build_loupe_overlay(state: &Rc<RefCell<DagState>>, palette: LuminousPalette) -> View {
    let (mount_overlay, mount_ref) = (Rc::clone(state), Rc::clone(state));
    let ref_node = node().style(overlay_fill_style()).on_mount(move |id| {
        if let Ok(mut guard) = mount_ref.try_borrow_mut() {
            guard.loupe_ref_node = Some(id);
        }
    });
    let lens = node().style(loupe_lens_style(palette)).child(ref_node);
    let badge = node().style(loupe_badge_style(palette)).child(text(
        state.borrow().language.text("2.5× LOUPE", "2.5× 放大镜"),
        luminous_text_style(LuminousTypeRole::Keycap, palette.incandescent),
    ));

    node()
        .style(loupe_overlay_style(Point::new(0.0, 0.0), false))
        .on_mount(move |id| {
            if let Ok(mut guard) = mount_overlay.try_borrow_mut() {
                guard.loupe_overlay_node = Some(id);
            }
        })
        .child(lens)
        .child(badge)
}
