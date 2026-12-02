//! Combined Linear Precision fallback for builds with productivity controls.

#[path = "../overlay/theme.rs"]
#[expect(
    unreachable_pub,
    dead_code,
    reason = "the combined fallback reuses the complete floating-control document"
)]
mod floating;

use oxiview_core::{UiError, UiTree, View};
use oxiview_style::Theme;
use std::cell::OnceCell;

const RULES: &str = concat!(
    "\n",
    include_str!("modal.toml"),
    "\n",
    include_str!("slider.toml"),
    "\n",
    include_str!("progress.toml"),
    "\n",
    include_str!("toast.toml"),
);

// Both palettes are already declared in the floating-control document. Insert
// the extra semantic colors at their shared boundary without reopening either table.
const FRAGMENTS: &[&str] = {
    let theme = floating::CONTROL_THEME;
    let mut offset = 0;
    while !matches!(
        theme.as_bytes().split_at(offset).1.first_chunk(),
        Some(b"[dark.colors]")
    ) {
        offset += 1;
    }
    let (light, dark) = theme.split_at(offset);
    let (header, rules) = dark.split_at("[dark.colors]".len());
    &[
        light,
        "bg_muted = \"#E8EAF0\"\nmodal_scrim = \"#080A1247\"\nmodal_shadow = \"#00000038\"\n",
        header,
        "\nbg_muted = \"#191C22\"\nmodal_scrim = \"#05060C70\"\n",
        rules,
        RULES,
    ]
};

/// Adaptive theme document for every enabled standard, overlay and productivity control.
pub const CONTROL_THEME: &str = {
    const LEN: usize = {
        let mut len = 0;
        let mut fragments = FRAGMENTS;
        while let Some((fragment, remaining)) = fragments.split_first() {
            len += fragment.len();
            fragments = remaining;
        }
        len
    };
    const BYTES: [u8; LEN] = {
        let mut bytes = [0; LEN];
        let mut output = bytes.as_mut_slice();
        let mut fragments = FRAGMENTS;
        while let Some((fragment, remaining)) = fragments.split_first() {
            let (dest, tail) = output.split_at_mut(fragment.len());
            dest.copy_from_slice(fragment.as_bytes());
            output = tail;
            fragments = remaining;
        }
        bytes
    };
    match str::from_utf8(&BYTES) {
        Ok(document) => document,
        Err(_) => unreachable!(),
    }
};

thread_local! {
    static PARSED: OnceCell<Result<Theme, String>> = const { OnceCell::new() };
}

/// Installs the combined fallback below application styles, if the tree needs one.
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
