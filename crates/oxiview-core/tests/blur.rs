//! Exercises retained filtering, translucent panel fallback, and motion in mounted trees.

use oxiview_base::{Color, CornerRadii, Rect, Size};
use oxiview_core::{UiTree, node};
use oxiview_platform::SystemPreferences;
use oxiview_scene::{Brush, EncodedOperation, EncodedScene, Primitive};
use oxiview_style::{
    AppearanceMode, BoxShadow, LayoutPatch, LayoutStyle, Length, Style, StylePatch, Theme,
    linear::LinearPalette,
    motion::{Easing, MotionSpec},
};
use std::time::Duration;

type TestResult = Result<(), Box<dyn std::error::Error>>;
const VIEW: Size = Size::new(60.0, 40.0);

#[test]
fn underlay_mount_move_and_removal_update_retained_frosted_bounds() -> TestResult {
    use oxiview_base::{Affine, UnderlayContent};
    use oxiview_style::Position;
    let mut tree = UiTree::new()?;
    let mut style = panel();
    style.layout.position = Position::Absolute;
    style.background = Color::from_rgba8(0, 0, 0, 0);
    let mount = || {
        node()
            .style(style.clone())
            .underlay(UnderlayContent::default())
    };
    let slot = tree.mount(tree.root(), mount())?;
    assert!(matches!(
        tree.mount(tree.root(), mount()),
        Err(oxiview_core::UiError::DuplicateUnderlay)
    ));
    let frost = tree.append(
        tree.root(),
        Style {
            backdrop_blur: 8.0,
            ..style.clone()
        },
    )?;
    assert_eq!(
        paints(&mut tree)?,
        [Paint::Fill(Color::from_rgba8(255, 255, 255, 237))]
    );
    tree.set_appearance_mode(AppearanceMode::Dark)?;
    assert_eq!(
        paints(&mut tree)?,
        [Paint::Fill(Color::from_rgba8(34, 37, 46, 242))]
    );
    tree.set_reduced_transparency(true)?;
    assert_eq!(
        paints(&mut tree)?,
        [Paint::Fill(LinearPalette::dark().elevated)]
    );
    tree.set_reduced_transparency(false)?;
    let mut moved = style.clone();
    moved.layout.inset.left = Length::Points(45.0);
    tree.set_style(slot, moved)?;
    assert!(paint(&mut tree)?.has_blurs());
    tree.set_style(slot, style.clone())?;
    assert!(!paint(&mut tree)?.has_blurs());
    let shift = Affine::new([1.0, 0.0, 0.0, 1.0, 45.0, 0.0]);
    tree.set_composite(slot, shift, 1.0)?;
    let rect = tree
        .paint(VIEW, 2.0)?
        .underlay
        .ok_or("missing underlay")?
        .rect;
    assert_eq!(rect, Rect::new(0.0, 0.0, 40.0, 24.0));
    tree.set_composite(frost, shift, 1.0)?;
    assert!(paint(&mut tree)?.has_blurs());
    tree.clear_composite(frost)?;
    let tint = Color::from_rgba8(40, 50, 60, 160);
    tree.set_style(
        frost,
        Style {
            background: tint,
            backdrop_blur: 8.0,
            ..style.clone()
        },
    )?;
    assert_eq!(paints(&mut tree)?, [Paint::Fill(tint)]);
    tree.command_sender().remove(slot)?;
    tree.flush_updates(VIEW, |_, _, _| {})?;
    assert!(tree.paint(VIEW, 1.0)?.underlay.is_none());
    assert!(paint(&mut tree)?.has_blurs());
    tree.mount(tree.root(), mount())?;
    assert!(!paint(&mut tree)?.has_blurs());
    Ok(())
}

fn panel() -> Style {
    Style {
        layout: LayoutStyle {
            width: Length::Points(40.0),
            height: Length::Points(24.0),
            ..LayoutStyle::default()
        },
        border_radii: CornerRadii::uniform(6.0),
        background: Color::from_rgba8(255, 255, 255, 184),
        ..Style::default()
    }
}

fn paint(tree: &mut UiTree) -> Result<EncodedScene, Box<dyn std::error::Error>> {
    let snapshot = tree.paint(VIEW, 1.0)?;
    Ok(snapshot.scene.encode(snapshot.root)?)
}

#[derive(Debug, PartialEq)]
enum Paint {
    Layer(f64),
    End,
    Backdrop(f64, Rect, CornerRadii),
    Fill(Color),
}

