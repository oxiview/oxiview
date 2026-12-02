//! Linear Precision theme resolution for official controls.

use oxiview_core::{UiError, UiTree, View};
use oxiview_style::Theme;
use std::cell::OnceCell;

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
fragment!(keycap, "button", "theme/keycap.toml");
fragment!(toggle, "toggle", "theme/toggle.toml");
fragment!(chip, "toggle", "theme/chip.toml");
fragment!(segmented, "segmented", "theme/segmented.toml");
fragment!(text_field, "text-field", "theme/text-field.toml");
fragment!(scrollbar, "scrollbar", "theme/scrollbar.toml");

/// Adaptive Linear Precision rules for the controls enabled in this build.
///
/// Parse this document to use it as a theme, or append application rule tables
/// to it before parsing. Mounting a visual control installs this document as the
/// fallback when the tree has none. [install_theme] does the same eagerly.
pub const CONTROL_THEME: &str = concat!(
    include_str!("theme.toml"),
    include_str!("theme/glyph.toml"),
    button!(),
    keycap!(),
    toggle!(),
    chip!(),
    segmented!(),
    text_field!(),
    scrollbar!(),
);

thread_local! {
    static PARSED_THEME: OnceCell<Result<Theme, String>> = const { OnceCell::new() };
}

/// Installs Linear Precision control defaults below the application's theme.
///
/// Returns whether resolving the fallback changed the mounted tree. A tree that
/// already has a fallback returns `Ok(false)` without reading the cached theme.
/// The control theme is parsed at most once per thread.
pub fn install_theme(tree: &mut UiTree) -> Result<bool, UiError> {
    if tree.has_theme_fallback() {
        return Ok(false);
    }
    tree.set_theme_fallback(parsed_theme()?)
}

/// Installs the control fallback when this description is mounted, if needed.
pub(super) fn ensure_theme(view: View) -> View {
    view.on_setup(|tree, _| install_theme(tree).map(|_| ()))
}

fn parsed_theme() -> Result<Theme, UiError> {
    PARSED_THEME.with(|slot| {
        slot.get_or_init(|| Theme::from_toml(CONTROL_THEME).map_err(|error| error.to_string()))
            .clone()
            .map_err(UiError::Style)
    })
}
