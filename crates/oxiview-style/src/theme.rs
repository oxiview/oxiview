//! Resolves compiled theme rules into owned styles from explicit widget and appearance inputs.

use crate::{
    BackgroundGradient, BlendMode, BoxShadow, Edges, FocusRing, InteractionState, Length,
    PointerCursor, StateVariant, Style, motion::MotionSpec,
};
use oxiview_base::{Color, CornerRadii, Point};
use std::collections::BTreeMap;

mod file;

/// The application's choice of palette for a window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AppearanceMode {
    /// Follow the system appearance. An unavailable system appearance uses light.
    #[default]
    System,
    /// Always use the light palette.
    Light,
    /// Always use the dark palette.
    Dark,
}

/// Effective window preferences used when evaluating theme rules.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ThemeEnvironment {
    /// Whether the active palette is dark.
    pub dark: bool,
    /// Whether the system requests increased contrast.
    pub increased_contrast: bool,
    /// System accent, if the backend supports it.
    pub accent_color: Option<Color>,
}

/// An invalid theme document. The key is the path of the offending declaration.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{key}: {message}")]
pub struct ThemeError {
    key: String,
    message: String,
}

impl ThemeError {
    /// Dotted key associated with the error, or `theme` for a document syntax error.
    pub fn key(&self) -> &str {
        &self.key
    }

    fn new(key: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            message: message.into(),
        }
    }
}

/// Resolved declarations offered by the matching theme rules.
#[derive(Clone, Debug, Default, PartialEq)]
#[must_use]
pub struct ThemeStyle {
    /// Motion for entering the resolved state. `Some(Some(spec))` selects a curve,
    /// `Some(None)` settles immediately, and `None` inherits the lower-priority
    /// transition or framework default. Reduce Motion settles every state immediately.
    pub transition: Option<Option<MotionSpec>>,
    /// Solid background color.
    pub background: Option<Color>,
    /// Gradient over the background. `Some(None)` clears a lower-priority gradient.
    pub background_gradient: Option<Option<BackgroundGradient>>,
    /// Front-to-back shadow stack. An explicit empty stack clears lower-priority shadows.
    pub box_shadow: Option<Vec<BoxShadow>>,
    /// Solid border color.
    pub border_color: Option<Color>,
    /// Gradient painted along the border. `Some(None)` clears a lower-priority gradient.
    pub border_gradient: Option<Option<BackgroundGradient>>,
    /// Width of each border-box edge in logical points.
    pub border_width: Option<Edges<f64>>,
    /// Circular corner radii.
    pub border_radii: Option<CornerRadii>,
    /// Interior spacing.
    pub padding: Option<Edges<Length>>,
    /// Unitless uniform scale about the node's transform origin.
    pub scale: Option<f64>,
    /// Gaussian standard deviation for the entire subtree, in node-local logical points.
    pub blur: Option<f64>,
    /// Gaussian standard deviation for the backdrop inside the rounded border box, in logical points.
    pub backdrop_blur: Option<f64>,
    /// How the flattened node and its descendants blend with their backdrop.
    pub blend_mode: Option<BlendMode>,
    /// Group opacity between zero and one.
    pub opacity: Option<f64>,
    /// Pointer shape override. `Some(None)` restores automatic cursor resolution.
    pub cursor: Option<Option<PointerCursor>>,
    /// Optional independent focus ring paint.
    pub focus_ring: Option<FocusRing>,
    /// The winning ring declaration explicitly selects `focus_within` and
    /// can paint while a descendant owns keyboard focus.
    pub focus_ring_on_focus_within: bool,
    /// Logical paragraph font size.
    pub text_size: Option<f64>,
    /// OpenType paragraph weight from 1 through 1000.
    pub text_weight: Option<u16>,
    /// Paragraph foreground color.
    pub text_color: Option<Color>,
}

impl ThemeStyle {
    /// Layers later declarations over these declarations by property.
    pub fn overlay(&mut self, later: Self) {
        self.transition = later.transition.or(self.transition);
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
        self.border_width = later.border_width.or(self.border_width);
        self.border_radii = later.border_radii.or(self.border_radii);
        self.padding = later.padding.or(self.padding);
        self.scale = later.scale.or(self.scale);
        self.blur = later.blur.or(self.blur);
        self.backdrop_blur = later.backdrop_blur.or(self.backdrop_blur);
        self.blend_mode = later.blend_mode.or(self.blend_mode);
        self.opacity = later.opacity.or(self.opacity);
        self.cursor = later.cursor.or(self.cursor);
        if later.focus_ring.is_some() {
            self.focus_ring = later.focus_ring;
            self.focus_ring_on_focus_within = later.focus_ring_on_focus_within;
        }
        self.text_size = later.text_size.or(self.text_size);
        self.text_weight = later.text_weight.or(self.text_weight);
        self.text_color = later.text_color.or(self.text_color);
    }

