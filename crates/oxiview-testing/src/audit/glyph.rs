//! Audits positioned glyphs in the encoded paint order of a retained scene.

use super::AuditError;
use oxiview_base::Point;
use oxiview_scene::{EncodedNode, NodeId, Primitive, Scene};

/// One painted instance of the OpenType `.notdef` glyph (glyph ID zero).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MissingGlyph {
    /// Zero-based index among all encoded draw primitives, including transparent draws.
    pub draw_index: usize,
    /// Baseline origin in y-down scene logical points after applying the draw transform.
    pub origin: Point,
    /// Font size in local logical pixels per em, before applying the draw transform.
    pub size: f32,
}

/// Finds `.notdef` draws under `root`, including each referenced placement in paint order.
///
/// Excludes transparent glyphs and descendants of zero-opacity groups. This inspects
/// draw commands before clipping, rasterization, and occlusion by later draws.
///
/// # Errors
///
/// Returns the scene encoding error if the selected root or a subtree node is absent.
pub fn find_missing_glyphs(scene: &Scene, root: NodeId) -> Result<Vec<MissingGlyph>, AuditError> {
    let encoded = scene.encode(root)?;
    let mut missing = Vec::new();
    let mut draw_index = 0;
    // From the first zero-opacity group onward every nested group is also hidden.
    // Tracking that depth avoids multiplying positive opacities down to zero.
    let mut hidden_depth = 0_usize;
    for node in encoded.nodes {
        match node {
            EncodedNode::BeginOpacity(opacity) => {
                if opacity == 0.0 || hidden_depth > 0 {
                    hidden_depth += 1;
                }
            }
            EncodedNode::EndOpacity => hidden_depth = hidden_depth.saturating_sub(1),
            EncodedNode::Draw {
                primitive,
                transform,
                ..
            } => {
                if hidden_depth == 0
                    && let Primitive::Glyph(glyph) = primitive
                    && glyph.glyph_id == 0
                    && glyph.color.to_srgb()[3] > 0.0
                {
                    missing.push(MissingGlyph {
                        draw_index,
                        origin: transform.transform_point(glyph.origin),
                        size: glyph.size,
                    });
                }
                draw_index += 1;
            }
        }
    }
    Ok(missing)
}

/// Requires every nontransparent glyph draw under `root` to have a nonzero glyph ID.
///
/// # Errors
///
/// Returns the scene encoding error or the count of missing glyph instances and the
/// first affected baseline origin in scene logical points.
pub fn assert_no_missing_glyphs(scene: &Scene, root: NodeId) -> Result<(), AuditError> {
    let missing = find_missing_glyphs(scene, root)?;
    if let Some(first) = missing.first() {
        return Err(AuditError::MissingGlyphs {
            count: missing.len(),
            first_origin: first.origin,
        });
    }
    Ok(())
}

#[cfg(test)]
#[path = "glyph_tests.rs"]
mod tests;
