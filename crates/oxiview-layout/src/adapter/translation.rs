//! Converts owned layout styles and measurement constraints at the Taffy boundary.

use crate::*;

pub(super) fn available_space(v: taffy::AvailableSpace) -> AvailableSpace {
    match v {
        // Taffy subtracts the content box insets before measurement. If the
        // insets exceed the available size, the content has no room on that axis.
        taffy::AvailableSpace::Definite(v) => AvailableSpace::Definite(f64::from(v.max(0.0))),
        taffy::AvailableSpace::MinContent => AvailableSpace::MinContent,
        taffy::AvailableSpace::MaxContent => AvailableSpace::MaxContent,
    }
}
fn dimension(v: Length) -> taffy::Dimension {
    match v {
        Length::Auto => taffy::Dimension::auto(),
        Length::Points(v) => taffy::Dimension::length(v as f32),
        Length::Percent(v) => taffy::Dimension::percent(v as f32),
    }
}
fn length_auto(v: Length) -> taffy::LengthPercentageAuto {
    match v {
        Length::Auto => taffy::LengthPercentageAuto::auto(),
        Length::Points(v) => taffy::LengthPercentageAuto::length(v as f32),
        Length::Percent(v) => taffy::LengthPercentageAuto::percent(v as f32),
    }
}
fn length(v: Length) -> taffy::LengthPercentage {
    match v {
        Length::Auto => taffy::LengthPercentage::length(0.0),
        Length::Points(v) => taffy::LengthPercentage::length(v as f32),
        Length::Percent(v) => taffy::LengthPercentage::percent(v as f32),
    }
}
fn edges<A: Copy, B>(v: Edges<A>, convert: impl Fn(A) -> B) -> taffy::Rect<B> {
    taffy::Rect {
        left: convert(v.left),
        right: convert(v.right),
        top: convert(v.top),
        bottom: convert(v.bottom),
    }
}
fn align(v: Alignment) -> taffy::AlignItems {
    match v {
        Alignment::Start => taffy::AlignItems::START,
        Alignment::End => taffy::AlignItems::END,
        Alignment::Center => taffy::AlignItems::CENTER,
        Alignment::Stretch => taffy::AlignItems::STRETCH,
        Alignment::Baseline => taffy::AlignItems::BASELINE,
    }
}
fn justify(v: Alignment) -> taffy::AlignItems {
    match v {
        Alignment::Baseline => taffy::AlignItems::START,
        other => align(other),
    }
}
fn content(v: ContentAlignment) -> taffy::AlignContent {
    match v {
        ContentAlignment::Normal => taffy::AlignContent::NORMAL,
        ContentAlignment::Start => taffy::AlignContent::START,
        ContentAlignment::End => taffy::AlignContent::END,
        ContentAlignment::Center => taffy::AlignContent::CENTER,
        ContentAlignment::Stretch => taffy::AlignContent::STRETCH,
        ContentAlignment::SpaceBetween => taffy::AlignContent::SPACE_BETWEEN,
        ContentAlignment::SpaceAround => taffy::AlignContent::SPACE_AROUND,
        ContentAlignment::SpaceEvenly => taffy::AlignContent::SPACE_EVENLY,
    }
}
fn track(v: TrackSize) -> taffy::TrackSizingFunction {
    use taffy::style_helpers::{auto, fr, length, minmax, percent};
    match v {
        TrackSize::Auto => auto(),
        TrackSize::Points(v) => length(v),
        TrackSize::Percent(v) => percent(v),
        TrackSize::Fr(v) => fr(v),
        TrackSize::MinMax(min, max) => {
            let min = match min {
                TrackBreadth::Auto => auto(),
                TrackBreadth::Points(v) => length(v),
                TrackBreadth::Percent(v) => percent(v),
                TrackBreadth::Fr(_) => auto(),
            };
            let max = match max {
                TrackBreadth::Auto => auto(),
                TrackBreadth::Points(v) => length(v),
                TrackBreadth::Percent(v) => percent(v),
                TrackBreadth::Fr(v) => fr(v),
            };
            minmax(min, max)
        }
    }
}
fn placement(v: GridPlacement) -> taffy::GridPlacement {
    match v {
        GridPlacement::Auto => taffy::GridPlacement::Auto,
        GridPlacement::Line(v) => taffy::style_helpers::line(v),
        GridPlacement::Span(v) => taffy::style_helpers::span(v),
    }
}
pub(super) fn convert_style(v: &LayoutInput) -> taffy::Style {
    taffy::Style {
        display: match v.display {
            Display::Flex => taffy::Display::Flex,
            Display::Grid => taffy::Display::Grid,
            Display::Block => taffy::Display::Block,
            Display::None => taffy::Display::None,
        },
        position: match v.position {
            Position::Static => taffy::Position::Static,
            Position::Relative => taffy::Position::Relative,
            Position::Absolute => taffy::Position::Absolute,
        },
        size: taffy::Size {
            width: dimension(v.width),
            height: dimension(v.height),
        },
        min_size: taffy::Size {
            width: length_auto(v.min_width),
            height: length_auto(v.min_height),
        },
        max_size: taffy::Size {
            width: length_auto(v.max_width),
            height: length_auto(v.max_height),
        },
        aspect_ratio: v.aspect_ratio.map(|v| v as f32),
        inset: edges(v.inset, length_auto),
        margin: edges(v.margin, length_auto),
        padding: edges(v.padding, length),
        border: taffy::Rect {
            left: taffy::LengthPercentage::length(v.border_width as f32),
            right: taffy::LengthPercentage::length(v.border_width as f32),
            top: taffy::LengthPercentage::length(v.border_width as f32),
            bottom: taffy::LengthPercentage::length(v.border_width as f32),
        },
        flex_direction: match v.flex_direction {
            FlexDirection::Row => taffy::FlexDirection::Row,
            FlexDirection::Column => taffy::FlexDirection::Column,
            FlexDirection::RowReverse => taffy::FlexDirection::RowReverse,
            FlexDirection::ColumnReverse => taffy::FlexDirection::ColumnReverse,
        },
        flex_wrap: match v.flex_wrap {
            FlexWrap::NoWrap => taffy::FlexWrap::NoWrap,
            FlexWrap::Wrap => taffy::FlexWrap::Wrap,
            FlexWrap::WrapReverse => taffy::FlexWrap::WrapReverse,
        },
        flex_grow: v.flex_grow as f32,
        flex_shrink: v.flex_shrink as f32,
        flex_basis: dimension(v.flex_basis),
        gap: taffy::Size {
            width: length(v.column_gap),
            height: length(v.row_gap),
        },
        align_items: align(v.align_items),
        align_self: v.align_self.map(align),
        justify_items: justify(v.justify_items),
        justify_self: v.justify_self.map(justify),
        justify_content: content(v.justify_content),
        align_content: content(v.align_content),
        grid_template_columns: v
            .grid_template_columns
            .iter()
            .copied()
            .map(|v| taffy::GridTemplateComponent::Single(track(v)))
            .collect(),
        grid_template_rows: v
            .grid_template_rows
            .iter()
            .copied()
            .map(|v| taffy::GridTemplateComponent::Single(track(v)))
            .collect(),
        grid_auto_columns: v.grid_auto_columns.iter().copied().map(track).collect(),
        grid_auto_rows: v.grid_auto_rows.iter().copied().map(track).collect(),
        grid_auto_flow: match v.grid_auto_flow {
            GridAutoFlow::Row => taffy::GridAutoFlow::Row,
            GridAutoFlow::Column => taffy::GridAutoFlow::Column,
        },
        grid_column: taffy::Line {
            start: placement(v.grid_column_start),
            end: placement(v.grid_column_end),
        },
        grid_row: taffy::Line {
            start: placement(v.grid_row_start),
            end: placement(v.grid_row_end),
        },
        ..taffy::Style::default()
    }
}
