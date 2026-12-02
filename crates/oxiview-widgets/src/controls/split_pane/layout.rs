//! Projects the window-thread split ratio onto two retained panes sharing one edge.

use super::{SplitAxis, input, unit_ratio};
use crate::controls::{px, reactive_ui_error, ui_reactive_error};
use oxiview_base::{Point, Size};
use oxiview_core::{NodeId, UiError, UiTree, View, node};
use oxiview_reactive::{Signal, effect, untrack};
use oxiview_style::{
    Display, Edges, FlexDirection, LayoutPatch, LayoutStyle, Length, Overflow, Position, Style,
    StylePatch, TrackBreadth, TrackSize,
};
use std::{cell::Cell, rc::Rc};

const LINE: f64 = 1.0;
const HIT_WIDTH: f64 = 9.0;

#[derive(Clone)]
pub(super) struct Layout {
    axis: SplitAxis,
    min_first: f64,
    min_second: f64,
    extent: Rc<Cell<f64>>,
}

impl Layout {
    pub(super) fn new(axis: SplitAxis, min_first: f64, min_second: f64) -> Self {
        Self {
            axis,
            min_first,
            min_second,
            extent: Rc::default(),
        }
    }

    pub(super) fn extent(&self) -> f64 {
        self.extent.get()
    }

    pub(super) fn limits(&self) -> (f64, f64) {
        let extent = self.extent();
        if self.min_first == 0.0 && self.min_second == 0.0 {
            return (0.0, 1.0);
        }
        if extent > self.min_first + self.min_second {
            let lo = self.min_first / extent;
            return (lo, (1.0 - self.min_second / extent).max(lo));
        }
        let share = self.minimum_share();
        (share, share)
    }

    fn minimum_share(&self) -> f64 {
        let largest = self.min_first.max(self.min_second);
        if largest == 0.0 {
            return 0.5;
        }
        // Normalizing before addition preserves the relative minima even if their sum overflows.
        let first = self.min_first / largest;
        first / (first + self.min_second / largest)
    }

    pub(super) fn clamp_ratio(&self, ratio: f64) -> f64 {
        let (lo, hi) = self.limits();
        unit_ratio(ratio).clamp(lo, hi)
    }

    pub(super) fn view(
        &self,
        ratio: Signal<f64>,
        first: View,
        second: View,
        handle: View,
        disabled: bool,
    ) -> View {
        let layout = self.clone();
        let direction = match self.axis {
            SplitAxis::Horizontal => FlexDirection::Row,
            SplitAxis::Vertical => FlexDirection::Column,
        };
        let container = node()
            .style(fill_style(direction))
            .child(pane(first, 0.0))
            .child(divider(self.axis, handle, disabled))
            .child(pane(second, 1.0))
            .on_setup(move |tree, root| layout.install(tree, root, ratio));
        // The public host can carry application padding, borders or positioning. Only its
        // content box is offered to the internal split and used to calculate the pane bounds.
        node().style(fill_style(direction)).child(container)
    }

    fn install(self, tree: &mut UiTree, root: NodeId, ratio: Signal<f64>) -> Result<(), UiError> {
        let &[first, line, second] = tree.children(root)? else {
            return Err(UiError::StaleNode);
        };
        let &[handle] = tree.children(line)? else {
            return Err(UiError::StaleNode);
        };
        let resize = self.clone();
        // A viewport with zero content extent reports committed size changes while keeping
        // wheel input available to the panes and any scrolling ancestor.
        tree.set_scroll_content_extent(root, Size::default())?;
        tree.add_scroll_listener(root, move |state, tree| {
            resize.extent.set(resize.axis.length(state.viewport));
            let requested = untrack(|| ratio.get()).map_err(ui_reactive_error)?;
            input::refresh_semantics(tree, handle, resize.clamp_ratio(requested), resize.limits())
        })?;

        let sender = tree.scoped_command_sender(root)?;
        effect(move || {
            let requested = ratio.get()?;
            let model = self.clone();
            sender
                .update(root, move |tree| {
                    model.size_panes(tree, first, second, requested)?;
                    input::refresh_semantics(
                        tree,
                        handle,
                        model.clamp_ratio(requested),
                        model.limits(),
                    )
                })
                .map_err(reactive_ui_error)
        })
        .map(|_| ())
        .map_err(ui_reactive_error)
    }