    /// Applies the declarations represented by [`Style`] as defaults for a node.
    pub fn apply_to(&self, style: &mut Style) {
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
        style.layout.border_width = self.border_width.unwrap_or(style.layout.border_width);
        style.border_radii = self.border_radii.unwrap_or(style.border_radii);
        style.layout.padding = self.padding.unwrap_or(style.layout.padding);
        style.blur = self.blur.unwrap_or(style.blur);
        style.backdrop_blur = self.backdrop_blur.unwrap_or(style.backdrop_blur);
        style.blend_mode = self.blend_mode.unwrap_or(style.blend_mode);
        style.opacity = self.opacity.unwrap_or(style.opacity);
        style.cursor = self.cursor.unwrap_or(style.cursor);
        style.scale = self.scale.unwrap_or(style.scale);
    }
}

/// A validated versioned theme containing typed tokens and widget-type rules.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Theme {
    linear: bool,
    dark: Tokens,
    high_contrast: Tokens,
    rules: BTreeMap<String, WidgetRules>,
}

impl Theme {
    /// Parses an entire version 1 theme and validates token references and rule values.
    ///
    /// Set `palette = "linear"` to preload the official color tokens. A base
    /// color declaration replaces its seed in both appearances unless a dark
    /// or high-contrast declaration supplies a more specific value.
    ///
    /// Role and state rules can declare `transition = "none"`, a timed transition
    /// such as `{ duration_ms = 120, easing = "ease-out" }`, or a spring with
    /// `{ response_ms = 220, damping_ratio = 0.82 }`. Easing accepts `linear`,
    /// `ease-in`, `ease-out`, `ease-in-out` or the four unitless cubic Bézier
    /// coordinates `[x1, y1, x2, y2]`. Response is the undamped oscillation period
    /// in milliseconds. The preset `{ spring = "snappy" }` uses the spring values
    /// shown here. The destination state supplies the transition.
    ///
    /// ```
    /// use oxiview_style::{InteractionState, Theme, ThemeEnvironment};
    ///
    /// let theme = Theme::from_toml(r##"
    /// version = 1
    /// [tokens.colors]
    /// surface = "#cbd4f1"
    /// [rules.button]
    /// background = "@surface"
    /// "##)?;
    /// let style = theme.resolve("button", InteractionState::default(), ThemeEnvironment::default());
    /// assert!(style.background.is_some());
    /// # Ok::<(), oxiview_style::ThemeError>(())
    /// ```
    ///
    /// # Errors
    /// Returns an error for invalid TOML, an unsupported theme version, or invalid tokens,
    /// references, or rules.
    pub fn from_toml(source: &str) -> Result<Self, ThemeError> {
        file::parse(source, false)
    }

    /// Parses a version 1 theme with the Linear Precision color tokens preloaded.
    ///
    /// # Errors
    /// Returns an error for invalid TOML, an unsupported theme version, or invalid tokens,
    /// references, or rules.
    pub fn from_linear_toml(source: &str) -> Result<Self, ThemeError> {
        file::parse(source, true)
    }

    /// Tests whether a widget type is valid in a theme rule.
    /// Runtime rule keys can contain ASCII letters, digits, underscores, and hyphens.
    /// Literal roles in markup use lowercase letters, digits, and interior hyphens.
    pub fn is_valid_widget_type(widget: &str) -> bool {
        file::valid_name(widget)
    }

    /// Iterates over the declared widget rule names in lexical order.
    pub fn widget_types(&self) -> impl Iterator<Item = &str> {
        self.rules.keys().map(String::as_str)
    }

    /// Returns whether this theme supplies Linear Precision rules for the widget.
    pub fn uses_linear_palette_for(&self, widget: &str) -> bool {
        self.linear && self.rules.contains_key(widget)
    }

    /// Whether any declaration for this widget requires the given state,
    /// including declarations with additional state conditions.
    pub fn uses_state(&self, widget: &str, state: StateVariant) -> bool {
        self.rules
            .get(widget)
            .is_some_and(|rules| rules.dependencies.includes(state))
    }

