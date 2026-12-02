//! Mounted button and keycap geometry, adaptive strokes, and pressed appearance.

use super::*;
use oxiview_base::{Affine, Color, PathCommand};
use oxiview_scene::{Clip, StrokeStyle};
use oxiview_style::TransformOrigin;

// At this scale text is emitted as inspectable vector glyphs.
const GLYPH_SCALE: f64 = 8.;

pub(super) fn assert_spinner_arc(
    tree: &mut UiTree,
    ink: Color,
    bounds: Option<Rect>,
) -> Result<Affine, Box<dyn std::error::Error>> {
    let painted = tree.paint(VIEWPORT, 1.)?;
    let encoded = painted.scene.encode(painted.root)?;
    let mut strokes = Vec::new();
    for draw in encoded.nodes {
        if let EncodedNode::Draw {
            primitive: Primitive::StrokePath(path, style, Brush::Solid(color)),
            transform,
            clips,
        } = draw
            && clips.iter().all(|clip| {
                let (Clip::Rect(rect) | Clip::RoundedRect(rect, _)) = clip.shape;
                rect.size().width() > 0. && rect.size().height() > 0.
            })
        {
            let commands = path.commands();
            let [r, g, b, _] = ink.to_srgb();
            if commands.last() == Some(&PathCommand::Close) {
                assert_eq!(style, StrokeStyle::new(1.65));
                assert_eq!(color, Color::from_srgb([r, g, b, 0.28]));
                assert_eq!(commands.len(), 6);
            } else {
                assert_eq!(color, ink);
                assert_eq!(style, StrokeStyle::round(1.65));
                let [PathCommand::MoveTo(start), PathCommand::CubicTo(_, _, end)] = commands else {
                    return Err("expected one quarter-circle cubic".into());
                };
                assert_eq!(*start, Point::new(12.25, 7.));
                assert_eq!(*end, Point::new(7., 1.75));
            }
            if let Some(bounds) = bounds {
                // Both strokes include their full half-width inside the 14-point box.
                assert_contained(
                    bounds,
                    Rect::from_origin_size(Point::new(0.925, 0.925), Size::new(12.15, 12.15)),
                    transform,
                );
            }
            strokes.push((style, transform));
        }
    }
    let [(track, track_transform), (arc, arc_transform)] = strokes.as_slice() else {
        return Err(format!("expected one visible track and arc, found {strokes:?}").into());
    };
    assert_eq!(*track, StrokeStyle::new(1.65));
    assert_eq!(*arc, StrokeStyle::round(1.65));
    assert_eq!(track_transform, arc_transform);
    Ok(*arc_transform)
}

#[test]
fn neutral_loading_keeps_visible_vector_ink_in_sync_with_appearance()
-> Result<(), Box<dyn std::error::Error>> {
    let mut tree = UiTree::with_text_system(system()?)?;
    tree.set_reduced_motion_policy(oxiview_core::ReducedMotionPolicy::Always)?;
    let button = Button::default();
    let parent = offset_parent(&mut tree)?;
    let id = tree.mount(
        parent,
        button
            .view("Save", typography(), || {})
            .style_patch(StylePatch {
                layout: LayoutPatch {
                    width: Some(px(124.)),
                    ..Default::default()
                },
                ..Default::default()
            }),
    )?;
    tree.layout(VIEWPORT)?;
    let before = tree.bounds(id)?;
    let label = tree.children(id)?[0];
    tree.set_text(label, "Saving")?;
    tree.layout(VIEWPORT)?;
    let label_size = tree.bounds(label)?.size();
    button.set_loading(&mut tree, true)?;
    tree.layout(VIEWPORT)?;
    let row = tree.children(id)?[0];
    let indicator = tree.children(row)?[0];
    let bounds = tree.bounds(indicator)?;
    assert_eq!(tree.bounds(id)?, before);
    assert_eq!(tree.bounds(label)?.size(), label_size);
    assert!((tree.bounds(label)?.edges()[0] - bounds.edges()[2] - 6.).abs() < 1e-4);
    for (mode, palette) in [
        (AppearanceMode::Light, LinearPalette::light()),
        (AppearanceMode::Dark, LinearPalette::dark()),
        (AppearanceMode::Light, LinearPalette::light()),
    ] {
        tree.set_appearance_mode(mode)?;
        assert_spinner_arc(&mut tree, palette.text_secondary, Some(bounds))?;
        label_transform(&mut tree, palette.text_primary)?;
        assert!(!tree.frame_demand().style_animation);
    }
    tree.set_text(label, "Saved")?;
    button.set_loading(&mut tree, false)?;
    assert_eq!(tree.children(id)?, &[label]);
    assert_eq!(tree.text_source(label)?, "Saved");
    Ok(())
}