    fn size_panes(
        &self,
        tree: &mut UiTree,
        first: NodeId,
        second: NodeId,
        requested: f64,
    ) -> Result<(), UiError> {
        let ratio = unit_ratio(requested);
        let share = self.minimum_share();
        // A minimum in logical points can only move the split toward the minima's shared
        // ratio. Bound that side's preferred point size between the two percentages;
        // flex gives its sibling the remainder in the same pass, even for nested splits.
        let (bounded, remainder, points, low, high) = if ratio <= share {
            (first, second, self.min_first, ratio, share)
        } else {
            (second, first, self.min_second, 1.0 - ratio, 1.0 - share)
        };
        // The style port accepts point lengths representable by the layout engine.
        let points = px(points.min(f64::from(f32::MAX)));
        self.axis
            .size_pane(tree, bounded, points, Some((low, high)))?;
        self.axis.size_pane(tree, remainder, px(0.0), None)
    }
}

impl SplitAxis {
    pub(super) fn coordinate(self, point: Point) -> f64 {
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

    fn size_pane(
        self,
        tree: &mut UiTree,
        id: NodeId,
        basis: Length,
        bounds: Option<(f64, f64)>,
    ) -> Result<(), UiError> {
        let style = tree.style(id)?;
        if bounds.is_none() && style.layout.flex_grow == 1.0 {
            return Ok(());
        }
        let mut style = style.clone();
        let layout = &mut style.layout;
        let (min, max) = bounds.map_or((px(0.0), Length::Auto), |(low, high)| {
            (Length::Percent(low), Length::Percent(high))
        });
        layout.flex_grow = if bounds.is_none() { 1.0 } else { 0.0 };
        layout.flex_basis = basis;
        match self {
            Self::Horizontal => (layout.min_width, layout.max_width) = (min, max),
            Self::Vertical => (layout.min_height, layout.max_height) = (min, max),
        }
        tree.set_style(id, style)?;
        Ok(())
    }
}

fn fill_style(direction: FlexDirection) -> Style {
    Style {
        layout: LayoutStyle {
            width: Length::Percent(1.0),
            height: Length::Percent(1.0),
            min_width: px(0.0),
            min_height: px(0.0),
            flex_direction: direction,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn pane(content: View, grow: f64) -> View {
    let track = TrackSize::MinMax(TrackBreadth::Points(0.0), TrackBreadth::Fr(1.0));
    node()
        .style(Style {
            layout: LayoutStyle {
                display: Display::Grid,
                grid_template_columns: vec![track],
                grid_template_rows: vec![track],
                min_width: px(0.0),
                min_height: px(0.0),
                flex_basis: px(0.0),
                flex_grow: grow,
                flex_shrink: 0.0,
                ..Default::default()
            },
            overflow: Overflow::Clip,
            z_index: Some(0),
            ..Default::default()
        })
        .child(content)
}

fn divider(axis: SplitAxis, handle: View, disabled: bool) -> View {
    let mut margin = Edges::all(px(0.0));
    let mut inset = Edges::all(px(0.0));
    let offset = px((LINE - HIT_WIDTH) / 2.0);
    let overlap = px(-LINE / 2.0);
    let (width, height) = match axis {
        SplitAxis::Horizontal => {
            margin.left = overlap;
            margin.right = overlap;
            inset.left = offset;
            inset.right = Length::Auto;
            (Some(px(HIT_WIDTH)), None)
        }
        SplitAxis::Vertical => {
            margin.top = overlap;
            margin.bottom = overlap;
            inset.top = offset;
            inset.bottom = Length::Auto;
            (None, Some(px(HIT_WIDTH)))
        }
    };
    let handle = handle.style_patch(StylePatch {
        layout: LayoutPatch {
            position: Some(Position::Absolute),
            inset: Some(inset),
            width,
            height,
            ..Default::default()
        },
        ..Default::default()
    });
    node()
        .theme_type("split-pane-line")
        .style_patch(StylePatch {
            layout: LayoutPatch {
                position: Some(Position::Relative),
                flex_basis: Some(px(LINE)),
                flex_shrink: Some(0.0),
                margin: Some(margin),
                ..Default::default()
            },
            hit_test: Some(false),
            z_index: Some(Some(1)),
            ..Default::default()
        })
        .disabled(disabled)
        .child(handle)
}
