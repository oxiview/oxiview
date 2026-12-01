//! Resolves compiled theme rules into owned styles from explicit widget and appearance inputs.

use crate::{Edges, FocusRing, InteractionState, Length, StateVariant, Style};
use oxiview_base::{Color, CornerRadii};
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
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[must_use]
pub struct ThemeStyle {
    /// Solid background color.
    pub background: Option<Color>,
    /// Solid border color.
    pub border_color: Option<Color>,
    /// Circular corner radii.
    pub border_radii: Option<CornerRadii>,
    /// Interior spacing.
    pub padding: Option<Edges<Length>>,
    /// Group opacity between zero and one.
    pub opacity: Option<f64>,
    /// Optional independent focus ring paint.
    pub focus_ring: Option<FocusRing>,
    /// Logical paragraph font size.
    pub text_size: Option<f64>,
    /// Paragraph foreground color.
    pub text_color: Option<Color>,
}

impl ThemeStyle {
    /// Applies the declarations represented by [`Style`] as defaults for a node.
    pub fn apply_to(self, style: &mut Style) {
        style.background = self.background.unwrap_or(style.background);
        style.border_color = self.border_color.unwrap_or(style.border_color);
        style.border_radii = self.border_radii.unwrap_or(style.border_radii);
        style.layout.padding = self.padding.unwrap_or(style.layout.padding);
        style.opacity = self.opacity.unwrap_or(style.opacity);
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
    pub fn is_valid_widget_type(widget: &str) -> bool {
        file::valid_name(widget)
    }

    /// Returns whether this theme supplies Linear Precision rules for the widget.
    pub fn uses_linear_palette_for(&self, widget: &str) -> bool {
        self.linear && self.rules.contains_key(widget)
    }

    /// Resolves the widget rule and its active state variants in ascending priority.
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
            self.apply(&rules.base, environment, &mut style, &mut focus_offset);
            for variant in StateVariant::PRIORITY {
                if variant.applies(state) {
                    self.apply(
                        &rules.variants[variant as usize],
                        environment,
                        &mut style,
                        &mut focus_offset,
                    );
                }
            }
        }
        (style, focus_offset)
    }

    fn apply(
        &self,
        rule: &Rule,
        environment: ThemeEnvironment,
        style: &mut ThemeStyle,
        focus_offset: &mut f64,
    ) {
        if let Some(color) = &rule.background {
            style.background = Some(self.color(color, environment));
        }
        if let Some(color) = &rule.border_color {
            style.border_color = Some(self.color(color, environment));
        }
        if let Some(radius) = &rule.border_radii {
            let radius = self.token(radius, environment, |tokens| &tokens.radii);
            style.border_radii = Some(CornerRadii::uniform(radius));
        }
        if let Some(padding) = &rule.padding {
            let padding = self.token(padding, environment, |tokens| &tokens.spacing);
            style.padding = Some(Edges::all(Length::Points(padding)));
        }
        style.opacity = rule.opacity.or(style.opacity);
        if let Some(ring) = &rule.focus_ring {
            *focus_offset = ring.offset;
            style.focus_ring = Some(FocusRing {
                color: self.color(&ring.color, environment),
                width: self.token(&ring.width, environment, |tokens| &tokens.spacing),
            });
        }
        if let Some(size) = &rule.text_size {
            style.text_size = Some(self.token(size, environment, |tokens| &tokens.font_sizes));
        }
        if let Some(color) = &rule.text_color {
            style.text_color = Some(self.color(color, environment));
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
struct RingRule {
    color: Value<Color>,
    width: Value<f64>,
    offset: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Rule {
    background: Option<Value<Color>>,
    border_color: Option<Value<Color>>,
    border_radii: Option<Value<f64>>,
    padding: Option<Value<f64>>,
    opacity: Option<f64>,
    focus_ring: Option<RingRule>,
    text_size: Option<Value<f64>>,
    text_color: Option<Value<Color>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct WidgetRules {
    base: Rule,
    variants: [Rule; 4],
}
