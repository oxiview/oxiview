//! Applies sparse style overrides while preserving unspecified fields.

use crate::validation::valid_color;
use crate::{
    Alignment, BoxShadow, ContentAlignment, Display, Edges, FlexDirection, FlexWrap, GridAutoFlow,
    GridPlacement, LayoutStyle, Length, Overflow, PointerCursor, Position, Style, StyleError,
    TrackSize,
};
use oxiview_base::{Affine, Color, CornerRadii};

/// Built-in state flags for a retained control.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "orthogonal widget interaction state flags"
)]
pub struct InteractionState {
    /// The node participates in the effective hover route.
    pub hovered: bool,
    /// An activation gesture is armed on the node.
    pub pressed: bool,
    /// The node has active keyboard-visible focus.
    pub focused: bool,
    /// The node or an ancestor disables interaction.
    pub disabled: bool,
    /// The control is checked or has a mixed check state.
    pub checked: bool,
    /// The control is selected.
    pub selected: bool,
    /// The control has an invalid value.
    pub invalid: bool,
    /// This node or one of its descendants owns keyboard focus.
    pub focus_within: bool,
    /// The nearest ancestor marked as an interaction group is hovered.
    pub group_hovered: bool,
}

/// A declaration that applies during one built-in interaction state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateVariant {
    /// The control is hovered.
    Hovered,
    /// The control has visible keyboard focus.
    Focused,
    /// The control is pressed.
    Pressed,
    /// The control is disabled.
    Disabled,
    /// The control is checked or has a mixed check state.
    Checked,
    /// The control is selected.
    Selected,
    /// The control has an invalid value.
    Invalid,
    /// This node or one of its descendants owns keyboard focus.
    FocusWithin,
    /// The nearest interaction group ancestor is hovered.
    GroupHovered,
}

impl StateVariant {
    /// State variants in increasing priority within one declaration layer.
    pub const PRIORITY: [Self; 9] = [
        Self::GroupHovered,
        Self::FocusWithin,
        Self::Checked,
        Self::Selected,
        Self::Invalid,
        Self::Hovered,
        Self::Focused,
        Self::Pressed,
        Self::Disabled,
    ];

    /// Whether this variant applies to the combined interaction state.
    pub const fn applies(self, state: InteractionState) -> bool {
        match self {
            Self::Hovered => state.hovered,
            Self::Focused => state.focused,
            Self::Pressed => state.pressed,
            Self::Disabled => state.disabled,
            Self::Checked => state.checked,
            Self::Selected => state.selected,
            Self::Invalid => state.invalid,
            Self::FocusWithin => state.focus_within,
            Self::GroupHovered => state.group_hovered,
        }
    }
}

/// A node-local paint indicator independent of its layout border.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FocusRing {
    /// Solid stroke color.
    pub color: Color,
    /// Inset stroke width in logical units. Zero suppresses the stroke.
    pub width: f64,
}

