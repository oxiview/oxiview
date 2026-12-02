//! Linear Precision fallback for builds that include floating controls.
//! Standard controls and overlays install the same document regardless of mount order.

// Reuse the exact feature-selected document, including any additional official
// controls. This build uses the combined installer below for every control.
#[path = "../controls/theme.rs"]
#[expect(
    unreachable_pub,
    dead_code,
    reason = "only the standard theme document is consumed by the floating-control fallback"
)]
mod standard;

use oxiview_core::{UiError, UiTree, View};
use oxiview_style::Theme;
use std::cell::OnceCell;

// TOML tables can only be declared once. Insert both new colors at the
// boundary between the two palettes, preserving every original rule.
const FRAGMENTS: &[&str] = {
    let source = standard::CONTROL_THEME;
    let mut index = 0;
    while !matches!(
        source.as_bytes().split_at(index).1.first_chunk(),
        Some(b"[dark.colors]")
    ) {
        index += 1;
    }
    let (light, dark) = source.split_at(index);
    let (header, rest) = dark.split_at("[dark.colors]".len());
    &[
        light,
        "overlay_surface = \"#FFFFFFED\"\n",
        header,
        "\noverlay_surface = \"#22252EF2\"\n",
        rest,
        include_str!("rules.toml"),
    ]
};

/// Adaptive Linear Precision theme document for the controls enabled in this build.
/// Application rules may be appended before parsing to extend the document.
pub const CONTROL_THEME: &str = {
    const LEN: usize = {
        let mut len = 0;
        let mut remaining = FRAGMENTS;
        while let Some((fragment, rest)) = remaining.split_first() {
            len += fragment.len();
            remaining = rest;
        }
        len
    };
    const BYTES: [u8; LEN] = {
        let mut bytes = [0; LEN];
        let mut dest = bytes.as_mut_slice();
        let mut remaining = FRAGMENTS;
        while let Some((fragment, rest)) = remaining.split_first() {
            let (piece, tail) = dest.split_at_mut(fragment.len());
            piece.copy_from_slice(fragment.as_bytes());
            dest = tail;
            remaining = rest;
        }
        bytes
    };
    match str::from_utf8(&BYTES) {
        Ok(theme) => theme,
        Err(_) => unreachable!(),
    }
};

thread_local! {
    static PARSED: OnceCell<Result<Theme, String>> = const { OnceCell::new() };
}

/// Installs standard controls and floating-panel rules beneath the application theme.
/// A preinstalled fallback remains authoritative. Returns whether styles changed.
///
/// # Errors
/// Returns a style or tree error if the document cannot be parsed or installed.
pub fn install_theme(tree: &mut UiTree) -> Result<bool, UiError> {
    if tree.has_theme_fallback() {
        return Ok(false);
    }
    let theme = PARSED.with(|cache| {
        cache
            .get_or_init(|| Theme::from_toml(CONTROL_THEME).map_err(|error| error.to_string()))
            .clone()
            .map_err(UiError::Style)
    })?;
    tree.set_theme_fallback(theme)
}

pub(super) fn ensure_theme(view: View) -> View {
    view.on_setup(|tree, _| install_theme(tree).map(|_| ()))
}
