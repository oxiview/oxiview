//! Diagnoses glyph coverage in draw commands and foreground contrast in rendered controls.

mod contrast;
mod glyph;
mod region;

pub use contrast::{apca_contrast_lc, wcag_contrast_ratio};
pub use glyph::{MissingGlyph, assert_no_missing_glyphs, find_missing_glyphs};
pub use region::{AuditImage, RegionContrast, assert_region_min_contrast, sample_region_contrast};

use oxiview_base::{Point, Rect};

/// A scene or pixel quality gate could not run, or its measured result failed the assertion.
#[derive(Debug, thiserror::Error)]
pub enum AuditError {
    /// The requested subtree could not be encoded.
    #[error("Could not encode scene for glyph audit: {0}")]
    Scene(#[from] oxiview_scene::Error),
    /// At least one visible glyph draw references the font's missing-glyph ID.
    #[error("{count} missing glyph(s), first at ({x}, {y})", x = .first_origin.x(), y = .first_origin.y())]
    MissingGlyphs {
        /// Number of missing glyph draws in the encoded subtree.
        count: usize,
        /// First missing glyph's baseline origin in scene coordinates.
        first_origin: Point,
    },
    /// Bounds must describe a finite, nonempty rectangle contained within the image.
    #[error("Invalid contrast sample bounds in physical pixels: {bounds:?}")]
    InvalidBounds {
        /// Requested image-local rectangle in physical pixels.
        bounds: Rect,
    },
    /// A WCAG contrast threshold must be finite and within the inclusive range 1 to 21.
    #[error("Invalid minimum WCAG contrast ratio {min_ratio}, expected 1 through 21")]
    InvalidMinRatio {
        /// Requested dimensionless foreground-to-background ratio.
        min_ratio: f64,
    },
    /// No pixel in the sample reached the requested foreground-to-background ratio.
    #[error("Maximum region contrast {max_ratio}:1 falls below the required {min_ratio}:1")]
    InsufficientContrast {
        /// Requested WCAG contrast ratio.
        min_ratio: f64,
        /// Highest WCAG contrast ratio measured against the sampled background.
        max_ratio: f64,
    },
}