#[test]
fn keycap_adapts_to_appearance_and_leaves_the_enclosing_hit_target()
-> Result<(), Box<dyn std::error::Error>> {
    let mut tree = UiTree::with_text_system(system()?)?;
    let parent = offset_parent(&mut tree)?;
    let key = tree.mount(parent, keycap("Esc"))?;
    tree.layout(VIEWPORT)?;
    let text_id = tree.children(key)?[0];
    let size = tree.bounds(key)?.size();
    let text_size = tree.bounds(text_id)?.size();
    assert_eq!(size.width() - text_size.width(), 12.);
    assert_eq!(text_size.height(), 14.);
    assert_eq!(size.height(), 18.);
    assert_eq!(
        tree.hit_test(point(tree.bounds(key)?, Point::new(4., 4.)))?,
        Some(parent)
    );
    assert_eq!(
        tree.semantics(key)?.ok_or("missing keycap label")?.label,
        "Esc"
    );
    for (mode, palette) in [
        (AppearanceMode::Light, LinearPalette::light()),
        (AppearanceMode::Dark, LinearPalette::dark()),
    ] {
        tree.set_appearance_mode(mode)?;
        let style = tree.style(key)?;
        assert_eq!(style.background, palette.container);
        assert_eq!(style.border_color, palette.border_subtle);
        let shadow = style.box_shadow.first().ok_or("missing keycap lip")?;
        assert_eq!(
            (shadow.color, shadow.offset_y, shadow.blur),
            (palette.border_subtle, 1., 0.)
        );
        label_transform(&mut tree, palette.text_primary)?;
    }
    Ok(())
}

#[test]
fn shortcut_symbols_use_theme_strokes_and_shape_only_the_ascii_suffix()
-> Result<(), Box<dyn std::error::Error>> {
    for (caption, suffix) in [
        ("⌘N", "N"),
        ("⌘F", "F"),
        ("←", ""),
        ("→", ""),
        ("↑", ""),
        ("↓", ""),
    ] {
        let mut tree = UiTree::with_text_system(system()?)?;
        let parent = offset_parent(&mut tree)?;
        let cap = tree.mount(parent, keycap(caption))?;
        tree.layout(VIEWPORT)?;
        assert_eq!(tree.bounds(cap)?.size().height(), 18.);
        assert_eq!(tree.semantics(cap)?.ok_or("missing label")?.label, caption);
        let content = tree.children(cap)?[0];
        let symbol = if suffix.is_empty() {
            content
        } else {
            tree.children(content)?[0]
        };
        assert_eq!(tree.bounds(symbol)?.size(), Size::new(10., 10.));
        for mode in [AppearanceMode::Light, AppearanceMode::Dark] {
            tree.set_appearance_mode(mode)?;
            let ink = tree.linear_palette().text_primary;
            let frame = tree.paint(VIEWPORT, GLYPH_SCALE)?;
            let mut strokes = 0;
            let mut letters = 0;
            for draw in frame.scene.encode(frame.root)?.nodes {
                let EncodedNode::Draw {
                    primitive, clips, ..
                } = draw
                else {
                    continue;
                };
                if clips.iter().any(|clip| {
                    let (Clip::Rect(rect) | Clip::RoundedRect(rect, _)) = clip.shape;
                    rect.size().width() == 0. || rect.size().height() == 0.
                }) {
                    continue;
                }
                match primitive {
                    Primitive::StrokePath(_, style, Brush::Solid(color)) => {
                        assert_eq!((style, color), (StrokeStyle::round(1.2), ink));
                        strokes += 1;
                    }
                    Primitive::Glyph(glyph) => {
                        assert_ne!(glyph.glyph_id, 0, "missing glyph for {caption}");
                        letters += 1;
                    }
                    _ => {}
                }
            }
            assert_eq!((strokes, letters), (1, suffix.len()), "{caption}");
        }
    }
    Ok(())
}

#[test]
fn button_press_scales_the_face_and_disabled_preserves_the_label_foreground()
-> Result<(), Box<dyn std::error::Error>> {
    for primary in [false, true] {
        let mut tree = UiTree::with_text_system(system()?)?;
        tree.set_state_transitions_enabled(false)?;
        let button = Button::default();
        let face = if primary {
            button.primary_view("Save", typography(), || {})
        } else {
            button.view("Save", typography(), || {})
        };
        let id = tree.mount(tree.root(), face)?;
        tree.layout(VIEWPORT)?;
        for (mode, shadow, highlight) in [
            (AppearanceMode::Light, Color::from_rgba8(18, 19, 22, 13), 0.),
            (
                AppearanceMode::Dark,
                Color::from_rgba8(0, 0, 0, 89),
                13. / 255.,
            ),
        ] {
            tree.set_appearance_mode(mode)?;
            let shadows = &tree.style(id)?.box_shadow;
            assert_eq!(shadows[0].color, shadow);
            assert_eq!(
                (shadows[0].offset_y, shadows[0].blur, shadows[0].inset),
                (1., 2., false)
            );
            assert_eq!(shadows[1].color.to_srgb()[3], highlight);
            assert_eq!((shadows[1].offset_y, shadows[1].inset), (1., true));
        }
        let palette = tree.linear_palette();
        let color = if primary {
            palette.on_accent
        } else {
            palette.text_primary
        };
        let fill = if primary {
            palette.accent
        } else {
            palette.elevated
        };
        let bounds = tree.bounds(id)?;
        let position = point(bounds, Point::new(8., 8.));
        let original = label_transform(&mut tree, color)?;
        send(&mut tree, pointer(position, true))?;
        assert_eq!(tree.style(id)?.transform_origin, TransformOrigin::CENTER);
        assert_eq!(tree.style(id)?.scale, 0.98);
        assert_eq!(tree.bounds(id)?, bounds);
        assert_eq!(tree.hit_test(position)?, Some(id));
        assert!(tree.style(id)?.box_shadow.is_empty());
        let pressed = label_transform(&mut tree, color)?;
        assert!((pressed.coefficients()[0] / original.coefficients()[0] - 0.98).abs() < 1e-6);
        send(&mut tree, pointer(position, false))?;
        assert_eq!(label_transform(&mut tree, color)?, original);
        button.set_enabled(&mut tree, false)?;
        assert_eq!(tree.style(id)?.background, fill);
        assert_eq!(tree.style(id)?.opacity, LinearMetrics::DISABLED_OPACITY);
        assert!(tree.style(id)?.box_shadow.is_empty());
        let label = tree.children(id)?[0];
        assert_eq!(tree.style(label)?.opacity, 1.);
        label_transform(&mut tree, color)?;
    }
    Ok(())
}

