//! Exercises theme resolution, gradient placement and retained subtree blending.

use oxiview_base::{Affine, Color, Point, Size};
use oxiview_core::{UiTree, node};
use oxiview_scene::{BlendMode, Brush, EncodedOperation, Primitive};
use oxiview_style::{Edges, LayoutPatch, LayoutStyle, Length, Style, StylePatch, Theme};

const SIZE: Size = Size::new(100.0, 80.0);
type TestResult = Result<(), Box<dyn std::error::Error>>;

fn theme(geometry: &str, blend: &str) -> Result<Theme, oxiview_style::ThemeError> {
    Theme::from_toml(&format!(
        "version=1\n[rules.panel]\nblend_mode='{blend}'\nbackground_gradient={{ {geometry}, stops=[{{at=0,color='#ffffff'}},{{at=1,color='#00000000'}}] }}"
    ))
}

#[test]
fn theme_edits_replace_local_gradient_geometry_inside_one_retained_blend_group() -> TestResult {
    let mut tree = UiTree::new()?;
    let root = tree.root();
    let mut root_style = tree.style(root)?.clone();
    root_style.layout.padding = Edges::all(Length::Points(7.0));
    tree.set_style(root, root_style)?;
    let radial =
        "kind='radial', start_center=[3,4], start_radius=2, end_center=[5,8], end_radius=12";
    tree.set_theme(theme(radial, "multiply")?)?;
    let panel = tree.mount(
        root,
        node().theme_type("panel").style_patch(StylePatch {
            layout: LayoutPatch {
                width: Some(Length::Points(40.0)),
                height: Some(Length::Points(30.0)),
                ..Default::default()
            },
            ..Default::default()
        }),
    )?;
    // Opacity is explicitly controlled while the theme owns the group's blend mode.
    tree.set_composite(panel, Affine::IDENTITY, 0.75)?;
    let first = tree.paint(SIZE, 2.0)?;
    let before = tree.diagnostics();
    let encoded = first.scene.encode(first.root)?;
    let nodes: Vec<_> = encoded.operations().collect();
    assert!(nodes.windows(3).any(|group| matches!(group, [
        EncodedOperation::BeginLayer { blend_mode: BlendMode::Multiply, opacity: 0.75 },
        EncodedOperation::Draw { primitive: Primitive::Fill(_, _, Brush::RadialGradient {
            start_center, start_radius: 2.0, end_center, end_radius: 12.0, ..
        }), .. },
        EncodedOperation::EndLayer,
    ] if *start_center == Point::new(10.0, 11.0) && *end_center == Point::new(12.0, 15.0))));

    let sweep = "kind='sweep', center=[8,5], start_angle=-1.0, end_angle=3.0";
    tree.set_theme(theme(sweep, "screen")?)?;
    let next = tree.paint(SIZE, 2.0)?;
    let encoded = next.scene.encode(next.root)?;
    let nodes: Vec<_> = encoded.operations().collect();
    assert!(nodes.windows(3).any(|group| matches!(group, [
        EncodedOperation::BeginLayer { blend_mode: BlendMode::Screen, opacity: 0.75 },
        EncodedOperation::Draw { primitive: Primitive::Fill(_, _, Brush::SweepGradient {
            center, start_angle: -1.0, end_angle: 3.0, ..
        }), .. },
        EncodedOperation::EndLayer,
    ] if *center == Point::new(15.0, 12.0))));
    assert_eq!(tree.diagnostics().scene_builds, before.scene_builds);
    assert_eq!(tree.diagnostics().layout_passes, before.layout_passes);
    Ok(())
}

#[test]
fn changing_blend_mode_regroups_existing_descendants_without_repainting_them() -> TestResult {
    let mut tree = UiTree::new()?;
    let mut style = Style {
        layout: LayoutStyle {
            width: Length::Points(40.0),
            height: Length::Points(40.0),
            ..Default::default()
        },
        ..Default::default()
    };
    let parent = tree.append(tree.root(), style.clone())?;
    let ink = Color::from_rgba8(20, 100, 50, 255);
    tree.append(
        parent,
        Style {
            background: ink,
            ..style.clone()
        },
    )?;
    let first = tree.paint(SIZE, 1.0)?;
    let before = tree.diagnostics();
    style.blend_mode = oxiview_style::BlendMode::PlusLighter;
    tree.set_style(parent, style.clone())?;
    let blended = tree.paint(SIZE, 1.0)?;
    let encoded = blended.scene.encode(blended.root)?;
    let nodes: Vec<_> = encoded.operations().collect();
    assert!(nodes.windows(4).any(|group| matches!(group, [
        EncodedOperation::BeginLayer { blend_mode: BlendMode::PlusLighter, opacity: 1.0 },
        EncodedOperation::Draw { .. },
        EncodedOperation::Draw { primitive: Primitive::Fill(_, _, Brush::Solid(color)), .. },
        EncodedOperation::EndLayer
    ] if *color == ink)));

    style.blend_mode = oxiview_style::BlendMode::Normal;
    tree.set_style(parent, style)?;
    let normal = tree.paint(SIZE, 1.0)?;
    assert_eq!(
        normal.scene.encode(normal.root)?,
        first.scene.encode(first.root)?
    );
    assert_eq!(tree.diagnostics().scene_builds, before.scene_builds);
    assert_eq!(
        tree.diagnostics().paint_node_visits,
        before.paint_node_visits
    );
    Ok(())
}
