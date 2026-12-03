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
fragment!(tree, "tree", "theme/tree.toml");
fragment!(toggle, "toggle", "theme/toggle.toml");
fragment!(chip, "toggle", "theme/chip.toml");
fragment!(segmented, "segmented", "theme/segmented.toml");
fragment!(tabs, "tabs", "theme/tabs.toml");
fragment!(text_field, "text-field", "theme/text-field.toml");
fragment!(scrollbar, "scrollbar", "theme/scrollbar.toml");
fragment!(split_pane, "split-pane", "theme/split-pane.toml");

const STANDARD_THEME: &str = concat!(
    include_str!("theme.toml"),
    include_str!("theme/glyph.toml"),
    button!(),
    keycap!(),
    toggle!(),
    tree!(),
    chip!(),
    segmented!(),
    tabs!(),
    text_field!(),
    scrollbar!(),
    split_pane!(),
);

/// Adaptive Linear Precision rules for the controls enabled in this build.
///
/// Parse this document to use it as a theme, or append application rule tables
/// to it before parsing. Mounting a visual control installs this document as the
/// fallback when the tree has none. [install_theme] does the same eagerly.
pub const CONTROL_THEME: &str = {
    #[cfg(feature = "segmented")]
    {
        segment_palette::THEME
    }
    #[cfg(not(feature = "segmented"))]
    {
        STANDARD_THEME
    }
};

#[cfg(feature = "segmented")]
mod segment_palette {
    // A TOML table cannot be reopened by a component fragment. Insert its token
    // directly after each palette header while keeping the public document static.
    macro_rules! add_entry {
        ($source:expr, $table:literal, $entry:literal) => {{
            let source: &[u8] = $source;
            let mut after = $table.len();
            while !matches!(source.split_at(after).0.last_chunk(), Some($table)) {
                after += 1;
            }
            let mut result = [0; $source.len() + $entry.len()];
            let (prefix, rest) = result.split_at_mut(after);
            let (entry, suffix) = rest.split_at_mut($entry.len());
            let (before, remaining) = source.split_at(after);
            prefix.copy_from_slice(before);
            entry.copy_from_slice($entry);
            suffix.copy_from_slice(remaining);
            result
        }};
    }
    const SOURCE: &[u8] = super::STANDARD_THEME.as_bytes();
    const LIGHT: &[u8] = &add_entry!(SOURCE, b"[tokens.colors]", b"\nsegment_thumb = \"#FFFFFF\"");
    const BOTH: &[u8] = &add_entry!(LIGHT, b"[dark.colors]", b"\nsegment_thumb = \"#2C2F3A\"");
    // All three string fragments are UTF-8 and both insertions follow ASCII headers.
    pub(super) const THEME: &str = match str::from_utf8(BOTH) {
        Ok(theme) => theme,
        Err(_) => unreachable!(),
    };
}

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