#[test]
fn pressed_scale_settles_at_eighty_milliseconds() -> Result<(), Box<dyn std::error::Error>> {
    let mut tree = UiTree::with_text_system(system()?)?;
    let button = Button::default();
    let id = tree.mount(tree.root(), button.view("Save", typography(), || {}))?;
    tree.set_state_transitions_enabled(true)?;
    tree.paint(VIEWPORT, 1.)?;
    let position = point(tree.bounds(id)?, Point::new(8., 8.));
    send(&mut tree, pointer(position, true))?;
    tree.advance_style_transitions(Duration::from_millis(40))?;
    let middle = tree.style(id)?.scale;
    assert!(middle > 0.98 && middle < 1.);
    tree.advance_style_transitions(Duration::from_millis(80))?;
    assert_eq!(tree.style(id)?.scale, 0.98);
    assert!(!tree.frame_demand().style_animation);
    Ok(())
}

#[test]
fn reduced_press_keeps_full_size_across_keyboard_and_live_preference_changes()
-> Result<(), Box<dyn std::error::Error>> {
    use oxiview_core::ReducedMotionPolicy;
    use oxiview_platform::SystemPreferences;

    let mut tree = UiTree::with_text_system(system()?)?;
    let primary = Button::default();
    let id = tree.mount(
        tree.root(),
        primary.primary_view("Save", typography(), || {}),
    )?;
    tree.set_state_transitions_enabled(false)?;
    tree.layout(VIEWPORT)?;
    tree.focus(id)?;
    let palette = tree.linear_palette();
    let original = label_transform(&mut tree, palette.on_accent)?;
    send(&mut tree, key(KeyCode::Space, true))?;
    assert_eq!(tree.style(id)?.scale, 0.98);
    tree.set_system_preferences(SystemPreferences {
        reduced_motion: Some(true),
        ..Default::default()
    })?;
    tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    assert_eq!(tree.style(id)?.scale, 1.);
    assert_eq!(tree.style(id)?.background, palette.accent_pressed);
    assert_eq!(label_transform(&mut tree, palette.on_accent)?, original);
    assert!(ring(&mut tree, palette.focus_ring)?.is_some());
    tree.set_system_preferences(SystemPreferences {
        reduced_motion: Some(false),
        ..Default::default()
    })?;
    tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    assert_eq!(tree.style(id)?.scale, 0.98);
    send(&mut tree, key(KeyCode::Space, false))?;
    tree.set_reduced_motion_policy(ReducedMotionPolicy::Always)?;
    let position = point(tree.bounds(id)?, Point::new(8., 8.));
    send(&mut tree, pointer(position, true))?;
    assert_eq!(tree.style(id)?.scale, 1.);
    assert_eq!(tree.style(id)?.background, palette.accent_pressed);
    primary.set_loading(&mut tree, true)?;
    send(&mut tree, pointer(position, false))?;
    assert_eq!(tree.style(id)?.background, palette.accent);
    assert_eq!(tree.style(id)?.opacity, 1.);
    Ok(())
}

pub(super) fn label_transform(
    tree: &mut UiTree,
    color: Color,
) -> Result<Affine, Box<dyn std::error::Error>> {
    let painted = tree.paint(VIEWPORT, GLYPH_SCALE)?;
    painted
        .scene
        .encode(painted.root)?
        .nodes
        .into_iter()
        .find_map(|draw| match draw {
            EncodedNode::Draw {
                primitive: Primitive::Glyph(glyph),
                transform,
                ..
            } if glyph.color == color => Some(transform),
            _ => None,
        })
        .ok_or_else(|| "missing expected label ink".into())
}
