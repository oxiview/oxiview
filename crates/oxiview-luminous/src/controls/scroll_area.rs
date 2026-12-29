//! Floating `10pt` optical capsule scroll area wrapping [`oxiview_widgets::ScrollViewport`].

use crate::palette::LuminousPalette;
use oxiview_base::{Affine, Color, CornerRadii, PointerCursor, Rect};
use oxiview_core::{
    AnimationStatus, NodeId, NodeSemantics, PointerEventKind, ScrollAxes, SemanticRole, UiError,
    UiTree, View, node,
};
use oxiview_platform::PointerButton;
use oxiview_style::{
    Display, Edges, FlexDirection, LayoutStyle, Length, Overflow, Position, Style,
};
use oxiview_widgets::ScrollViewport;
use std::{cell::Cell, rc::Rc, time::Duration};

/// Total floating scrollbar track width in logical points.
pub const OPTICAL_TRACK_WIDTH: f64 = 10.0;

/// Transparent inset around the pill thumb yielding a `4pt` capsule.
pub const OPTICAL_THUMB_INSET: f64 = 3.0;

/// Visible pill thumb width in logical points.
pub const OPTICAL_THUMB_WIDTH: f64 = OPTICAL_TRACK_WIDTH - OPTICAL_THUMB_INSET * 2.0;

/// Scrollable container pairing [`ScrollViewport`] with a floating `10pt` optical capsule
/// scrollbar (`3pt` inset, `4pt` pill thumb in `scrollbar_idle` / `hover` / `active`).
#[derive(Clone)]
#[must_use]
pub struct LuminousScrollArea {
    palette: LuminousPalette,
    viewport: ScrollViewport,
    thumb_node: Rc<Cell<Option<NodeId>>>,
    track_node: Rc<Cell<Option<NodeId>>>,
}

impl LuminousScrollArea {
    /// Creates a new floating optical scroll area.
    pub fn new(palette: LuminousPalette) -> Self {
        Self {
            palette,
            viewport: ScrollViewport::default(),
            thumb_node: Rc::new(Cell::new(None)),
            track_node: Rc::new(Cell::new(None)),
        }
    }

    /// Returns the underlying [`ScrollViewport`] handle.
    #[must_use]
    pub fn viewport(&self) -> &ScrollViewport {
        &self.viewport
    }

    /// Returns the mounted inner scroll viewport node identity, if mounted.
    #[must_use]
    pub fn viewport_node(&self) -> Option<NodeId> {
        self.viewport.node()
    }

    /// Returns the mounted floating optical thumb node identity, if mounted.
    #[must_use]
    pub fn thumb_node(&self) -> Option<NodeId> {
        self.thumb_node.get()
    }

