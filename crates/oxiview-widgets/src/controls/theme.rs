use oxiview_core::{UiError, UiTree};
use oxiview_style::Theme;

macro_rules! fragment {
    ($name:ident, $feature:literal, $path:literal) => {
        #[cfg(feature = $feature)]
        macro_rules! $name {
            () => {
                include_str!($path)
            };
        }

        #[cfg(not(feature = $feature))]
        macro_rules! $name {
            () => {
                ""
            };
        }
    };
}

fragment!(button, "button", "theme/button.toml");
fragment!(toggle, "toggle", "theme/toggle.toml");
fragment!(segmented, "segmented", "theme/segmented.toml");
fragment!(text_field, "text-field", "theme/text-field.toml");
fragment!(scrollbar, "scrollbar", "theme/scrollbar.toml");

/// Adaptive Linear Precision rules for the controls enabled in this build.
///
/// Parse this document to use it as a theme, or append application rule tables
/// to it before parsing. To keep an existing theme, use [install_theme].
pub const CONTROL_THEME: &str = concat!(
    include_str!("theme.toml"),
    button!(),
    toggle!(),
    segmented!(),
    text_field!(),
    scrollbar!(),
);

/// Installs Linear Precision control defaults below the application's theme.
/// Returns whether resolving the fallback changed the mounted tree.
pub fn install_theme(tree: &mut UiTree) -> Result<bool, UiError> {
    let theme =
        Theme::from_toml(CONTROL_THEME).map_err(|error| UiError::Style(error.to_string()))?;
    tree.set_theme_fallback(theme)
}
