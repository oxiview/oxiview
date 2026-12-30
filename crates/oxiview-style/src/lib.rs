//! Typed UI properties for the styling port. Values remain framework-owned.

mod gradient;
pub mod linear;
pub mod motion;
mod patch;
mod theme;
mod types;
pub use gradient::BackgroundGradient::Linear as LinearGradient;
pub use gradient::{BackgroundGradient, GradientStop};
use oxiview_base::{Affine, Color, CornerRadii};
pub use oxiview_base::{BlurQuality, PointerCursor};
pub use patch::{FocusRing, InteractionState, LayoutPatch, StateVariant, StylePatch};
pub use theme::{AppearanceMode, Theme, ThemeEnvironment, ThemeError, ThemeStyle};
pub use types::*;

/// Whether children may paint and hit outside the padding box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Overflow {
    /// Descendants may extend beyond this node.
    #[default]
    Visible,
    /// Clip descendants to the rounded padding box.
    Clip,
}

/// How a composited subtree blends with its backdrop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BlendMode {
    /// Ordinary source-over compositing.
    #[default]
    Normal,
    /// Multiply the source and backdrop color channels.
    Multiply,
    /// Multiply the complements of the source and backdrop channels and invert the result.
    Screen,
    /// Multiply or screen according to each backdrop channel's brightness.
    Overlay,
    /// Select the darker value in each channel.
    Darken,
    /// Select the lighter value in each channel.
    Lighten,
    /// Add premultiplied source and backdrop channels, including alpha, up to saturation.
    PlusLighter,
}

/// Shadow in node-local logical points and straight sRGB.
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct BoxShadow {
    /// Straight-sRGB shadow color. Zero alpha suppresses painting.
    pub color: Color,
    /// Horizontal offset in logical points.
    pub offset_x: f64,
    /// Vertical offset in logical points.
    pub offset_y: f64,
    /// Nonnegative blur radius in logical points.
    pub blur: f64,
    /// Signed spread distance in logical points.
    pub spread: f64,
    /// Paint inside the rounded padding box instead of behind the border box.
    pub inset: bool,
}

impl BoxShadow {
    /// Creates a sharp outer shadow with zero offset and spread.
    pub const fn new(color: Color) -> Self {
        Self {
            color,
            offset_x: 0.0,
            offset_y: 0.0,
            blur: 0.0,
            spread: 0.0,
            inset: false,
        }
    }
}

/// Typed style for one retained UI node.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct Style {
    /// Layout-related properties.
    pub layout: LayoutStyle,
    /// Solid background, including alpha.
    pub background: Color,
    /// Optional gradient drawn over the solid background in the same rounded border box.
    pub background_gradient: Option<BackgroundGradient>,
    /// Node-local shadows, front to back within each outer or inset stack.
    pub box_shadow: Vec<BoxShadow>,
    /// Straight-sRGB border color, including alpha.
    pub border_color: Color,
    /// Optional gradient painted along the border instead of `border_color`.
    pub border_gradient: Option<BackgroundGradient>,
    /// Circular corner radii in clockwise order.
    pub border_radii: CornerRadii,
    /// Local affine applied after uniform scaling, about `transform_origin`.
    pub transform: Affine,
    /// Anchor for scaling and affine transforms within the logical border box.
    pub transform_origin: TransformOrigin,
    /// Nonnegative unitless uniform scale about `transform_origin`.
    pub scale: f64,
    /// Gaussian standard deviation for the entire subtree, in node-local logical points.
    pub blur: f64,
    /// Gaussian standard deviation for the backdrop inside the rounded border box, in logical points.
    pub backdrop_blur: f64,
    /// Sampling policy for the local backdrop. Independent of subtree blur.
    pub backdrop_quality: BlurQuality,
    /// How the flattened node and its descendants blend with their backdrop.
    pub blend_mode: BlendMode,
    /// Group opacity between zero and one.
    pub opacity: f64,
    /// Optional stacking level; none is auto.
    pub z_index: Option<i32>,
    /// Overflow clipping behavior.
    pub overflow: Overflow,
    /// Whether this node participates in geometric hit selection.
    pub hit_test: bool,
    /// Explicit pointer shape. `None` resolves from this node's interaction or its ancestors.
    /// `Some(PointerCursor::Default)` selects the arrow even when an ancestor requests a hand.
    pub cursor: Option<PointerCursor>,
    /// Explicit opt-in to hover updates under a stationary pointer.
    pub stationary_hover_updates: bool,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            layout: LayoutStyle::default(),
            background: Color::from_rgba8(0, 0, 0, 0),
            background_gradient: None,
            box_shadow: Vec::new(),
            border_color: Color::from_rgba8(0, 0, 0, 255),
            border_gradient: None,
            border_radii: CornerRadii::default(),
            transform: Affine::IDENTITY,
            transform_origin: TransformOrigin::TOP_LEFT,
            scale: 1.0,
            blur: 0.0,
            backdrop_blur: 0.0,
            backdrop_quality: BlurQuality::Exact,
            blend_mode: BlendMode::Normal,
            opacity: 1.0,
            z_index: None,
            overflow: Overflow::Visible,
            hit_test: true,
            cursor: None,
            stationary_hover_updates: false,
        }
    }
}

mod validation;
pub use validation::StyleError;
