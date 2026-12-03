//! Shared mounted-tree fixtures for the feature-gated control tests.

#[cfg(feature = "button")]
mod button_ink;
#[cfg(feature = "button")]
mod buttons;
#[cfg(feature = "text-field")]
mod fields;
#[cfg(feature = "scrollbar")]
mod scroll;
#[cfg(feature = "segmented")]
mod segment_options;
#[cfg(feature = "segmented")]
mod segmented_motion;
#[cfg(feature = "segmented")]
mod segments;
#[cfg(feature = "tabs")]
mod tabs;
#[cfg(feature = "text-field")]
mod text_field_tests;
#[cfg(feature = "toggle")]
mod toggle_precision;
#[cfg(feature = "toggle")]
mod toggles;

use super::*;
use oxiview_base::Size;
#[cfg(any(
    feature = "button",
    feature = "scrollbar",
    feature = "segmented",
    feature = "tabs",
    feature = "toggle"
))]
use oxiview_base::{Point, Rect};
#[cfg(any(
    feature = "button",
    feature = "scrollbar",
    feature = "segmented",
    feature = "tabs"
))]
use oxiview_platform::{KeyCode, KeyModifiers, LogicalKey, PointerButton, WindowEvent};
#[cfg(feature = "text-field")]
use oxiview_platform::{TextCommitKind, TextInputEdit, TextInputEvent, TextInputSession};
#[cfg(any(
    feature = "button",
    feature = "segmented",
    feature = "tabs",
    feature = "text-field",
    feature = "toggle"
))]
use oxiview_scene::{Brush, EncodedNode, Primitive};
use oxiview_style::AppearanceMode;
use oxiview_style::{
    Theme,
    linear::{LinearMetrics, LinearPalette},
};
#[cfg(any(
    feature = "button",
    feature = "scrollbar",
    feature = "segmented",
    feature = "tabs",
    feature = "text-field"
))]
use std::time::Duration;

const VIEWPORT: Size = Size::new(320., 160.);

fn system()
-> Result<std::rc::Rc<std::cell::RefCell<oxiview_core::TextSystem>>, Box<dyn std::error::Error>> {
    let mut text = oxiview_core::TextSystem::without_system_fonts();
    text.register_font(include_bytes!("../../../oxiview-text/tests/fonts/NotoSans.ttf").to_vec())?;
    Ok(std::rc::Rc::new(std::cell::RefCell::new(text)))
}

#[cfg(any(
    feature = "button",
    feature = "segmented",
    feature = "tabs",
    feature = "text-field",
    feature = "toggle"
))]
fn typography() -> TextStyle {
    TextStyle {
        family: Some("Noto Sans".into()),
        font_size: 12.,
        ..Default::default()
    }
}

#[cfg(any(feature = "button", feature = "scrollbar"))]
fn point(bounds: Rect, offset: Point) -> Point {
    let origin = bounds.origin();
    Point::new(origin.x() + offset.x(), origin.y() + offset.y())
}

#[cfg(any(
    feature = "button",
    feature = "scrollbar",
    feature = "segmented",
    feature = "tabs"
))]
fn pointer(position: Point, pressed: bool) -> WindowEvent {
    WindowEvent::PointerButton {
        button: PointerButton::Primary,
        position,
        pressed,
        timestamp: Duration::ZERO,
    }
}

#[cfg(any(
    feature = "button",
    feature = "scrollbar",
    feature = "segmented",
    feature = "tabs"
))]
fn key(code: KeyCode, pressed: bool) -> WindowEvent {
    WindowEvent::Key {
        code,
        logical: LogicalKey::Named(code),
        modifiers: KeyModifiers::default(),
        pressed,
        repeat: false,
        timestamp: Duration::ZERO,
    }
}

#[cfg(any(
    feature = "button",
    feature = "scrollbar",
    feature = "segmented",
    feature = "tabs"
))]
fn send(tree: &mut UiTree, event: WindowEvent) -> Result<(), UiError> {
    tree.dispatch(&event, VIEWPORT, |_, _, _| {})?;
    Ok(())
}

#[cfg(any(feature = "segmented", feature = "tabs"))]
fn click_center(tree: &mut UiTree, id: NodeId) -> Result<(), UiError> {
    tree.layout(VIEWPORT)?;
    let [x0, y0, x1, y1] = tree.bounds(id)?.edges();
    let center = Point::new(f64::midpoint(x0, x1), f64::midpoint(y0, y1));
    send(tree, pointer(center, true))?;
    send(tree, pointer(center, false))
}

#[cfg(any(feature = "button", feature = "segmented", feature = "toggle"))]
fn offset_parent(tree: &mut UiTree) -> Result<NodeId, UiError> {
    tree.mount(
        tree.root(),
        node().style_patch(StylePatch {
            layout: LayoutPatch {
                position: Some(Position::Absolute),
                width: Some(px(244.)),
                height: Some(px(100.)),
                inset: Some(Edges {
                    left: px(36.),
                    top: px(30.),
                    ..Edges::all(Length::Auto)
                }),
                ..Default::default()
            },
            ..Default::default()
        }),
    )
}

