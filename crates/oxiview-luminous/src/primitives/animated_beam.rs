//! Bidirectional cubic Bézier optical fiber bus ([`AnimatedBeamHub`]) connecting 4 platform
//! input nodes through a central `Vello Hub` to 2 output nodes with clickable burst packets
//! and `live_stream: Signal<bool>` `0.0 FPS` idle discipline.

mod render;

use crate::LuminousLanguage;
use crate::palette::{LuminousPalette, LuminousTypeRole, luminous_text_style};
use oxiview_base::{Color, CornerRadii};
use oxiview_core::{
    AnimationStatus, FocusPolicy, NodeId, NodeSemantics, PointerEventKind, SemanticRole, UiError,
    UiTree, View, node, text,
};
use oxiview_platform::PointerButton;
use oxiview_reactive::{ReactiveError, Signal, effect};
use oxiview_style::{Edges, LayoutStyle, Length, Overflow, Position, Style};
use render::{STAGE_HEIGHT, build_fiber_primitives, bus_node_style, node_positions};
use std::{cell::RefCell, rc::Rc, time::Duration};

const BURST_DURATION_MS: u64 = 460;
const HUB_FLASH_MS: u64 = 260;
const AMBIENT_PERIOD_SECS: f64 = 2.6;

fn node_labels(lang: LuminousLanguage) -> [&'static str; 7] {
    [
        "AppKit 120Hz",
        "Win32 DirectComp",
        "Wayland Vulkan",
        lang.text("Subsecond Patch", "亚秒级热更新"),
        lang.text("Vello Hub", "Vello 枢纽"),
        lang.text("Metal Swapchain", "Metal 交换链"),
        lang.text("Snapshot Diff", "快照差异"),
    ]
}

fn burst_label(lang: LuminousLanguage, count: usize) -> String {
    format!("{}{count}", lang.text("Bursts: ", "脉冲次数："))
}

struct BurstPacket {
    fiber_idx: usize,
    launch_at: Duration,
    counted: bool,
}

struct BeamInner {
    lang: LuminousLanguage,
    palette: LuminousPalette,
    live_stream: Signal<bool>,
    packets: Vec<BurstPacket>,
    burst_count: usize,
    hub_flash_until: Option<Duration>,
    last_tick: Duration,
    origin: Option<Duration>,
    root_node: Option<NodeId>,
    fibers_node: Option<NodeId>,
    node_ids: [Option<NodeId>; 7],
    positions: [oxiview_base::Point; 7],
    hub_counter_node: Option<NodeId>,
    displayed_hub: Option<(usize, bool)>,
}

/// Handle controlling a mounted [`AnimatedBeamHub`].
#[derive(Clone)]
#[must_use]
pub struct AnimatedBeamHandle {
    inner: Rc<RefCell<BeamInner>>,
}

impl AnimatedBeamHandle {
    /// Fires a boosted burst packet from `node_index` (`0..4` left platforms, `4` Vello Hub,
    /// `5..7` right outputs) at timestamp `at`.
    ///
    /// # Errors
    /// Returns a tree error if waking the animation driver fails.
    pub fn trigger_burst(
        &self,
        tree: &mut UiTree,
        node_index: usize,
        at: Duration,
    ) -> Result<(), UiError> {
        let reduced = tree.reduced_motion();
        let (root, hub_counter, count, lang) = {
            let mut guard = self
                .inner
                .try_borrow_mut()
                .map_err(|_| UiError::HandlerBusy)?;
            guard.last_tick = at;
            if reduced {
                guard.burst_count = guard.burst_count.saturating_add(1);
            } else {
                enqueue_node_burst(&mut guard, node_index, at);
            }
            (
                guard.root_node,
                guard.hub_counter_node,
                guard.burst_count,
                guard.lang,
            )
        };
        if let Some(counter_id) = hub_counter
            && tree.contains(counter_id)
        {
            tree.set_text(counter_id, burst_label(lang, count))?;
        }
        if let Some(root_id) = root
            && tree.contains(root_id)
        {
            tree.wake_animation_driver(root_id)?;
        }
        Ok(())
    }

