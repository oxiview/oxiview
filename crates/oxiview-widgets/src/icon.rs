//! Font-independent, stroked icons in a square logical-point view box.

mod names;
#[cfg(test)]
mod tests;

pub use names::IconName;

use crate::{glyph::adaptive_ink, theme::ensure_theme};
use oxiview_base::{BezierPath, Color, PathCommand, Point};
use oxiview_core::{NodeSemantics, SemanticRole, UiError, View, component, node};
use oxiview_scene::{Brush, Primitive, StrokeStyle};
use oxiview_style::{
    LayoutPatch, Length, Overflow, StylePatch,
    linear::{LinearMetrics, LinearPalette},
};

/// A Linear Precision stroke color that follows the effective window appearance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IconTone {
    /// Primary foreground.
    Primary,
    /// Secondary foreground, the default for supporting iconography.
    #[default]
    Secondary,
    /// Muted foreground.
    Muted,
    /// Accent foreground.
    Accent,
    /// Error indicator.
    Error,
    /// Warning indicator.
    Warning,
    /// Foreground on an accent surface.
    OnAccent,
}

impl IconTone {
    fn resolve(self, palette: LinearPalette) -> Color {
        match self {
            Self::Primary => palette.text_primary,
            Self::Secondary => palette.text_secondary,
            Self::Muted => palette.text_muted,
            Self::Accent => palette.accent,
            Self::Error => palette.error,
            Self::Warning => palette.warning_border,
            Self::OnAccent => palette.on_accent,
        }
    }
}

#[derive(Clone, Debug)]
enum Artwork {
    Builtin(IconName),
    Custom(BezierPath),
}

#[derive(Clone, Copy, Debug)]
enum Ink {
    Tone(IconTone),
    Color(Color),
}

/// A passive vector icon with round caps and joins. The default size is 16 logical points.
///
/// ```
/// use oxiview_widgets::{Icon, IconName, IconTone};
///
/// let warning = Icon::new(IconName::AlertTriangle)
///     .size(20.)
///     .tone(IconTone::Warning)
///     .label("Unsaved changes")
///     .view();
/// ```
#[derive(Clone, Debug)]
#[must_use]
pub struct Icon {
    artwork: Artwork,
    size: f64,
    stroke_width: f64,
    ink: Ink,
    label: Option<String>,
}

impl Icon {
    /// Selects a built-in Linear Precision icon.
    pub fn new(name: IconName) -> Self {
        Self::with_artwork(Artwork::Builtin(name))
    }

    /// Parses SVG path data in a square local view box from `(0, 0)` to
    /// `(view_box_size, view_box_size)`. The view box scales to the icon's logical size.
    ///
    /// # Errors
    /// Returns a view error for malformed data, a nonpositive or non-finite view box,
    /// or coordinates that cannot be represented in the normalized box.
    pub fn from_svg_path(view_box_size: f64, svg_path: &str) -> Result<Self, UiError> {
        if !view_box_size.is_finite() || view_box_size <= 0. {
            return Err(UiError::View(
                "icon view box must be finite and positive".into(),
            ));
        }
        let path = BezierPath::from_svg_path(svg_path).map_err(path_error)?;
        let normalized = normalize(path, view_box_size)?;
        Ok(Self::with_artwork(Artwork::Custom(normalized)))
    }

    fn with_artwork(artwork: Artwork) -> Self {
        Self {
            artwork,
            size: LinearMetrics::ICON_MD,
            stroke_width: LinearMetrics::ICON_STROKE,
            ink: Ink::Tone(IconTone::default()),
            label: None,
        }
    }

    /// Sets the square's side in logical points. Invalid lengths retain the current size.
    pub fn size(mut self, points: f64) -> Self {
        if (0.0..=f64::from(f32::MAX)).contains(&points) {
            self.size = points;
        }
        self
    }

