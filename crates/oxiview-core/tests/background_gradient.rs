//! Tests rounded gradient paint and retained updates through a mounted node.

use oxiview_base::{Color, CornerRadii, Point, Size};
use oxiview_core::{UiTree, node};
use oxiview_scene::{Brush, ColorStop, EncodedNode, Primitive};
use oxiview_style::{
    AppearanceMode, GradientStop, LayoutPatch, LayoutStyle, Length, LinearGradient, Style,
    StylePatch, Theme, linear::LinearPalette,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;
const SIZE: Size = Size::new(80.0, 40.0);

#[test]
fn gradient_theme_revisions_repaint_resolved_stops_and_clear_fallback() -> TestResult {
    let mut tree = UiTree::new()?;
    let theme = |angle| {
        Theme::from_linear_toml(&format!(
            "version=1\n[rules.panel]\nbackground_gradient={{angle={angle},stops=[{{at=0,color='@canvas'}},{{at=1,color='@base'}}]}}"
        ))
    };
    tree.set_theme_fallback(theme(180)?)?;
    tree.mount(
        tree.root(),
        node().theme_type("panel").style_patch(StylePatch {
            layout: LayoutPatch {
                width: Some(Length::Points(SIZE.width())),
                height: Some(Length::Points(SIZE.height())),
                ..Default::default()
            },
            ..Default::default()
        }),
    )?;
    let read_gradient = |tree: &mut UiTree| -> Result<_, Box<dyn std::error::Error>> {
        let painted = tree.paint(SIZE, 1.0)?;
        Ok(painted
            .scene
            .encode(painted.root)?
            .nodes
            .into_iter()
            .find_map(|node| match node {
                EncodedNode::Draw {
                    primitive: Primitive::Fill(_, _, Brush::LinearGradient(start, _, stops)),
                    ..
                } => stops.first().map(|stop| (start, stop.color)),
                _ => None,
            }))
    };
    assert_eq!(
        read_gradient(&mut tree)?,
        Some((Point::new(40.0, 0.0), LinearPalette::light().canvas))
    );
    let before = tree.diagnostics();
    tree.set_appearance_mode(AppearanceMode::Dark)?;
    tree.set_theme(theme(135)?)?;
    let (start, color) = read_gradient(&mut tree)?.ok_or("missing themed gradient")?;
    assert!((start.x() - 10.0).abs() < 1e-10 && (start.y() + 10.0).abs() < 1e-10);
    assert_eq!(color, LinearPalette::dark().canvas);
    tree.set_theme(Theme::from_toml(
        "version=1\n[rules.panel]\nbackground_gradient='none'",
    )?)?;
    assert_eq!(read_gradient(&mut tree)?, None);
    tree.set_theme(Theme::default())?;
    assert_eq!(
        read_gradient(&mut tree)?,
        Some((Point::new(40.0, 0.0), LinearPalette::dark().canvas))
    );
    assert_eq!(tree.diagnostics().scene_builds, before.scene_builds);
    assert_eq!(tree.diagnostics().layout_passes, before.layout_passes);
    Ok(())
}

#[test]
fn gradient_angle_and_underlay_changes_replace_retained_rounded_fills() -> TestResult {
    let mut tree = UiTree::new()?;
    let root = tree.root();
    let mut style = Style {
        layout: LayoutStyle {
            width: Length::Points(SIZE.width()),
            height: Length::Points(SIZE.height()),
            ..Default::default()
        },
        border_radii: CornerRadii::uniform(7.0),
        ..Default::default()
    };
    tree.set_style(root, style.clone())?;
    let first = tree.paint(SIZE, 1.0)?;
    let original_bounds = tree.painted_background_bounds(&first, root);
    let before = tree.diagnostics();
    let stops = [
        GradientStop {
            position: 0.0,
            color: Color::from_rgba8(12, 34, 56, 128),
        },
        GradientStop {
            position: 1.0,
            color: Color::from_rgba8(23, 45, 67, 255),
        },
    ];
    let expected_stops = stops.map(|stop| ColorStop {
        position: stop.position,
        color: stop.color,
    });
    for (angle, start, end, alpha) in [
        (180.0, (40.0, 0.0), (40.0, 40.0), 128),
        (135.0, (10.0, -10.0), (70.0, 50.0), 255),
        (90.0, (0.0, 20.0), (80.0, 20.0), 0),
    ] {
        style.background = Color::from_rgba8(130, 140, 150, alpha);
        style.background_gradient = Some(LinearGradient {
            angle_deg: angle,
            stops: stops.to_vec(),
        });
        tree.set_style(root, style.clone())?;
        let painted = tree.paint(SIZE, 1.0)?;
        let encoded = painted.scene.encode(painted.root)?;
        assert_eq!(encoded.nodes.len(), if alpha == 0 { 1 } else { 2 });
        if alpha > 0 {
            assert!(matches!(&encoded.nodes[0], EncodedNode::Draw {
                primitive: Primitive::Fill(_, _, Brush::Solid(color)), ..
            } if *color == style.background));
        }
        let Some(EncodedNode::Draw {
            primitive: Primitive::Fill(rect, radii, Brush::LinearGradient(a, b, scene_stops)),
            ..
        }) = encoded.nodes.last()
        else {
            return Err("expected a gradient above the base".into());
        };
        assert_eq!(Some(*rect), original_bounds);
        assert_eq!(*radii, style.border_radii);
        assert_eq!(scene_stops, &expected_stops);
        for (actual, (x, y)) in [(a, start), (b, end)] {
            assert!((actual.x() - x).abs() < 1e-10 && (actual.y() - y).abs() < 1e-10);
        }
    }
    style.background_gradient = None;
    tree.set_style(root, style)?;
    let cleared = tree.paint(SIZE, 1.0)?;
    assert_eq!(
        tree.painted_background_bounds(&cleared, root),
        original_bounds
    );
    assert!(matches!(
        cleared.scene.encode(cleared.root)?.nodes.as_slice(),
        [EncodedNode::Draw {
            primitive: Primitive::Fill(_, _, Brush::Solid(_)),
            ..
        }]
    ));
    assert_eq!(tree.diagnostics().scene_builds, before.scene_builds);
    assert_eq!(tree.diagnostics().layout_passes, before.layout_passes);
    assert_eq!(
        original_bounds.map(|rect| rect.origin()),
        Some(Point::default())
    );
    Ok(())
}
