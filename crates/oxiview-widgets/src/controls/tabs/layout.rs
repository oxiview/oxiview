//! Grid geometry for the tab strip and its passive selection and divider surfaces.

use super::{TabOrientation, TabStyleVariant};
use crate::controls::{face, indicator::slot_line, px};
use oxiview_core::{FocusPolicy, UiError, View, node};
use oxiview_style::{
    ContentAlignment, Display, Edges, GridPlacement, LayoutPatch, Length, Position, StylePatch,
    TrackSize, linear::LinearMetrics,
};

const HEIGHT: f64 = 36.;

pub(super) fn bar(axis: TabOrientation, variant: TabStyleVariant, count: usize) -> View {
    let (rows, columns) = match axis {
        TabOrientation::Horizontal => (
            vec![TrackSize::Points(HEIGHT)],
            vec![TrackSize::Auto; count],
        ),
        TabOrientation::Vertical => (
            vec![TrackSize::Points(HEIGHT); count],
            vec![TrackSize::Fr(1.)],
        ),
    };
    let bar = node().theme_type("tabs").style_patch(StylePatch {
        layout: LayoutPatch {
            display: Some(Display::Grid),
            position: Some(Position::Relative),
            height: Some(px(HEIGHT * rows.len() as f64)),
            flex_shrink: Some(0.),
            grid_template_rows: Some(rows),
            grid_template_columns: Some(columns),
            justify_content: Some(ContentAlignment::Start),
            align_content: Some(ContentAlignment::Start),
            ..Default::default()
        },
        ..Default::default()
    });
    match variant {
        TabStyleVariant::Underline => bar.child(edge(axis, "tab-divider", 1.)),
        TabStyleVariant::Pill => bar,
    }
}

pub(super) fn tab(
    axis: TabOrientation,
    variant: TabStyleVariant,
    index: usize,
    policy: FocusPolicy,
) -> Result<View, UiError> {
    let slot = slot_line(index)?;
    let first = GridPlacement::Line(1);
    let (column, row, align) = match axis {
        TabOrientation::Horizontal => (slot, first, ContentAlignment::Center),
        TabOrientation::Vertical => (first, slot, ContentAlignment::Start),
    };
    let body = face("tab", policy, HEIGHT, LinearMetrics::SPACE_3, 0.);
    let body = match variant {
        TabStyleVariant::Underline => body,
        TabStyleVariant::Pill => body.theme_variant("tab", "tab-pill-face"),
    };
    Ok(body.style_patch(StylePatch {
        z_index: Some(Some(1)),
        layout: LayoutPatch {
            grid_column_start: Some(column),
            grid_row_start: Some(row),
            justify_content: Some(align),
            ..Default::default()
        },
        ..Default::default()
    }))
}

pub(super) fn indicator(axis: TabOrientation, variant: TabStyleVariant) -> View {
    match variant {
        TabStyleVariant::Underline => edge(axis, "tab-indicator", 2.),
        TabStyleVariant::Pill => surface("tab-pill", LayoutPatch::default()),
    }
}

fn edge(axis: TabOrientation, role: &str, thickness: f64) -> View {
    let mut inset = Edges::all(px(0.));
    let layout = match axis {
        TabOrientation::Horizontal => {
            inset.top = Length::Auto;
            LayoutPatch {
                height: Some(px(thickness)),
                ..Default::default()
            }
        }
        TabOrientation::Vertical => {
            inset.right = Length::Auto;
            LayoutPatch {
                width: Some(px(thickness)),
                ..Default::default()
            }
        }
    };
    surface(
        role,
        LayoutPatch {
            inset: Some(inset),
            ..layout
        },
    )
}

fn surface(role: &str, layout: LayoutPatch) -> View {
    node().theme_type(role).style_patch(StylePatch {
        hit_test: Some(false),
        layout: LayoutPatch {
            position: Some(Position::Absolute),
            inset: Some(layout.inset.unwrap_or(Edges::all(px(0.)))),
            ..layout
        },
        ..Default::default()
    })
}