    /// Toggles ambient continuous fiber streaming (`0.0 FPS` idle when `false`).
    ///
    /// # Errors
    /// Returns a tree error if updating the signal or waking the driver fails.
    pub fn set_live_stream(&self, tree: &mut UiTree, enabled: bool) -> Result<(), UiError> {
        let root = {
            let guard = self.inner.borrow();
            let _ = guard.live_stream.set(enabled);
            guard.root_node
        };
        if let Some(root_id) = root
            && tree.contains(root_id)
        {
            tree.wake_animation_driver(root_id)?;
        }
        Ok(())
    }

    /// Returns the total number of burst packets received by `Vello Hub`.
    #[must_use]
    pub fn burst_count(&self) -> usize {
        self.inner.borrow().burst_count
    }

    /// Returns the number of burst packets currently in flight.
    #[must_use]
    pub fn active_packet_count(&self) -> usize {
        self.inner.borrow().packets.len()
    }

    /// Returns whether `Vello Hub` is currently displaying its arrival glow ring.
    #[must_use]
    pub fn is_hub_flashing(&self) -> bool {
        let guard = self.inner.borrow();
        guard
            .hub_flash_until
            .is_some_and(|until| guard.last_tick < until)
    }

    /// Returns the mounted node identity for `index` (`0..7`), if mounted.
    #[must_use]
    pub fn node_id(&self, index: usize) -> Option<NodeId> {
        self.inner.borrow().node_ids.get(index).copied().flatten()
    }
}

/// Interactive bidirectional cubic Bézier fiber bus with 4 platform nodes, central `Vello Hub`,
/// and 2 output nodes.
#[must_use]
pub struct AnimatedBeamHub {
    inner: Rc<RefCell<BeamInner>>,
}

impl AnimatedBeamHub {
    /// Creates a new [`AnimatedBeamHub`] bound to `live_stream` for `0.0 FPS` pause control.
    pub fn new(palette: LuminousPalette, live_stream: Signal<bool>) -> Self {
        Self {
            inner: Rc::new(RefCell::new(BeamInner {
                palette,
                lang: LuminousLanguage::default(),
                live_stream,
                packets: Vec::new(),
                burst_count: 0,
                hub_flash_until: None,
                last_tick: Duration::ZERO,
                origin: None,
                root_node: None,
                fibers_node: None,
                node_ids: [None; 7],
                positions: node_positions(640.0),
                hub_counter_node: None,
                displayed_hub: None,
            })),
        }
    }

    /// Sets the language of the built-in labels and accessibility text.
    pub fn language(self, lang: LuminousLanguage) -> Self {
        self.inner.borrow_mut().lang = lang;
        self
    }

    /// Returns a cloneable handle for triggering bursts and inspecting state.
    pub fn handle(&self) -> AnimatedBeamHandle {
        AnimatedBeamHandle {
            inner: Rc::clone(&self.inner),
        }
    }

