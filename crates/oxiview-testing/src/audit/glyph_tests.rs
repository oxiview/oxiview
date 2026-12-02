//! Exercises the glyph audit with retained groups and shared reference targets.

use super::{AuditError, MissingGlyph, assert_no_missing_glyphs, find_missing_glyphs};
use oxiview_base::{Affine, Color, CornerRadii, Glyph, GlyphFont, GlyphKind, Point, Rect};
use oxiview_scene::{Brush, NodeKind, Primitive, Scene};
use std::{error::Error, sync::Arc};

fn glyph(id: u16, alpha: u8) -> NodeKind {
    NodeKind::Draw(Primitive::Glyph(Glyph {
        // The scene carries opaque font data. The audit only inspects shaped IDs.
        font: GlyphFont::new(Arc::from([1])),
        face_index: 0,
        glyph_id: id,
        size: 16.0,
        origin: Point::new(2.0, 3.0),
        color: Color::from_rgba8(0, 0, 0, alpha),
        variations: Arc::from([]),
        kind: GlyphKind::Outline,
    }))
}

#[test]
fn glyph_audit_nested_transparency_only_reports_visible_draws() -> Result<(), Box<dyn Error>> {
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, NodeKind::Opacity(0.5))?;
    let hidden = scene.insert(Some(root), 0, NodeKind::Opacity(0.0))?;
    let nested = scene.insert(Some(hidden), 0, NodeKind::Opacity(0.8))?;
    scene.insert(Some(nested), 0, glyph(0, 255))?;
    scene.insert(Some(hidden), 1, glyph(0, 255))?;
    scene.insert(Some(root), 1, glyph(0, 0))?;
    scene.insert(Some(root), 2, glyph(27, 255))?;
    assert_no_missing_glyphs(&scene, root)?;

    scene.insert(Some(root), 3, glyph(0, 128))?;
    assert_eq!(
        find_missing_glyphs(&scene, root)?,
        [MissingGlyph {
            draw_index: 4,
            origin: Point::new(2.0, 3.0),
            size: 16.0,
        }]
    );
    Ok(())
}

#[test]
fn glyph_audit_referenced_placements_report_each_scene_origin() -> Result<(), Box<dyn Error>> {
    let mut scene = Scene::new();
    let definition = scene.insert(None, 0, glyph(0, 255))?;
    let background = Primitive::Fill(
        Rect::new(0.0, 0.0, 100.0, 100.0),
        CornerRadii::default(),
        Brush::Solid(Color::from_rgba8(255, 255, 255, 255)),
    );
    let root = scene.insert(None, 1, NodeKind::Draw(background))?;
    let first = Affine::new([2.0, 0.0, 0.0, 3.0, 5.0, 6.0]);
    scene.insert(Some(root), 0, NodeKind::Reference(definition, first))?;
    scene.insert(
        Some(root),
        1,
        NodeKind::Reference(definition, Affine::IDENTITY),
    )?;
    assert_eq!(
        find_missing_glyphs(&scene, root)?,
        [
            MissingGlyph {
                draw_index: 1,
                origin: Point::new(9.0, 15.0),
                size: 16.0,
            },
            MissingGlyph {
                draw_index: 2,
                origin: Point::new(2.0, 3.0),
                size: 16.0,
            }
        ]
    );
    assert!(matches!(
        assert_no_missing_glyphs(&scene, root),
        Err(AuditError::MissingGlyphs { count: 2, first_origin })
            if first_origin == Point::new(9.0, 15.0)
    ));
    Ok(())
}

#[test]
fn glyph_audit_removed_root_propagates_scene_error() -> Result<(), Box<dyn Error>> {
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, glyph(1, 255))?;
    scene.remove(root)?;
    assert!(matches!(
        assert_no_missing_glyphs(&scene, root),
        Err(AuditError::Scene(oxiview_scene::Error::MissingNode(id))) if id == root
    ));
    Ok(())
}