macro_rules! layout_patch {
    ($( $(#[$docs:meta])* $field:ident: $kind:ty ),+ $(,)?) => {
        /// Sparse layout declarations. `None` leaves a property unspecified.
        #[derive(Clone, Debug, Default, PartialEq)]
        #[must_use]
        pub struct LayoutPatch {
            $( $(#[$docs])* pub $field: Option<$kind>, )+
        }

        impl LayoutPatch {
            fn overlay(&mut self, later: Self) {
                $(if later.$field.is_some() { self.$field = later.$field; })+
            }

            fn apply_to(&self, style: &mut LayoutStyle) {
                $(if let Some(value) = &self.$field { style.$field = value.clone(); })+
            }
        }

        impl From<LayoutStyle> for LayoutPatch {
            fn from(style: LayoutStyle) -> Self {
                Self { $( $field: Some(style.$field), )+ }
            }
        }
    };
}

layout_patch! {
    /// Layout family.
    display: Display,
    /// Positioning mode.
    position: Position,
    /// Preferred border-box width.
    width: Length,
    /// Preferred border-box height.
    height: Length,
    /// Minimum border-box width.
    min_width: Length,
    /// Minimum border-box height.
    min_height: Length,
    /// Maximum border-box width.
    max_width: Length,
    /// Maximum border-box height.
    max_height: Length,
    /// Optional width-to-height ratio. `Some(None)` clears an earlier ratio.
    aspect_ratio: Option<f64>,
    /// Offsets for positioned nodes.
    inset: Edges<Length>,
    /// Outside spacing.
    margin: Edges<Length>,
    /// Nonnegative interior spacing.
    padding: Edges<Length>,
    /// Nonnegative widths of the four border-box edges in logical points.
    border_width: Edges<f64>,
    /// Flex main-axis direction.
    flex_direction: FlexDirection,
    /// Flex wrapping policy.
    flex_wrap: FlexWrap,
    /// Nonnegative flex growth factor.
    flex_grow: f64,
    /// Nonnegative flex shrink factor.
    flex_shrink: f64,
    /// Initial flex main size.
    flex_basis: Length,
    /// Nonnegative row gap.
    row_gap: Length,
    /// Nonnegative column gap.
    column_gap: Length,
    /// Default cross-axis or grid block alignment.
    align_items: Alignment,
    /// Per-item cross-axis or grid block alignment.
    align_self: Option<Alignment>,
    /// Default grid inline alignment.
    justify_items: Alignment,
    /// Per-item grid inline alignment.
    justify_self: Option<Alignment>,
    /// Main-axis or grid inline track distribution.
    justify_content: ContentAlignment,
    /// Flex line or grid block track distribution.
    align_content: ContentAlignment,
    /// Explicit grid columns.
    grid_template_columns: Vec<TrackSize>,
    /// Explicit grid rows.
    grid_template_rows: Vec<TrackSize>,
    /// Implicit grid column sizing pattern.
    grid_auto_columns: Vec<TrackSize>,
    /// Implicit grid row sizing pattern.
    grid_auto_rows: Vec<TrackSize>,
    /// Sequential grid auto-placement direction.
    grid_auto_flow: GridAutoFlow,
    /// Horizontal starting grid line or span.
    grid_column_start: GridPlacement,
    /// Horizontal ending grid line or span.
    grid_column_end: GridPlacement,
    /// Vertical starting grid line or span.
    grid_row_start: GridPlacement,
    /// Vertical ending grid line or span.
    grid_row_end: GridPlacement,
}

impl LayoutPatch {
    /// Starts a patch with every layout property unspecified.
    pub fn new() -> Self {
        Self::default()
    }

    /// Lays out a flex row with the given logical length between columns.
    pub fn row(column_gap: Length) -> Self {
        Self {
            display: Some(Display::Flex),
            flex_direction: Some(FlexDirection::Row),
            column_gap: Some(column_gap),
            ..Self::new()
        }
    }

    /// Lays out a flex column with the given logical length between rows.
    pub fn column(row_gap: Length) -> Self {
        Self {
            display: Some(Display::Flex),
            flex_direction: Some(FlexDirection::Column),
            row_gap: Some(row_gap),
            ..Self::new()
        }
    }

    /// Grows into free flex space from a zero-point basis and minimum size.
    pub fn fill() -> Self {
        let zero = Length::Points(0.0);
        Self {
            flex_grow: Some(1.0),
            flex_basis: Some(zero),
            min_width: Some(zero),
            min_height: Some(zero),
            ..Self::new()
        }
    }

    /// Prevents the flex item from shrinking below its flex basis.
    pub fn fixed() -> Self {
        Self {
            flex_shrink: Some(0.0),
            ..Self::new()
        }
    }

    /// Sets the preferred border-box width and height in logical lengths.
    pub fn size(self, width: Length, height: Length) -> Self {
        self.width(width).height(height)
    }

    /// Sets the preferred border-box width in logical points, a fraction, or auto.
    pub fn width(mut self, width: Length) -> Self {
        self.width = Some(width);
        self
    }

    /// Sets the preferred border-box height in logical points, a fraction, or auto.
    pub fn height(mut self, height: Length) -> Self {
        self.height = Some(height);
        self
    }

    /// Sets the nonnegative lengths between the content and the inner border edges.
    pub fn padding(mut self, edges: Edges<Length>) -> Self {
        self.padding = Some(edges);
        self
    }

    /// Sets the lengths outside each edge of the border box.
    pub fn margin(mut self, edges: Edges<Length>) -> Self {
        self.margin = Some(edges);
        self
    }

    /// Sets the nonnegative widths of the four borders in logical points.
    pub fn border_width(mut self, edges: Edges<f64>) -> Self {
        self.border_width = Some(edges);
        self
    }

    /// Sets the default cross-axis or grid block alignment for items.
    pub fn align_items(mut self, alignment: Alignment) -> Self {
        self.align_items = Some(alignment);
        self
    }

    /// Sets the main-axis or grid inline distribution of items.
    pub fn justify_content(mut self, alignment: ContentAlignment) -> Self {
        self.justify_content = Some(alignment);
        self
    }
}

/// Sparse, typed local declarations. Explicit defaults are ordinary values.
#[derive(Clone, Debug, Default, PartialEq)]
#[must_use]
pub struct StylePatch {
    /// Layout declarations.
    pub layout: LayoutPatch,
    /// Solid background color.
    pub background: Option<Color>,
    /// Rounded background gradient. `Some(None)` clears an earlier gradient.
    pub background_gradient: Option<Option<crate::BackgroundGradient>>,
    /// Front-to-back shadow stack. An explicit empty stack clears an earlier declaration.
    pub box_shadow: Option<Vec<BoxShadow>>,
    /// Solid border color.
    pub border_color: Option<Color>,
    /// Rounded border gradient. `Some(None)` clears an earlier gradient.
    pub border_gradient: Option<Option<crate::BackgroundGradient>>,
    /// Circular corner radii.
    pub border_radii: Option<CornerRadii>,
    /// Local affine applied after uniform scaling, about the transform origin.
    pub transform: Option<Affine>,
    /// Anchor within the logical border box.
    pub transform_origin: Option<crate::TransformOrigin>,
    /// Nonnegative unitless uniform scale about the transform origin.
    pub scale: Option<f64>,
    /// Gaussian standard deviation for the entire subtree, in node-local logical points.
    pub blur: Option<f64>,
    /// Gaussian standard deviation for the backdrop inside the rounded border box, in logical points.
    pub backdrop_blur: Option<f64>,
    /// Optional sampling policy for the local backdrop.
    pub backdrop_quality: Option<oxiview_base::BlurQuality>,
    /// How the flattened node and its descendants blend with their backdrop.
    pub blend_mode: Option<crate::BlendMode>,
    /// Group opacity between zero and one.
    pub opacity: Option<f64>,
    /// Stacking level. `Some(None)` restores automatic stacking.
    pub z_index: Option<Option<i32>>,
    /// Overflow clipping behavior.
    pub overflow: Option<Overflow>,
    /// Whether this node participates in geometric hit selection.
    pub hit_test: Option<bool>,
    /// Pointer shape override. `Some(None)` restores automatic cursor resolution.
    pub cursor: Option<Option<PointerCursor>>,
    /// Explicit opt-in to hover updates under a stationary pointer.
    pub stationary_hover_updates: Option<bool>,
    /// Optional independent focus ring paint.
    pub focus_ring: Option<FocusRing>,
    /// Logical paragraph font size for a text node.
    pub text_size: Option<f64>,
    /// Paragraph foreground color for a text node.
    pub text_color: Option<Color>,
}

impl StylePatch {
    /// Starts a sparse style patch with the given layout declarations.
    pub fn layout(layout: LayoutPatch) -> Self {
        Self {
            layout,
            ..Self::default()
        }
    }

    /// Sets the solid background color in straight sRGB.
    pub fn with_background(mut self, color: Color) -> Self {
        self.background = Some(color);
        self
    }

    /// Sets the solid border color in straight sRGB.
    pub fn with_border_color(mut self, color: Color) -> Self {
        self.border_color = Some(color);
        self
    }

    /// Sets the border gradient painted along the rounded border box.
    pub fn with_border_gradient(mut self, gradient: crate::BackgroundGradient) -> Self {
        self.border_gradient = Some(Some(gradient));
        self
    }

    /// Sets the circular corner radii of the border box in logical points.
    pub fn with_radii(mut self, radii: CornerRadii) -> Self {
        self.border_radii = Some(radii);
        self
    }

    /// Sets group opacity as a unitless fraction from zero to one.
    pub fn with_opacity(mut self, alpha: f64) -> Self {
        self.opacity = Some(alpha);
        self
    }

    /// Excludes this node from geometric hit selection.
    pub fn inert(mut self) -> Self {
        self.hit_test = Some(false);
        self
    }

    /// Layers later declarations over these declarations by property.
    pub fn overlay(&mut self, later: Self) {
        self.layout.overlay(later.layout);
        self.background = later.background.or(self.background);
        if later.background_gradient.is_some() {
            self.background_gradient = later.background_gradient;
        }
        if later.box_shadow.is_some() {
            self.box_shadow = later.box_shadow;
        }
        self.border_color = later.border_color.or(self.border_color);
        if later.border_gradient.is_some() {
            self.border_gradient = later.border_gradient;
        }
        self.border_radii = later.border_radii.or(self.border_radii);
        self.transform = later.transform.or(self.transform);
        self.transform_origin = later.transform_origin.or(self.transform_origin);
        self.scale = later.scale.or(self.scale);
        self.blur = later.blur.or(self.blur);
        self.backdrop_blur = later.backdrop_blur.or(self.backdrop_blur);
        self.backdrop_quality = later.backdrop_quality.or(self.backdrop_quality);
        self.blend_mode = later.blend_mode.or(self.blend_mode);
        self.opacity = later.opacity.or(self.opacity);
        self.z_index = later.z_index.or(self.z_index);
        self.overflow = later.overflow.or(self.overflow);
        self.hit_test = later.hit_test.or(self.hit_test);
        self.cursor = later.cursor.or(self.cursor);
        self.stationary_hover_updates = later
            .stationary_hover_updates
            .or(self.stationary_hover_updates);
        self.focus_ring = later.focus_ring.or(self.focus_ring);
        self.text_size = later.text_size.or(self.text_size);
        self.text_color = later.text_color.or(self.text_color);
    }

    /// Applies declarations represented by [`Style`] to an existing style.
    pub fn apply_to(&self, style: &mut Style) {
        self.layout.apply_to(&mut style.layout);
        style.background = self.background.unwrap_or(style.background);
        if let Some(gradient) = &self.background_gradient {
            style.background_gradient.clone_from(gradient);
        }
        if let Some(shadows) = &self.box_shadow {
            style.box_shadow.clone_from(shadows);
        }
        style.border_color = self.border_color.unwrap_or(style.border_color);
        if let Some(gradient) = &self.border_gradient {
            style.border_gradient.clone_from(gradient);
        }
        style.border_radii = self.border_radii.unwrap_or(style.border_radii);
        style.transform = self.transform.unwrap_or(style.transform);
        style.transform_origin = self.transform_origin.unwrap_or(style.transform_origin);
        style.scale = self.scale.unwrap_or(style.scale);
        style.blur = self.blur.unwrap_or(style.blur);
        style.backdrop_blur = self.backdrop_blur.unwrap_or(style.backdrop_blur);
        style.backdrop_quality = self.backdrop_quality.unwrap_or(style.backdrop_quality);
        style.blend_mode = self.blend_mode.unwrap_or(style.blend_mode);
        style.opacity = self.opacity.unwrap_or(style.opacity);
        style.z_index = self.z_index.unwrap_or(style.z_index);
        style.overflow = self.overflow.unwrap_or(style.overflow);
        style.hit_test = self.hit_test.unwrap_or(style.hit_test);
        style.cursor = self.cursor.unwrap_or(style.cursor);
        style.stationary_hover_updates = self
            .stationary_hover_updates
            .unwrap_or(style.stationary_hover_updates);
    }

    /// Checks every specified property against its typed domain.
    ///
    /// # Errors
    /// Returns an error when a specified override has an invalid value.
    pub fn validate(&self) -> Result<(), StyleError> {
        let mut style = Style::default();
        self.apply_to(&mut style);
        style.validate()?;
        if let Some(ring) = self.focus_ring {
            if !valid_number(ring.width) {
                return Err(StyleError {
                    property: "focus_ring.width",
                });
            }
            if !valid_color(ring.color) {
                return Err(StyleError {
                    property: "focus_ring.color",
                });
            }
        }
        if self.text_size.is_some_and(|value| !valid_font_size(value)) {
            return Err(StyleError {
                property: "text_size",
            });
        }
        if self.text_color.is_some_and(|value| !valid_color(value)) {
            return Err(StyleError {
                property: "text_color",
            });
        }
        Ok(())
    }
}

pub(super) fn valid_number(value: f64) -> bool {
    value.is_finite() && (0.0..=f64::from(f32::MAX)).contains(&value)
}

pub(super) fn valid_font_size(value: f64) -> bool {
    value as f32 > 0.0 && value <= 1024.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn border_width_patch_checks_each_edge_and_can_clear_all_four() {
        let widths = Edges {
            left: 1.0,
            right: 2.0,
            top: 3.0,
            bottom: 4.0,
        };
        let mut style = Style::default();
        let mut patch = StylePatch::default();
        patch.layout.border_width = Some(widths);
        patch.overlay(StylePatch::default());
        patch.apply_to(&mut style);
        assert_eq!(style.layout.border_width, widths);
        for invalid in [
            Edges {
                left: -1.0,
                ..widths
            },
            Edges {
                right: f64::NAN,
                ..widths
            },
            Edges {
                top: f64::INFINITY,
                ..widths
            },
            Edges {
                bottom: f64::NEG_INFINITY,
                ..widths
            },
        ] {
            patch.layout.border_width = Some(invalid);
            assert_eq!(
                patch.validate(),
                Err(StyleError {
                    property: "border_width"
                })
            );
        }
        patch.layout.border_width = Some(Edges::all(0.0));
        assert_eq!(patch.validate(), Ok(()));
        patch.apply_to(&mut style);
        assert_eq!(style.layout.border_width, Edges::all(0.0));
    }

    #[test]
    fn transform_patch_preserves_unspecified_values_and_applies_explicit_identity() {
        let mut style = Style::default();
        assert_eq!(style.transform, Affine::IDENTITY);

        let transform = Affine::new([1.0, 0.0, 0.0, 1.0, -4.0, 8.0]);
        let mut patch = StylePatch {
            transform: Some(transform),
            ..StylePatch::default()
        };
        patch.overlay(StylePatch::default());
        patch.apply_to(&mut style);
        assert_eq!(style.transform, transform);

        StylePatch::default().apply_to(&mut style);
        assert_eq!(style.transform, transform);

        patch.overlay(StylePatch {
            transform: Some(Affine::IDENTITY),
            ..StylePatch::default()
        });
        patch.apply_to(&mut style);
        assert_eq!(style.transform, Affine::IDENTITY);
    }
}