    /// Sets the stroke in logical points at the displayed size (default 1.5).
    /// Invalid widths retain the current stroke width.
    pub fn stroke_width(mut self, points: f64) -> Self {
        if (0.0..=f64::from(f32::MAX)).contains(&points) {
            self.stroke_width = points;
        }
        self
    }

    /// Uses an explicit straight-alpha color in both appearances.
    pub fn color(mut self, color: Color) -> Self {
        self.ink = Ink::Color(color);
        self
    }

    /// Uses a semantic palette role in the current window appearance.
    pub fn tone(mut self, tone: IconTone) -> Self {
        self.ink = Ink::Tone(tone);
        self
    }

    /// Exposes the icon as an accessible image. An empty label makes it decorative.
    pub fn label(mut self, accessible_label: impl Into<String>) -> Self {
        let label = accessible_label.into();
        self.label = (!label.trim().is_empty()).then_some(label);
        self
    }

    /// Creates a retained view that leaves pointer input to its enclosing control.
    pub fn view(&self) -> View {
        let mut view = node().style_patch(square(self.size));
        if let Some(label) = &self.label {
            view = view.semantics(NodeSemantics::new(SemanticRole::Image, label.clone()));
        }
        if self.size as f32 == 0. || self.stroke_width == 0. {
            return view;
        }
        let artwork = self.artwork.clone();
        let ink = self.ink;
        let scale = self.size / LinearMetrics::ICON_MD;
        let width = self.stroke_width / scale;
        view.child(component(move || {
            let path = match artwork {
                Artwork::Builtin(name) => name.path().map_err(path_error)?,
                Artwork::Custom(path) => path,
            };
            let stroke = |color| {
                vec![Primitive::StrokePath(
                    path.clone(),
                    StrokeStyle::round(width),
                    Brush::Solid(color),
                )]
            };
            // The shared appearance layers clip a 16-point box. Scale the clip and
            // its centerline together, compensating the stroke to preserve its weight.
            let ink = match ink {
                Ink::Tone(tone) => ensure_theme(adaptive_ink(
                    stroke(tone.resolve(LinearPalette::light())),
                    stroke(tone.resolve(LinearPalette::dark())),
                )),
                Ink::Color(color) => node().content(stroke(color)),
            };
            Ok(ink.style_patch(StylePatch {
                scale: Some(scale),
                ..square(LinearMetrics::ICON_MD)
            }))
        }))
    }
}

/// Creates a decorative built-in icon with the default size and tone.
pub fn icon(name: IconName) -> View {
    Icon::new(name).view()
}

fn square(size: f64) -> StylePatch {
    StylePatch {
        hit_test: Some(false),
        overflow: Some(Overflow::Clip),
        layout: LayoutPatch {
            width: Some(Length::Points(size)),
            height: Some(Length::Points(size)),
            flex_shrink: Some(0.),
            ..Default::default()
        },
        ..Default::default()
    }
}

fn normalize(path: BezierPath, view_box_size: f64) -> Result<BezierPath, UiError> {
    if view_box_size == LinearMetrics::ICON_MD {
        return Ok(path);
    }
    let coord = |value: f64| value / view_box_size * LinearMetrics::ICON_MD;
    let point = |p: Point| Point::new(coord(p.x()), coord(p.y()));
    let commands = path.commands().iter().map(|command| match *command {
        PathCommand::MoveTo(p) => PathCommand::MoveTo(point(p)),
        PathCommand::LineTo(p) => PathCommand::LineTo(point(p)),
        PathCommand::QuadTo(a, b) => PathCommand::QuadTo(point(a), point(b)),
        PathCommand::CubicTo(a, b, c) => PathCommand::CubicTo(point(a), point(b), point(c)),
        PathCommand::Close => PathCommand::Close,
    });
    BezierPath::new(commands.collect()).map_err(path_error)
}

fn path_error(error: oxiview_base::Error) -> UiError {
    UiError::View(error.to_string())
}