#[cfg(any(feature = "segmented", feature = "tabs", feature = "toggle"))]
fn fills(
    tree: &mut UiTree,
    color: oxiview_base::Color,
) -> Result<Vec<(Rect, oxiview_base::Affine)>, Box<dyn std::error::Error>> {
    let painted = tree.paint(VIEWPORT, 1.)?;
    Ok(painted
        .scene
        .encode(painted.root)?
        .nodes
        .into_iter()
        .filter_map(|draw| match draw {
            EncodedNode::Draw {
                primitive: Primitive::Fill(rect, _, Brush::Solid(fill)),
                transform,
                ..
            } if fill == color => Some((rect, transform)),
            _ => None,
        })
        .collect())
}

#[cfg(any(feature = "segmented", feature = "tabs"))]
fn visible_fill(
    tree: &mut UiTree,
    ink: oxiview_base::Color,
) -> Result<Rect, Box<dyn std::error::Error>> {
    let fills = fills(tree, ink)?;
    let [(rect, transform)] = fills.as_slice() else {
        return Err(format!("expected one indicator fill, got {fills:?}").into());
    };
    let [x0, y0, x1, y1] = rect.edges();
    let start = transform.transform_point(Point::new(x0, y0));
    let end = transform.transform_point(Point::new(x1, y1));
    Ok(Rect::new(start.x(), start.y(), end.x(), end.y()))
}

#[cfg(any(feature = "button", feature = "segmented", feature = "toggle"))]
fn assert_contained(container: Rect, rect: Rect, transform: oxiview_base::Affine) {
    let [left, top, right, bottom] = container.edges();
    let [x0, y0, x1, y1] = rect.edges();
    for point in [(x0, y0), (x1, y0), (x0, y1), (x1, y1)] {
        let point = transform.transform_point(Point::new(point.0, point.1));
        let tolerance = 0.0001;
        assert!(
            (left - tolerance..=right + tolerance).contains(&point.x())
                && (top - tolerance..=bottom + tolerance).contains(&point.y()),
            "{point:?} is outside {container:?}"
        );
    }
}

#[test]
fn legacy_theme_document_only_contains_enabled_control_rules()
-> Result<(), Box<dyn std::error::Error>> {
    for (enabled, rule) in [
        (cfg!(feature = "button"), "[rules.button]"),
        (cfg!(feature = "button"), "[rules.keycap]"),
        (cfg!(feature = "toggle"), "[rules.filter-chip]"),
        (cfg!(feature = "toggle"), "[rules.checkbox]"),
        (cfg!(feature = "toggle"), "[rules.radio-option]"),
        (cfg!(feature = "tree"), "[rules.tree-row]"),
        (cfg!(feature = "text-field"), "[rules.number-step]"),
        (cfg!(feature = "segmented"), "[rules.segments]"),
        (cfg!(feature = "tabs"), "[rules.tabs]"),
        (cfg!(feature = "text-field"), "[rules.text-field]"),
        (cfg!(feature = "scrollbar"), "[rules.scrollbar]"),
    ] {
        assert_eq!(CONTROL_THEME.contains(rule), enabled, "{rule}");
    }
    Theme::from_toml(CONTROL_THEME)?;
    Ok(())
}

#[cfg(any(feature = "button", feature = "segmented", feature = "text-field"))]
fn ring(
    tree: &mut UiTree,
    color: oxiview_base::Color,
) -> Result<Option<(oxiview_base::Rect, f64)>, Box<dyn std::error::Error>> {
    let painted = tree.paint(VIEWPORT, 1.)?;
    Ok(painted
        .scene
        .encode(painted.root)?
        .nodes
        .iter()
        .find_map(|draw| {
            if let EncodedNode::Draw {
                primitive: Primitive::Stroke(rect, _, width, Brush::Solid(candidate)),
                ..
            } = draw
                && *candidate == color
                && *width == LinearMetrics::FOCUS_WIDTH
            {
                Some((*rect, *width))
            } else {
                None
            }
        }))
}

#[cfg(feature = "segmented")]
fn ring_width(
    tree: &mut UiTree,
    color: oxiview_base::Color,
) -> Result<Option<f64>, Box<dyn std::error::Error>> {
    Ok(ring(tree, color)?.map(|(_, width)| width))
}

#[cfg(feature = "button")]
fn spinner_transform(
    tree: &mut UiTree,
) -> Result<oxiview_base::Affine, Box<dyn std::error::Error>> {
    let color = tree.linear_palette().text_secondary;
    button_ink::assert_spinner_arc(tree, color, None)
}

#[cfg(all(feature = "tree", feature = "text-field", feature = "toggle"))]
mod additions;