    /// Resolves the widget's matching declarations in ascending specificity.
    /// Disabled selectors override all enabled selectors. Equal-specificity
    /// ties within either group use the highest differing state in
    /// [`StateVariant::PRIORITY`].
    pub fn resolve(
        &self,
        widget: &str,
        state: InteractionState,
        environment: ThemeEnvironment,
    ) -> ThemeStyle {
        self.resolve_with_focus_offset(widget, state, environment).0
    }

    /// Resolves declarations and the winning ring's signed offset in logical units.
    ///
    /// Zero keeps the stroke inside the border box. A negative offset moves it
    /// farther inward. A positive offset leaves a gap outside the border box.
    pub fn resolve_with_focus_offset(
        &self,
        widget: &str,
        state: InteractionState,
        environment: ThemeEnvironment,
    ) -> (ThemeStyle, f64) {
        let mut style = ThemeStyle::default();
        let mut focus_offset = 0.0;
        if let Some(rules) = self.rules.get(widget) {
            let active = StateSelector::from(state);
            for (selector, rule) in &rules.declarations {
                if selector.matches(active) {
                    let mut declarations = self.resolve_rule(rule, environment);
                    if let Some(ring) = &rule.focus_ring {
                        focus_offset = ring.offset;
                        declarations.focus_ring_on_focus_within =
                            selector.includes(StateVariant::FocusWithin);
                    }
                    style.overlay(declarations);
                }
            }
        }
        (style, focus_offset)
    }

    fn resolve_rule(&self, rule: &Rule, environment: ThemeEnvironment) -> ThemeStyle {
        let color = |value: &Value<Color>| self.color(value, environment);
        let spacing = |value: &Value<f64>| self.token(value, environment, |tokens| &tokens.spacing);
        ThemeStyle {
            transition: rule.transition,
            background: rule.background.as_ref().map(color),
            background_gradient: rule.background_gradient.as_ref().map(|declaration| {
                declaration.as_ref().map(|gradient| {
                    let stops = gradient
                        .stops
                        .iter()
                        .map(|(position, ink)| crate::GradientStop {
                            position: *position,
                            color: color(ink),
                        })
                        .collect();
                    gradient.geometry.with_stops(stops)
                })
            }),
            box_shadow: rule.box_shadow.as_ref().map(|shadows| {
                shadows
                    .iter()
                    .map(|shadow| BoxShadow {
                        color: color(&shadow.color),
                        offset_x: shadow.offset_x,
                        offset_y: shadow.offset_y,
                        blur: shadow.blur,
                        spread: shadow.spread,
                        inset: shadow.inset,
                    })
                    .collect()
            }),
            border_color: rule.border_color.as_ref().map(color),
            border_gradient: rule.border_gradient.as_ref().map(|declaration| {
                declaration.as_ref().map(|gradient| {
                    let stops = gradient
                        .stops
                        .iter()
                        .map(|(position, ink)| crate::GradientStop {
                            position: *position,
                            color: color(ink),
                        })
                        .collect();
                    gradient.geometry.with_stops(stops)
                })
            }),
            border_width: rule.border_width.as_ref().map(|width| match width {
                BorderWidths::Uniform(value) => Edges::all(spacing(value)),
                BorderWidths::Individual(edges) => Edges {
                    left: spacing(&edges.left),
                    right: spacing(&edges.right),
                    top: spacing(&edges.top),
                    bottom: spacing(&edges.bottom),
                },
            }),
            border_radii: rule.border_radii.as_ref().map(|value| {
                CornerRadii::uniform(self.token(value, environment, |tokens| &tokens.radii))
            }),
            padding: rule
                .padding
                .as_ref()
                .map(|value| Edges::all(Length::Points(spacing(value)))),
            scale: rule.scale,
            blur: rule.blur,
            backdrop_blur: rule.backdrop_blur,
            blend_mode: rule.blend_mode,
            opacity: rule.opacity,
            cursor: rule.cursor,
            focus_ring: rule.focus_ring.as_ref().map(|ring| FocusRing {
                color: color(&ring.color),
                width: spacing(&ring.width),
            }),
            focus_ring_on_focus_within: false,
            text_size: rule
                .text_size
                .as_ref()
                .map(|value| self.token(value, environment, |tokens| &tokens.font_sizes)),
            text_weight: rule.text_weight,
            text_color: rule.text_color.as_ref().map(color),
        }
    }

    fn token<T: Copy>(
        &self,
        value: &Value<T>,
        environment: ThemeEnvironment,
        map: impl Fn(&Tokens) -> &BTreeMap<String, T>,
    ) -> T {
        match value {
            Value::Literal(value) => *value,
            Value::Token { name, base } => {
                if environment.increased_contrast
                    && let Some(value) = map(&self.high_contrast).get(name)
                {
                    return *value;
                }
                if environment.dark
                    && let Some(value) = map(&self.dark).get(name)
                {
                    return *value;
                }
                *base
            }
        }
    }