fn paints(tree: &mut UiTree) -> Result<Vec<Paint>, Box<dyn std::error::Error>> {
    Ok(paint(tree)?
        .operations()
        .filter_map(|operation| match operation {
            EncodedOperation::BeginLayerBlur { sigma, .. } => Some(Paint::Layer(sigma)),
            EncodedOperation::EndLayer => Some(Paint::End),
            EncodedOperation::Draw {
                primitive: Primitive::BackdropBlur { rect, radii, sigma },
                ..
            } => Some(Paint::Backdrop(*sigma, *rect, *radii)),
            EncodedOperation::Draw {
                primitive: Primitive::Fill(_, _, Brush::Solid(color)),
                ..
            } if color.to_srgb()[3] > 0.0 => Some(Paint::Fill(*color)),
            _ => None,
        })
        .collect())
}

#[test]
fn retained_styles_place_filters_around_the_subtree_and_beneath_the_tint() -> TestResult {
    let mut tree = UiTree::new()?;
    let mut style = panel();
    let shadow = BoxShadow::new(Color::from_rgba8(0, 0, 0, 90));
    style.box_shadow.push(shadow);
    let id = tree.append(tree.root(), style.clone())?;
    let child = Color::from_rgba8(30, 50, 70, 255);
    tree.append(
        id,
        Style {
            background: child,
            ..panel()
        },
    )?;
    let backdrop =
        |sigma| Paint::Backdrop(sigma, Rect::new(0.0, 0.0, 40.0, 24.0), style.border_radii);
    assert!(!paint(&mut tree)?.has_blurs());
    style.blur = 4.0;
    style.backdrop_blur = 8.0;
    tree.set_style(id, style.clone())?;
    assert_eq!(
        paints(&mut tree)?,
        [
            Paint::Layer(4.0),
            Paint::Fill(shadow.color),
            backdrop(8.0),
            Paint::Fill(style.background),
            Paint::Fill(child),
            Paint::End,
        ]
    );
    let before = tree.diagnostics();
    style.box_shadow.clear();
    style.blur = 2.0;
    style.backdrop_blur = 0.0;
    tree.set_style(id, style.clone())?;
    assert_eq!(
        paints(&mut tree)?,
        [
            Paint::Layer(2.0),
            Paint::Fill(style.background),
            Paint::Fill(child),
            Paint::End
        ]
    );
    style.backdrop_blur = 6.0;
    style.box_shadow.push(shadow);
    tree.set_style(id, style.clone())?;
    assert_eq!(
        paints(&mut tree)?,
        [
            Paint::Layer(2.0),
            Paint::Fill(shadow.color),
            backdrop(6.0),
            Paint::Fill(style.background),
            Paint::Fill(child),
            Paint::End,
        ]
    );
    assert_eq!(tree.diagnostics().scene_builds, before.scene_builds);
    style.blur = 0.0;
    style.backdrop_blur = 0.0;
    tree.set_style(id, style)?;
    assert!(!paint(&mut tree)?.has_blurs());
    assert_eq!(tree.diagnostics().layout_passes, before.layout_passes);
    Ok(())
}

#[test]
fn blur_motion_samples_logical_sigma_and_settles_with_system_reduce_motion() -> TestResult {
    let mut tree = UiTree::new()?;
    let style = panel();
    let id = tree.append(tree.root(), style.clone())?;
    let _ = paint(&mut tree)?;
    tree.transition_style(
        id,
        Style {
            blur: 4.0,
            backdrop_blur: 12.0,
            ..style
        },
        MotionSpec::Timed {
            duration: Duration::from_millis(100),
            easing: Easing::Linear,
        },
    )?;
    tree.advance_style_transitions(Duration::ZERO)?;
    tree.advance_style_transitions(Duration::from_millis(50))?;
    assert_eq!(
        (tree.style(id)?.blur, tree.style(id)?.backdrop_blur),
        (2.0, 6.0)
    );
    assert!(paints(&mut tree)?.contains(&Paint::Layer(2.0)));
    tree.set_system_preferences(SystemPreferences {
        reduced_motion: Some(true),
        ..Default::default()
    })?;
    assert_eq!(
        (tree.style(id)?.blur, tree.style(id)?.backdrop_blur),
        (4.0, 12.0)
    );
    assert!(!tree.frame_demand().style_animation);
    assert!(paints(&mut tree)?.contains(&Paint::Backdrop(
        12.0,
        Rect::new(0.0, 0.0, 40.0, 24.0),
        CornerRadii::uniform(6.0)
    )));
    Ok(())
}

