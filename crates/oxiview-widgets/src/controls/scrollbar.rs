//! Scrollbar interaction, thumb geometry, and viewport synchronization.

use super::scroll_area::ScrollViewport;
use super::theme::ensure_theme;
use super::{Handle, px, update_semantics};
use oxiview_base::{Point, Size};
use oxiview_core::{
    Action, FocusPolicy, KeyBinding, KeyChord, Keymap, NodeId, NodeSemantics, NumericSemantics,
    PointerEventKind, ScrollState, SemanticRole, UiCommandSender, UiError, UiTree, View, node,
};
use oxiview_platform::{KeyCode, KeyModifiers, LogicalKey, PointerButton};
use oxiview_style::{
    Edges, LayoutPatch, LayoutStyle, Length, Position, Style, StylePatch, linear::LinearMetrics,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

pub(super) const TRACK_THICKNESS: f64 = LinearMetrics::SPACE_3;
const THUMB_THICKNESS: f64 = LinearMetrics::SPACE_2;
const THUMB_INSET: f64 = (TRACK_THICKNESS - THUMB_THICKNESS) / 2.;

/// The axis of a scrollbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollbarAxis {
    /// Left to right.
    Horizontal,
    /// Top to bottom.
    Vertical,
}

impl ScrollbarAxis {
    fn coordinate(self, point: Point) -> f64 {
        match self {
            Self::Horizontal => point.x(),
            Self::Vertical => point.y(),
        }
    }

    fn length(self, size: Size) -> f64 {
        match self {
            Self::Horizontal => size.width(),
            Self::Vertical => size.height(),
        }
    }

    pub(super) fn metrics_from(self, state: ScrollState) -> ScrollbarMetrics {
        match self {
            Self::Horizontal => ScrollbarMetrics {
                viewport: state.viewport.width(),
                maximum: state.max_offset.x(),
                offset: state.offset.x(),
            },
            Self::Vertical => ScrollbarMetrics {
                viewport: state.viewport.height(),
                maximum: state.max_offset.y(),
                offset: state.offset.y(),
            },
        }
    }
}

/// Current geometry of the viewport represented by a scrollbar, in logical points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollbarMetrics {
    /// Visible extent on the selected axis.
    pub viewport: f64,
    /// Maximum legal offset.
    pub maximum: f64,
    /// Current offset.
    pub offset: f64,
}

impl ScrollbarMetrics {
    fn thumb(self, track: f64) -> (f64, f64) {
        if !self.maximum.is_finite()
            || !self.viewport.is_finite()
            || !self.offset.is_finite()
            || !track.is_finite()
            || self.maximum <= 0.
            || track <= 0.
        {
            return (0., 0.);
        }
        let lo = track.min(22.);
        let hi = track.max(lo);
        let viewport = self.viewport.max(0.);
        let raw_length = track * viewport / (viewport + self.maximum);
        let length = if raw_length.is_finite() {
            raw_length.clamp(lo, hi)
        } else {
            lo
        };
        let ratio = self.offset / self.maximum;
        let ratio_hi = 1.0_f64.max(0.);
        let clamped_ratio = if ratio.is_finite() {
            ratio.clamp(0., ratio_hi)
        } else {
            0.
        };
        let start = (track - length).max(0.) * clamped_ratio;
        (start, length)
    }
}

/// Window-thread scrollbar handle. It proposes offsets and the viewport remains authoritative.
#[derive(Clone, Default)]
pub struct Scrollbar {
    track: Handle,
    thumb: Handle,
    metrics: Rc<Cell<ScrollbarMetrics>>,
    rendered: Rc<Cell<Option<(ScrollbarMetrics, f64)>>>,
}

impl Scrollbar {
    /// Returns the retained track and capture target.
    pub fn node(&self) -> Option<NodeId> {
        self.track.node()
    }

    /// Returns the retained thumb.
    pub fn thumb_node(&self) -> Option<NodeId> {
        self.thumb.node()
    }