    /// Builds the retained [`View`].
    pub fn view(self) -> View {
        let (palette, live_stream, lang) = {
            let guard = self.inner.borrow();
            (guard.palette, guard.live_stream, guard.lang)
        };

        let fibers_ref = Rc::clone(&self.inner);
        let fibers_layer = node()
            .style(Style {
                hit_test: false,
                border_color: Color::from_rgba8(0, 0, 0, 0),
                layout: LayoutStyle {
                    position: Position::Absolute,
                    inset: Edges::all(Length::Points(0.0)),
                    ..LayoutStyle::default()
                },
                ..Style::default()
            })
            .on_mount(move |id| {
                if let Ok(mut guard) = fibers_ref.try_borrow_mut() {
                    guard.fibers_node = Some(id);
                }
            });

        let node_views: Vec<View> = (0..7)
            .map(|idx| build_bus_node(palette, idx, Rc::clone(&self.inner)))
            .collect();

        let root_ref = Rc::clone(&self.inner);
        let layout_ref = Rc::clone(&self.inner);
        let driver_ref = Rc::clone(&self.inner);

        node()
            .style(Style {
                background: palette.well,
                border_color: palette.border_hairline,
                border_radii: CornerRadii::uniform(14.0),
                overflow: Overflow::Clip,
                layout: LayoutStyle {
                    position: Position::Relative,
                    height: Length::Points(STAGE_HEIGHT),
                    width: Length::Percent(1.0),
                    min_width: Length::Points(460.0),
                    border_width: Edges::all(1.0),
                    ..LayoutStyle::default()
                },
                ..Style::default()
            })
            .semantics(NodeSemantics::new(
                SemanticRole::Region,
                lang.text("Animated Beam Hub", "动态光束枢纽"),
            ))
            .on_mount(move |id| {
                if let Ok(mut guard) = root_ref.try_borrow_mut() {
                    guard.root_node = Some(id);
                }
            })
            .on_layout_change(move |tree, _, bounds| {
                let (positions, nodes, at) = {
                    let mut guard = layout_ref
                        .try_borrow_mut()
                        .map_err(|_| UiError::HandlerBusy)?;
                    guard.displayed_hub = None;
                    guard.positions = node_positions((bounds.size().width() - 2.0).max(458.0));
                    (guard.positions, guard.node_ids, guard.last_tick)
                };
                for (idx, node) in nodes.into_iter().enumerate() {
                    if let Some(id) = node {
                        tree.set_style(
                            id,
                            bus_node_style(palette, positions[idx], idx == 4, false),
                        )?;
                    }
                }
                step_beam_driver(tree, at, &layout_ref).map(|_| ())
            })
            .on_binding(move |root_id, sender| {
                effect(move || {
                    let _ = live_stream.get()?;
                    sender
                        .wake_animation_driver(root_id)
                        .map_err(|error| ReactiveError::User(error.to_string()))
                })
                .map(|_| ())
                .map_err(|error| UiError::Reactive(error.to_string()))
            })
            .child(fibers_layer)
            .children(node_views)
            .on_animation_frame(crate::controls::scroll_area::visible_frames(
                move |tree, _id, at| step_beam_driver(tree, at, &driver_ref),
            ))
    }
}

fn build_bus_node(palette: LuminousPalette, idx: usize, inner: Rc<RefCell<BeamInner>>) -> View {
    let is_hub = idx == 4;
    let lang = inner.borrow().lang;
    let label = node_labels(lang)[idx];
    let pos = inner.borrow().positions[idx];
    let mount_ref = Rc::clone(&inner);
    let click_ref = Rc::clone(&inner);

    let mut card = node()
        .style(bus_node_style(palette, pos, is_hub, false))
        .focusable(FocusPolicy::Tab)
        .semantics(NodeSemantics::new(SemanticRole::Button, label))
        .on_mount(move |id| {
            if let Ok(mut guard) = mount_ref.try_borrow_mut() {
                guard.node_ids[idx] = Some(id);
            }
        })
        .on_pointer(move |event, tree, commands| {
            if event.kind == PointerEventKind::Up && event.button == Some(PointerButton::Primary) {
                let Ok(mut guard) = click_ref.try_borrow_mut() else {
                    return;
                };
                if tree.reduced_motion() {
                    guard.burst_count = guard.burst_count.saturating_add(1);
                } else {
                    enqueue_node_burst(&mut guard, idx, event.timestamp);
                }
                if let Some(root_id) = guard.root_node {
                    commands.update(root_id, move |t| t.wake_animation_driver(root_id));
                }
            }
        })
        .child(text(
            label,
            luminous_text_style(
                if is_hub {
                    LuminousTypeRole::CardTitle
                } else {
                    LuminousTypeRole::ControlLabel
                },
                palette.text_primary,
            ),
        ));

    if is_hub {
        let counter_ref = Rc::clone(&inner);
        card = card.child(
            text(
                burst_label(lang, 0),
                luminous_text_style(LuminousTypeRole::MonoMeta, palette.cyan),
            )
            .on_mount(move |id| {
                if let Ok(mut guard) = counter_ref.try_borrow_mut() {
                    guard.hub_counter_node = Some(id);
                }
            }),
        );
    }
    card
}