#[test]
fn frosted_theme_revisions_and_system_contrast_update_the_retained_panel() -> TestResult {
    let mut tree = UiTree::new()?;
    let tint = panel().background;
    let id = tree.mount(
        tree.root(),
        node().theme_type("glass").style_patch(StylePatch {
            background: Some(tint),
            layout: LayoutPatch {
                width: Some(Length::Points(40.0)),
                height: Some(Length::Points(24.0)),
                ..Default::default()
            },
            blur: Some(0.0),
            ..Default::default()
        }),
    )?;
    tree.set_theme(Theme::from_toml(
        "version = 1\n[rules.glass]\nblur = 4\nbackdrop_blur = 12",
    )?)?;
    assert_eq!(
        (tree.style(id)?.blur, tree.style(id)?.backdrop_blur),
        (0.0, 12.0)
    );
    let frosted = paints(&mut tree)?;
    assert_eq!(
        frosted,
        [
            Paint::Backdrop(
                12.0,
                Rect::new(0.0, 0.0, 40.0, 24.0),
                CornerRadii::default()
            ),
            Paint::Fill(tint)
        ]
    );
    tree.set_reduced_transparency(true)?;
    assert_eq!(
        paints(&mut tree)?,
        [
            Paint::Fill(LinearPalette::light().elevated),
            Paint::Fill(tint)
        ]
    );
    tree.set_appearance_mode(AppearanceMode::Dark)?;
    assert_eq!(
        paints(&mut tree)?,
        [
            Paint::Fill(LinearPalette::dark().elevated),
            Paint::Fill(tint)
        ]
    );
    tree.set_reduced_transparency(false)?;
    assert_eq!(paints(&mut tree)?, frosted);
    tree.set_system_preferences(SystemPreferences {
        increased_contrast: Some(true),
        ..Default::default()
    })?;
    assert!(!paint(&mut tree)?.has_blurs());
    tree.set_system_preferences(SystemPreferences::default())?;
    assert_eq!(paints(&mut tree)?, frosted);
    Ok(())
}

#[test]
fn focus_ring_and_backdrop_follow_retained_stacking_changes_inside_a_blurred_parent() -> TestResult
{
    use oxiview_base::Affine;
    use oxiview_core::FocusPolicy;

    let mut tree = UiTree::new()?;
    let parent = tree.append(
        tree.root(),
        Style {
            blur: 2.0,
            ..panel()
        },
    )?;
    let child = tree.mount(
        parent,
        node()
            .theme_type("glass")
            .focusable(FocusPolicy::Tab)
            .style_patch(StylePatch {
                layout: panel().layout.into(),
                ..Default::default()
            }),
    )?;
    tree.set_state_transitions_enabled(false)?;
    tree.focus(child)?;
    let theme = |sigma, ring| {
        Theme::from_toml(&format!(
            "version = 1\n[rules.glass]\nbackdrop_blur = {sigma}\n[rules.glass.focused]\nfocus_ring = {{ width = 2, color = '{ring}' }}"
        ))
    };
    tree.set_theme(theme(8, "#123456")?)?;
    let _ = paint(&mut tree)?;
    let before = tree.diagnostics();
    tree.set_composite(child, Affine::IDENTITY, 0.5)?;
    tree.set_theme(theme(4, "#654321")?)?;
    let cached = paint(&mut tree)?;
    assert_eq!(tree.diagnostics().scene_builds, before.scene_builds);
    let layer = cached
        .operations()
        .position(|op| matches!(op, EncodedOperation::BeginLayer { opacity: 0.5, .. }))
        .ok_or("missing opacity group")?;
    let ring = cached
        .operations()
        .skip(layer + 1)
        .take_while(|op| !matches!(op, EncodedOperation::EndLayer))
        .find_map(|op| match op {
            EncodedOperation::Draw {
                primitive: Primitive::Stroke(_, _, _, Brush::Solid(color)),
                ..
            } => Some(*color),
            _ => None,
        });
    assert_eq!(ring, Some(Color::from_rgba8(0x65, 0x43, 0x21, 0xff)));
    tree.paint(VIEW, 2.0)?;
    assert_eq!(paint(&mut tree)?, cached);
    tree.clear_composite(child)?;
    let lifted = paint(&mut tree)?;
    tree.paint(VIEW, 2.0)?;
    assert_eq!(paint(&mut tree)?, lifted);
    Ok(())
}

#[test]
fn changing_backdrop_quality_updates_the_existing_panel_and_preserves_reduced_transparency()
-> TestResult {
    use oxiview_style::BlurQuality;
    let mut tree = UiTree::new()?;
    let mut style = Style {
        backdrop_blur: 16.,
        ..panel()
    };
    let id = tree.append(tree.root(), style.clone())?;
    assert!(matches!(
        paints(&mut tree)?.first(),
        Some(Paint::Backdrop(..))
    ));
    for quality in [BlurQuality::Adaptive, BlurQuality::DualKawase] {
        style.backdrop_quality = quality;
        tree.set_style(id, style.clone())?;
        let scene = paint(&mut tree)?;
        assert!(scene.operations().any(|op|matches!(op, EncodedOperation::Draw {primitive:Primitive::BackdropGroup(group),..} if group.quality==quality && group.panes.len()==1)));
        tree.set_reduced_transparency(true)?;
        assert!(!paint(&mut tree)?.has_blurs());
        tree.set_reduced_transparency(false)?;
    }
    Ok(())
}