    fn color(&self, value: &Value<Color>, environment: ThemeEnvironment) -> Color {
        if let Value::Token { name, .. } = value
            && name == "system_accent"
            && let Some(accent) = environment.accent_color
            && !(environment.increased_contrast && self.high_contrast.colors.contains_key(name))
        {
            return accent;
        }
        self.token(value, environment, |tokens| &tokens.colors)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Tokens {
    colors: BTreeMap<String, Color>,
    spacing: BTreeMap<String, f64>,
    radii: BTreeMap<String, f64>,
    font_sizes: BTreeMap<String, f64>,
}

#[derive(Clone, Debug, PartialEq)]
enum Value<T> {
    Literal(T),
    Token { name: String, base: T },
}

#[derive(Clone, Debug, PartialEq)]
enum BorderWidths {
    Uniform(Value<f64>),
    Individual(Box<Edges<Value<f64>>>),
}

#[derive(Clone, Debug, PartialEq)]
struct RingRule {
    color: Value<Color>,
    width: Value<f64>,
    offset: f64,
}

#[derive(Clone, Debug, PartialEq)]
struct GradientRule {
    geometry: GradientGeometry,
    stops: Vec<(f64, Value<Color>)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum GradientGeometry {
    Linear {
        angle_deg: f64,
    },
    Radial {
        start_center: Point,
        start_radius: f64,
        end_center: Point,
        end_radius: f64,
    },
    Sweep {
        center: Point,
        start_angle: f64,
        end_angle: f64,
    },
}

impl GradientGeometry {
    fn with_stops(self, stops: Vec<crate::GradientStop>) -> BackgroundGradient {
        match self {
            Self::Linear { angle_deg } => BackgroundGradient::Linear { angle_deg, stops },
            Self::Radial {
                start_center,
                start_radius,
                end_center,
                end_radius,
            } => BackgroundGradient::Radial {
                start_center,
                start_radius,
                end_center,
                end_radius,
                stops,
            },
            Self::Sweep {
                center,
                start_angle,
                end_angle,
            } => BackgroundGradient::Sweep {
                center,
                start_angle,
                end_angle,
                stops,
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct ShadowRule {
    color: Value<Color>,
    offset_x: f64,
    offset_y: f64,
    blur: f64,
    spread: f64,
    inset: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Rule {
    transition: Option<Option<MotionSpec>>,
    background: Option<Value<Color>>,
    blur: Option<f64>,
    backdrop_blur: Option<f64>,
    blend_mode: Option<BlendMode>,
    background_gradient: Option<Option<GradientRule>>,
    box_shadow: Option<Vec<ShadowRule>>,
    border_color: Option<Value<Color>>,
    border_gradient: Option<Option<GradientRule>>,
    border_width: Option<BorderWidths>,
    border_radii: Option<Value<f64>>,
    padding: Option<Value<f64>>,
    opacity: Option<f64>,
    cursor: Option<Option<PointerCursor>>,
    scale: Option<f64>,
    focus_ring: Option<RingRule>,
    text_size: Option<Value<f64>>,
    text_weight: Option<u16>,
    text_color: Option<Value<Color>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct WidgetRules {
    declarations: Vec<(StateSelector, Rule)>,
    dependencies: StateSelector,
}

/// A conjunction of required states. Zero matches the widget's base rule.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct StateSelector(u16);

impl StateSelector {
    fn with(self, variant: StateVariant) -> Self {
        Self(self.0 | (1 << variant as u16))
    }

    fn includes(self, variant: StateVariant) -> bool {
        self.0 & (1 << variant as u16) != 0
    }

    fn matches(self, active: Self) -> bool {
        self.0 & active.0 == self.0
    }

    fn precedence(self) -> (bool, u32, u16) {
        let mut rank = 0;
        for (index, variant) in StateVariant::PRIORITY.into_iter().enumerate() {
            rank |= u16::from(self.includes(variant)) << index;
        }
        (
            self.includes(StateVariant::Disabled),
            self.0.count_ones(),
            rank,
        )
    }
}

impl From<InteractionState> for StateSelector {
    fn from(state: InteractionState) -> Self {
        let mut bits = 0;
        for variant in StateVariant::PRIORITY {
            bits |= u16::from(variant.applies(state)) << variant as u16;
        }
        Self(bits)
    }
}

#[cfg(test)]
mod tests;