fn enqueue_node_burst(guard: &mut BeamInner, node_index: usize, at: Duration) {
    match node_index {
        0..=3 => {
            guard.packets.push(BurstPacket {
                fiber_idx: node_index,
                launch_at: at,
                counted: false,
            });
            guard.packets.push(BurstPacket {
                fiber_idx: 4 + (node_index % 2),
                launch_at: at.saturating_add(Duration::from_millis(BURST_DURATION_MS / 2)),
                counted: true,
            });
        }
        4 => {
            guard.burst_count = guard.burst_count.saturating_add(1);
            guard.hub_flash_until = Some(at.saturating_add(Duration::from_millis(HUB_FLASH_MS)));
            for fiber_idx in 4..6 {
                guard.packets.push(BurstPacket {
                    fiber_idx,
                    launch_at: at,
                    counted: true,
                });
            }
        }
        5 | 6 => {
            guard.packets.push(BurstPacket {
                fiber_idx: node_index - 1,
                launch_at: at,
                counted: false,
            });
        }
        _ => {}
    }
}

fn step_beam_driver(
    tree: &mut UiTree,
    at: Duration,
    inner: &Rc<RefCell<BeamInner>>,
) -> Result<AnimationStatus, UiError> {
    let reduced = tree.reduced_motion();
    let (
        palette,
        primitives,
        hub_node,
        hub_counter,
        fibers_node,
        burst_count,
        hub_flashing,
        active,
    ) = {
        let mut guard = inner.try_borrow_mut().map_err(|_| UiError::HandlerBusy)?;
        guard.last_tick = at;
        let origin = *guard.origin.get_or_insert(at);
        let live = !reduced && guard.live_stream.get().unwrap_or(false);

        let mut arrived_count = 0usize;
        let mut flash_until = guard.hub_flash_until;
        let dur_secs = (BURST_DURATION_MS as f64) / 1000.0;
        let mut active_packets: Vec<(usize, f64)> = Vec::new();
        for pkt in &mut guard.packets {
            if at < pkt.launch_at {
                continue;
            }
            let t = at.saturating_sub(pkt.launch_at).as_secs_f64() / dur_secs;
            if t >= 1.0 {
                if !pkt.counted {
                    pkt.counted = true;
                    arrived_count = arrived_count.saturating_add(1);
                    let until = pkt
                        .launch_at
                        .saturating_add(Duration::from_millis(BURST_DURATION_MS + HUB_FLASH_MS));
                    flash_until = flash_until.max(Some(until));
                }
            } else {
                active_packets.push((pkt.fiber_idx, t.clamp(0.0, 1.0)));
            }
        }
        guard.burst_count = guard.burst_count.saturating_add(arrived_count);
        guard.packets.retain(|pkt| {
            at < pkt.launch_at || at.saturating_sub(pkt.launch_at).as_secs_f64() < dur_secs
        });
        guard.hub_flash_until = flash_until.filter(|&until| at < until);
        let hub_flashing = guard.hub_flash_until.is_some();

        let ambient_phase = if live {
            Some((at.saturating_sub(origin).as_secs_f64() / AMBIENT_PERIOD_SECS).rem_euclid(1.0))
        } else {
            None
        };
        let mut primitives = build_fiber_primitives(
            guard.palette,
            &guard.positions,
            ambient_phase,
            &active_packets,
        );
        // Each fiber has one track and two ambient strokes. Keep those slots
        // plus one two-packet burst when the viewport crosses the live boundary.
        crate::readout::reserve_draws(&mut primitives, render::FIBER_ENDPOINTS.len() * 3 + 4);
        let active = live || !guard.packets.is_empty() || hub_flashing;
        let count = guard.burst_count;
        let previous = guard.displayed_hub.replace((count, hub_flashing));
        (
            guard.palette,
            primitives,
            guard.node_ids[4].filter(|_| previous.is_none_or(|(_, flash)| flash != hub_flashing)),
            guard
                .hub_counter_node
                .filter(|_| previous.is_none_or(|(n, _)| n != count)),
            guard.fibers_node,
            guard.burst_count,
            hub_flashing,
            active,
        )
    };

    if let Some(id) = fibers_node
        && tree.contains(id)
    {
        tree.set_content(id, primitives)?;
    }
    if let Some(id) = hub_node
        && tree.contains(id)
    {
        tree.set_style(
            id,
            bus_node_style(palette, inner.borrow().positions[4], true, hub_flashing),
        )?;
    }
    if let Some(id) = hub_counter
        && tree.contains(id)
    {
        tree.set_text(id, burst_label(inner.borrow().lang, burst_count))?;
    }

    Ok(if active {
        AnimationStatus::Active
    } else {
        AnimationStatus::Settled
    })
}