    pub(super) fn same_handle(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.metrics, &other.metrics)
    }

    /// Builds a scrollbar with thumb capture, track paging and keyboard Actions.
    pub fn view(
        &self,
        axis: ScrollbarAxis,
        name: &str,
        callback: impl Fn(f64) + 'static,
    ) -> Result<View, UiError> {
        let callback = Rc::new(callback);
        let pointer = callback.clone();
        let metrics = self.metrics.clone();
        let mut drag = None;
        let (width, height) = match axis {
            ScrollbarAxis::Horizontal => (Length::Auto, px(TRACK_THICKNESS)),
            ScrollbarAxis::Vertical => (px(TRACK_THICKNESS), Length::Auto),
        };
        let track = node()
            .theme_type("scrollbar")
            .focusable(FocusPolicy::Tab)
            .semantics(
                NodeSemantics::new(SemanticRole::Scrollbar, name)
                    .with_value("0%")
                    .with_numeric(NumericSemantics::new(0.0).range(0.0, 0.0)),
            )
            .style_patch(StylePatch {
                layout: LayoutPatch {
                    width: Some(width),
                    height: Some(height),
                    position: Some(Position::Relative),
                    flex_shrink: Some(0.),
                    ..Default::default()
                },
                ..Default::default()
            })
            .child(
                self.thumb.mount(
                    node().style(thumb_geometry(axis, 0., 0.)).child(
                        node()
                            .theme_type("scrollbar-thumb")
                            .style_patch(StylePatch {
                                hit_test: Some(false),
                                layout: LayoutPatch {
                                    width: Some(Length::Percent(1.)),
                                    height: Some(Length::Percent(1.)),
                                    ..Default::default()
                                },
                                ..Default::default()
                            }),
                    ),
                ),
            )
            .on_pointer(move |event, tree, commands| {
                let metrics = metrics.get();
                let max = nonnegative(metrics.maximum);
                if max <= 0. {
                    drag = None;
                    return;
                }
                let Ok(bounds) = tree.bounds(event.current_target) else {
                    return;
                };
                let length = axis.length(bounds.size());
                let (start, thumb) = metrics.thumb(length);
                let coordinate = axis.coordinate(event.local_position);
                let travel = length - thumb;
                match event.kind {
                    PointerEventKind::Down if event.button == Some(PointerButton::Primary) => {
                        if coordinate >= start && coordinate <= start + thumb {
                            drag = Some(coordinate - start);
                            commands.capture(event.current_target);
                        } else {
                            let direction = if coordinate < start { -1. } else { 1. };
                            let raw = nonnegative(metrics.offset)
                                + direction * nonnegative(metrics.viewport);
                            let hi = max.max(0.);
                            if raw.is_finite() {
                                pointer(raw.clamp(0., hi));
                            }
                        }
                    }
                    PointerEventKind::Move if travel > 0. => {
                        if let Some(grab) = drag {
                            let ratio = (coordinate - grab) / travel;
                            let hi = 1.0_f64.max(0.);
                            if ratio.is_finite() {
                                pointer(ratio.clamp(0., hi) * max);
                            }
                        }
                    }
                    PointerEventKind::Up if event.button == Some(PointerButton::Primary) => {
                        if drag.take().is_some() {
                            commands.release_capture(event.current_target);
                        }
                    }
                    PointerEventKind::Cancel => drag = None,
                    _ => {}
                }
            });
        let track = self.with_keyboard_actions(track, axis, callback)?;
        let rendered = self.rendered.clone();
        Ok(ensure_theme(self.track.mount(
            track.disabled(true).on_setup(move |_, _| {
                rendered.set(None);
                Ok(())
            }),
        )))
    }

    fn with_keyboard_actions(
        &self,
        mut track: View,
        axis: ScrollbarAxis,
        callback: Rc<impl Fn(f64) + 'static>,
    ) -> Result<View, UiError> {
        let (back_arrow, forward_arrow) = match axis {
            ScrollbarAxis::Horizontal => (KeyCode::ArrowLeft, KeyCode::ArrowRight),
            ScrollbarAxis::Vertical => (KeyCode::ArrowUp, KeyCode::ArrowDown),
        };
        let keys = [
            (back_arrow, "oxiview.scrollbar.back", "Scroll back"),
            (forward_arrow, "oxiview.scrollbar.forward", "Scroll forward"),
            (
                KeyCode::PageUp,
                "oxiview.scrollbar.page-back",
                "Scroll back one page",
            ),
            (
                KeyCode::PageDown,
                "oxiview.scrollbar.page-forward",
                "Scroll forward one page",
            ),
            (
                KeyCode::Home,
                "oxiview.scrollbar.start",
                "Scroll to the start",
            ),
            (KeyCode::End, "oxiview.scrollbar.end", "Scroll to the end"),
        ];
        let bindings = keys.map(|(key, id, _)| {
            KeyBinding::new(
                id,
                [KeyChord::logical(
                    LogicalKey::Named(key),
                    KeyModifiers::default(),
                )],
            )
            .repeatable()
        });
        for (index, (_, id, description)) in keys.into_iter().enumerate() {
            let metrics = self.metrics.clone();
            let callback = callback.clone();
            track = track.on_action(Action::new(id, description), move |_, _, _| {
                let metrics = metrics.get();
                let offset = nonnegative(metrics.offset);
                let viewport = nonnegative(metrics.viewport);
                let max = nonnegative(metrics.maximum);
                let requested = match index {
                    0 => offset - 32.,
                    1 => offset + 32.,
                    2 => offset - viewport,
                    3 => offset + viewport,
                    4 => 0.,
                    _ => max,
                };
                let hi = max.max(0.);
                if requested.is_finite() {
                    callback(requested.clamp(0., hi));
                }
            });
        }
        let keys = Keymap::new(bindings).map_err(|error| UiError::View(error.to_string()))?;
        Ok(track.keymap(keys))
    }

    /// Builds a scrollbar paired with `viewport`, synchronizing thumb geometry and scroll input automatically.
    pub fn bound_view(
        &self,
        axis: ScrollbarAxis,
        name: &str,
        viewport: &ScrollViewport,
    ) -> Result<View, UiError> {
        let sender_slot: Rc<RefCell<Option<UiCommandSender>>> = Rc::new(RefCell::new(None));
        let callback_sender = Rc::clone(&sender_slot);
        let callback_viewport = viewport.clone();
        let view = self.view(axis, name, move |requested| {
            let Some(vp_id) = callback_viewport.node() else {
                return;
            };
            let Ok(borrowed) = callback_sender.try_borrow() else {
                return;
            };
            let Some(sender) = borrowed.clone() else {
                return;
            };
            drop(borrowed);
            let _ = sender.update(vp_id, move |tree| {
                let current = tree.scroll_offset(vp_id)?;
                let next = match axis {
                    ScrollbarAxis::Horizontal => Point::new(requested, current.y()),
                    ScrollbarAxis::Vertical => Point::new(current.x(), requested),
                };
                tree.set_scroll_offset(vp_id, next).map(|_| ())
            });
        })?;
        let scrollbar = self.clone();
        let setup_viewport = viewport.clone();
        Ok(view.on_setup(move |tree, track_id| {
            let sender = tree.scoped_command_sender(track_id)?;
            *sender_slot
                .try_borrow_mut()
                .map_err(|_| UiError::HandlerBusy)? = Some(sender);
            if let Some(vp_id) = setup_viewport.register_scrollbar(tree, axis, &scrollbar)? {
                scrollbar.bind_viewport(tree, axis, vp_id)?;
            }
            Ok(())
        }))
    }

    /// Synchronizes this scrollbar's thumb and semantics whenever `viewport_id` lays out or scrolls.
    pub fn bind_viewport(
        &self,
        tree: &mut UiTree,
        axis: ScrollbarAxis,
        viewport_id: NodeId,
    ) -> Result<(), UiError> {
        let scrollbar = self.clone();
        tree.add_scroll_listener(viewport_id, move |state, tree| {
            if scrollbar.node().is_none_or(|track| !tree.contains(track)) {
                return Ok(());
            }
            let metrics = axis.metrics_from(state);
            scrollbar.update(tree, axis, metrics).map(|_| ())
        })
    }

    /// Synchronizes the thumb and semantic value with a laid-out viewport.
    pub fn update(
        &self,
        tree: &mut UiTree,
        axis: ScrollbarAxis,
        metrics: ScrollbarMetrics,
    ) -> Result<bool, UiError> {
        let (Some(track), Some(thumb)) = (self.node(), self.thumb_node()) else {
            return Ok(false);
        };
        let maximum = nonnegative(metrics.maximum);
        let metrics = ScrollbarMetrics {
            viewport: nonnegative(metrics.viewport),
            maximum,
            offset: nonnegative(metrics.offset).min(maximum),
        };
        let length = axis.length(tree.bounds(track)?.size());
        if self.rendered.get() == Some((metrics, length)) {
            return Ok(false);
        }
        let (start, extent) = metrics.thumb(length);
        let changed = tree.set_style(thumb, thumb_geometry(axis, start, extent))?;
        tree.set_disabled(track, metrics.maximum == 0. || length == 0.)?;
        let percent = if metrics.maximum > 0. {
            (metrics.offset / metrics.maximum) * 100.
        } else {
            0.
        };
        let formatted = format!("{percent:.0}%");
        let numeric = NumericSemantics::new(metrics.offset).range(0., metrics.maximum);
        update_semantics(tree, track, |sem| {
            sem.value = formatted;
            sem.numeric = Some(numeric);
        })?;
        self.metrics.set(metrics);
        self.rendered.set(Some((metrics, length)));
        Ok(changed)
    }
}

fn nonnegative(value: f64) -> f64 {
    if value.is_finite() { value.max(0.) } else { 0. }
}

fn thumb_geometry(axis: ScrollbarAxis, start: f64, length: f64) -> Style {
    let mut inset = Edges::all(Length::Auto);
    let (width, height) = match axis {
        ScrollbarAxis::Horizontal => {
            inset.left = px(start);
            inset.top = px(THUMB_INSET);
            (length, THUMB_THICKNESS)
        }
        ScrollbarAxis::Vertical => {
            inset.left = px(THUMB_INSET);
            inset.top = px(start);
            (THUMB_THICKNESS, length)
        }
    };
    Style {
        hit_test: false,
        layout: LayoutStyle {
            position: Position::Absolute,
            width: px(width),
            height: px(height),
            inset,
            ..Default::default()
        },
        ..Default::default()
    }
}
