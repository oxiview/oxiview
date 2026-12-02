//! Pairs keep their original intrinsic grid measurements; value-backed tracks divide a flex row evenly.

use crate::controls::{
    face,
    indicator::{SlotAxis, slot_line},
    px,
};
use crate::{Icon, IconName};
use oxiview_core::{FocusPolicy, NodeSemantics, SemanticRole, UiError, View, node};
use oxiview_style::{
    Alignment, ContentAlignment, Display, Edges, FlexDirection, GridPlacement, LayoutPatch, Length,
    Overflow, Position, StylePatch, TrackSize, linear::LinearMetrics,
};

#[derive(Clone, Copy)]
pub(super) enum TrackLayout {
    IndexPair,
    Options(usize),
}

impl TrackLayout {
    pub(super) fn axis(self) -> SlotAxis {
        match self {
            Self::IndexPair => SlotAxis::Horizontal,
            Self::Options(count) => SlotAxis::EqualSegments(count),
        }
    }

    pub(super) fn face(self, index: usize, focus: FocusPolicy) -> Result<View, UiError> {
        let mut layout = LayoutPatch::default();
        let (padding, clip) = match self {
            Self::IndexPair => {
                layout.grid_column_start = Some(slot_line(index)?);
                layout.grid_row_start = Some(GridPlacement::Line(1));
                (LinearMetrics::SPACE_3, None)
            }
            Self::Options(_) => {
                layout.flex_grow = Some(1.);
                layout.flex_shrink = Some(1.);
                layout.flex_basis = Some(px(0.));
                layout.min_width = Some(px(0.));
                (0., Some(Overflow::Clip))
            }
        };
        Ok(face(
            "segment",
            focus,
            LinearMetrics::COMPACT_ROW_MIN,
            padding,
            0.,
        )
        .style_patch(StylePatch {
            layout,
            z_index: Some(Some(1)),
            overflow: clip,
            ..Default::default()
        }))
    }

    pub(super) fn contents(self, face: View, label: View, icon: Option<IconName>) -> View {
        if let Self::IndexPair = self {
            return face.child(label);
        }
        // Put the gutters on content rather than on the flex slot. Even when a
        // slot is narrower than its gutters, the input and thumb bounds agree.
        let gutter = LinearMetrics::SPACE_3;
        let mut face = face;
        if let Some(name) = icon {
            let icon = Icon::new(name).size(LinearMetrics::ICON_SM).view();
            face = face.child(with_gutters(icon, gutter, 0.));
        }
        let leading = if icon.is_some() { 0. } else { gutter };
        face.child(with_gutters(label, leading, gutter))
    }

    pub(super) fn track(self, name: &str, thumb: View) -> View {
        let (layout, thumb) = match self {
            Self::IndexPair => (
                LayoutPatch {
                    display: Some(Display::Grid),
                    grid_template_rows: Some(vec![TrackSize::Points(28.)]),
                    align_content: Some(ContentAlignment::Center),
                    grid_template_columns: Some(vec![TrackSize::Fr(1.); 2]),
                    ..Default::default()
                },
                thumb,
            ),
            Self::Options(_) => (
                LayoutPatch {
                    flex_direction: Some(FlexDirection::Row),
                    align_items: Some(Alignment::Center),
                    ..Default::default()
                },
                thumb_viewport(thumb),
            ),
        };
        node()
            .theme_type("segments")
            .style_patch(StylePatch {
                layout: LayoutPatch {
                    position: Some(Position::Relative),
                    height: Some(px(32.)),
                    border_width: Some(Edges::all(LinearMetrics::BORDER_WIDTH)),
                    padding: Some(Edges::all(px(2.))),
                    flex_shrink: Some(0.),
                    ..layout
                },
                ..Default::default()
            })
            .semantics(NodeSemantics::new(SemanticRole::RadioGroup, name))
            .child(thumb)
    }

    pub(super) fn surface(self) -> View {
        let surface = node().theme_type("seg-thumb").style_patch(StylePatch {
            hit_test: Some(false),
            z_index: Some(Some(0)),
            layout: LayoutPatch {
                position: Some(Position::Absolute),
                inset: Some(Edges::all(px(0.))),
                ..Default::default()
            },
            ..Default::default()
        });
        match self {
            Self::Options(_) => surface.theme_variant("seg-thumb", "seg-thumb-floating"),
            Self::IndexPair => surface,
        }
    }
}

fn thumb_viewport(thumb: View) -> View {
    // The absolute containing box excludes the track border. Match its horizontal
    // padding and the vertically centered 28-point faces.
    node()
        .style_patch(StylePatch {
            hit_test: Some(false),
            layout: LayoutPatch {
                position: Some(Position::Absolute),
                height: Some(px(LinearMetrics::COMPACT_ROW_MIN)),
                inset: Some(Edges {
                    left: px(2.),
                    right: px(2.),
                    top: px(1.),
                    bottom: Length::Auto,
                }),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(thumb)
}

fn with_gutters(view: View, left: f64, right: f64) -> View {
    view.style_patch(StylePatch {
        layout: LayoutPatch {
            margin: Some(Edges {
                left: px(left),
                right: px(right),
                ..Edges::all(px(0.))
            }),
            ..Default::default()
        },
        ..Default::default()
    })
}