    /// Builds a vertically scrollable optical surface around `content`.
    pub fn vertical(&self, name: &str, content: View) -> View {
        let track = build_optical_track(
            self.palette,
            name,
            self.viewport.clone(),
            Rc::clone(&self.thumb_node),
            Rc::clone(&self.track_node),
        );
        let vp_view = self
            .viewport
            .mount_auto(
                ScrollAxes::VERTICAL,
                node().style(viewport_style()).child(content),
            )
            .on_setup(|tree, id| {
                tree.set_attachment(id, DeferredFrames::default())?;
                tree.add_scroll_listener(id, move |_, tree| resume_visible_frames(tree, id))
            });

        let root_style = Style {
            border_color: Color::from_rgba8(0, 0, 0, 0),
            layout: LayoutStyle {
                position: Position::Relative,
                flex_direction: FlexDirection::Row,
                flex_grow: 1.0,
                min_width: Length::Points(0.0),
                min_height: Length::Points(0.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        };

        node()
            .style(root_style)
            .semantics(NodeSemantics::new(SemanticRole::ScrollArea, name))
            .child(vp_view)
            .child(track)
    }
}

fn build_optical_track(
    palette: LuminousPalette,
    name: &str,
    viewport: ScrollViewport,
    thumb_cell: Rc<Cell<Option<NodeId>>>,
    track_cell: Rc<Cell<Option<NodeId>>>,
) -> View {
    let hovered = Rc::new(Cell::new(false));
    let dragging = Rc::new(Cell::new(false));
    let drag_start_y = Rc::new(Cell::new(0.0));
    let drag_start_offset = Rc::new(Cell::new(0.0));

    let observer_viewport = viewport.clone();
    let observer_thumb = Rc::clone(&thumb_cell);
    let observer_hover = Rc::clone(&hovered);
    let observer_drag = Rc::clone(&dragging);
    let thumb_mount = Rc::clone(&thumb_cell);
    let thumb = node()
        .style(thumb_style(palette.scrollbar_idle, 0.0, 0.0))
        .on_mount(move |id| thumb_mount.set(Some(id)));

    node()
        .style(track_style())
        .semantics(NodeSemantics::new(SemanticRole::Scrollbar, name))
        .on_mount(move |id| track_cell.set(Some(id)))
        .on_setup(move |tree, track| {
            let vp = observer_viewport.node().ok_or(UiError::ScrollUnavailable)?;
            let thumb_id = observer_thumb.get().ok_or(UiError::ScrollUnavailable)?;
            tree.add_scroll_listener(vp, move |_, tree| {
                let color = thumb_color(palette, observer_hover.get(), observer_drag.get());
                sync_optical_thumb(tree, vp, track, thumb_id, color)
            })
        })
        .on_pointer(move |event, tree, commands| {
            let target = event.current_target;
            match event.kind {
                PointerEventKind::Enter => hovered.set(true),
                PointerEventKind::Leave => hovered.set(false),
                PointerEventKind::Down if event.button == Some(PointerButton::Primary) => {
                    dragging.set(true);
                    drag_start_y.set(event.position.y());
                    if let Some(vp) = viewport.node()
                        && let Ok(state) = tree.scroll_state(vp)
                    {
                        drag_start_offset.set(state.offset.y());
                    }
                    commands.capture(target);
                    commands.stop_propagation();
                }
                PointerEventKind::Move if dragging.get() => {
                    if let Some(vp) = viewport.node()
                        && let Ok(state) = tree.scroll_state(vp)
                        && let Ok(track_rect) = tree.bounds(target)
                    {
                        let usable =
                            (track_rect.size().height() - OPTICAL_THUMB_INSET * 2.0).max(1.0);
                        let (_, thumb_h) = compute_thumb_span(
                            state.viewport.height(),
                            state.max_offset.y(),
                            state.offset.y(),
                            usable,
                        );
                        let travel = (usable - thumb_h).max(1.0);
                        let delta = event.position.y() - drag_start_y.get();
                        let next_y = (drag_start_offset.get()
                            + (delta / travel) * state.max_offset.y())
                        .clamp(0.0, state.max_offset.y());
                        commands.update(vp, move |tree| {
                            let cur = tree.scroll_state(vp)?;
                            tree.set_scroll_offset(
                                vp,
                                oxiview_base::Point::new(cur.offset.x(), next_y),
                            )?;
                            Ok(())
                        });
                    }
                }
                PointerEventKind::Cancel => dragging.set(false),
                PointerEventKind::Up if dragging.replace(false) => {
                    commands.release_capture(target);
                }
                _ => {}
            }
            let color = thumb_color(palette, hovered.get(), dragging.get());
            if let Some(thumb_id) = thumb_cell.get()
                && let Some(vp) = viewport.node()
            {
                crate::pointer::update(tree, commands, target, move |tree| {
                    sync_optical_thumb(tree, vp, target, thumb_id, color)
                });
            }
        })
        .child(thumb)
}

fn sync_optical_thumb(
    tree: &mut UiTree,
    vp: NodeId,
    track: NodeId,
    thumb: NodeId,
    color: Color,
) -> Result<(), UiError> {
    if !tree.contains(vp) || !tree.contains(track) || !tree.contains(thumb) {
        return Ok(());
    }
    let state = tree.scroll_state(vp)?;
    let usable = (state.viewport.height() - OPTICAL_THUMB_INSET * 2.0).max(0.0);
    let (top, height) = compute_thumb_span(
        state.viewport.height(),
        state.max_offset.y(),
        state.offset.y(),
        usable,
    );
    tree.set_style(thumb, thumb_style(color, top, height))?;
    tree.set_visible(track, height > 0.0)?;
    Ok(())
}

fn compute_thumb_span(viewport: f64, max_offset: f64, offset: f64, track: f64) -> (f64, f64) {
    if max_offset <= 0.0 || track <= 0.0 {
        return (0.0, 0.0);
    }
    let min_h = track.min(24.0);
    let total = (viewport + max_offset).max(1.0);
    let height = (track * viewport / total).clamp(min_h, track);
    let ratio = (offset / max_offset).clamp(0.0, 1.0);
    let top = (track - height).max(0.0) * ratio;
    (top, height)
}

fn thumb_color(palette: LuminousPalette, hovered: bool, dragging: bool) -> Color {
    if dragging {
        palette.scrollbar_active
    } else if hovered {
        palette.scrollbar_hover
    } else {
        palette.scrollbar_idle
    }
}

fn viewport_style() -> Style {
    Style {
        overflow: Overflow::Clip,
        border_color: Color::from_rgba8(0, 0, 0, 0),
        layout: LayoutStyle {
            display: Display::Block,
            position: Position::Relative,
            flex_grow: 1.0,
            min_width: Length::Points(0.0),
            min_height: Length::Points(0.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

fn track_style() -> Style {
    Style {
        background: Color::from_rgba8(0, 0, 0, 0),
        border_color: Color::from_rgba8(0, 0, 0, 0),
        cursor: Some(PointerCursor::Hand),
        layout: LayoutStyle {
            position: Position::Absolute,
            width: Length::Points(OPTICAL_TRACK_WIDTH),
            inset: Edges {
                top: Length::Points(0.0),
                right: Length::Points(0.0),
                bottom: Length::Points(0.0),
                left: Length::Auto,
            },
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

fn thumb_style(color: Color, top: f64, height: f64) -> Style {
    Style {
        hit_test: false,
        background: color,
        transform: Affine::new([1., 0., 0., 1., 0., top]),
        border_color: Color::from_rgba8(0, 0, 0, 0),
        border_radii: CornerRadii::uniform(OPTICAL_THUMB_WIDTH * 0.5),
        layout: LayoutStyle {
            position: Position::Absolute,
            width: Length::Points(OPTICAL_THUMB_WIDTH),
            height: Length::Points(height.max(0.0)),
            inset: Edges {
                left: Length::Points(OPTICAL_THUMB_INSET),
                top: Length::Points(OPTICAL_THUMB_INSET),
                right: Length::Auto,
                bottom: Length::Auto,
            },
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

// Only look up the owning clip for a driver that would otherwise be ticking.
// A scroll listener revisits deferred nodes, never all the viewport's children.
#[derive(Default)]
struct DeferredFrames(Vec<NodeId>);

fn intersects(bounds: Rect, clip: Rect) -> bool {
    let [x, y, right, bottom] = bounds.edges();
    let [cx, cy, cr, cb] = clip.edges();
    x < cr && right > cx && y < cb && bottom > cy
}

fn resume_visible_frames(tree: &mut UiTree, viewport: NodeId) -> Result<(), UiError> {
    let Some(frames) = tree.attachment_mut::<DeferredFrames>(viewport)? else {
        return Ok(());
    };
    if frames.0.is_empty() {
        return Ok(());
    }
    let mut waiting = std::mem::take(&mut frames.0);
    let clip = tree.scroll_viewport_bounds(viewport)?;
    let mut i = 0;
    while i < waiting.len() {
        let id = waiting[i];
        if tree.contains(id) {
            if !intersects(tree.bounds(id)?, clip) {
                i += 1;
                continue;
            }
            tree.wake_animation_driver(id)?;
        }
        waiting.swap_remove(i);
    }
    if let Some(frames) = tree.attachment_mut::<DeferredFrames>(viewport)? {
        frames.0 = waiting;
    }
    Ok(())
}

pub(crate) fn defer_clipped_frame(tree: &mut UiTree, id: NodeId) -> Result<bool, UiError> {
    let mut parent = tree.parent(id)?;
    while let Some(viewport) = parent {
        if tree.attachment::<DeferredFrames>(viewport)?.is_some()
            && !intersects(tree.bounds(id)?, tree.scroll_viewport_bounds(viewport)?)
            && let Some(frames) = tree.attachment_mut::<DeferredFrames>(viewport)?
        {
            if !frames.0.contains(&id) {
                frames.0.push(id);
            }
            return Ok(true);
        }
        parent = tree.parent(viewport)?;
    }
    Ok(false)
}

pub(crate) fn visible_frames(
    mut sample: impl FnMut(&mut UiTree, NodeId, Duration) -> Result<AnimationStatus, UiError>,
) -> impl FnMut(&mut UiTree, NodeId, Duration) -> Result<AnimationStatus, UiError> {
    // The initial sample also installs retained drawing slots for static content.
    let mut initialized = false;
    move |tree, id, at| {
        if initialized && defer_clipped_frame(tree, id)? {
            return Ok(AnimationStatus::Settled);
        }
        initialized = true;
        sample(tree, id, at)
    }
}
