//! Combined native fallback theme for standard and extension widgets.

use oxiview_core::{UiError, UiTree};
use oxiview_style::Theme;
use std::sync::LazyLock;

/// Complete theme source, including all enabled standard-control rules.
pub const EXTRA_THEME: &str = {
    const BASE: &str = oxiview_widgets::theme::CONTROL_THEME;
    const RULES: &str = concat!("\n", include_str!("theme.toml"));
    static BYTES: [u8; BASE.len() + RULES.len()] = {
        let mut bytes = [0; BASE.len() + RULES.len()];
        let (base, rules) = bytes.split_at_mut(BASE.len());
        base.copy_from_slice(BASE.as_bytes());
        rules.copy_from_slice(RULES.as_bytes());
        bytes
    };
    // Concatenating two complete UTF-8 strings preserves character boundaries.
    match str::from_utf8(&BYTES) {
        Ok(source) => source,
        Err(_) => BASE,
    }
};

struct Installed;

/// Upgrades the single built-in fallback once per tree, preserving application overrides.
///
/// # Errors
/// Returns a parse or tree error if installation fails.
pub fn install_theme(tree: &mut UiTree) -> Result<bool, UiError> {
    if tree.attachment::<Installed>(tree.root())?.is_some() {
        return Ok(false);
    }
    static BASE: LazyLock<Result<Theme, String>> = LazyLock::new(|| {
        Theme::from_toml(oxiview_widgets::theme::CONTROL_THEME).map_err(|e| e.to_string())
    });
    if tree.has_theme_fallback()
        && BASE.as_ref().map_err(|e| UiError::Style(e.clone()))? != tree.theme_fallback()
    {
        return Ok(false);
    }
    static THEME: LazyLock<Result<Theme, String>> =
        LazyLock::new(|| Theme::from_toml(EXTRA_THEME).map_err(|e| e.to_string()));
    let changed = tree.set_theme_fallback(THEME.clone().map_err(UiError::Style)?)?;
    tree.set_attachment(tree.root(), Installed)?;
    Ok(changed)
}
