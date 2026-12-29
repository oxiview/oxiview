//! Deterministic cryptographic glyph scrambler and readout styles for [`super::TextScrambleLab`].

use super::TextTransitionMode;
use crate::palette::LuminousPalette;
use oxiview_base::{Affine, CornerRadii};
use oxiview_style::{Edges, LayoutStyle, Length, Style};

const SCRAMBLE_GLYPHS: &[char] = &[
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 'A', 'B', 'C', 'D', 'E', 'F', '◈', '▒', '░',
    '×', '·',
];

pub(super) fn scramble_frame(target: &str, progress: f64, tick_bucket: u64) -> String {
    let chars: Vec<char> = target.chars().collect();
    let total = chars.len();
    let locked = ((progress.clamp(0.0, 1.0)) * (total as f64)).floor() as usize;
    let mut out = String::with_capacity(target.len());
    for (idx, &ch) in chars.iter().enumerate() {
        if idx < locked || ch.is_whitespace() {
            out.push(ch);
        } else {
            let hash = (idx as u64)
                .wrapping_mul(31)
                .wrapping_add(tick_bucket.wrapping_mul(17))
                .wrapping_add(7);
            let glyph = SCRAMBLE_GLYPHS[(hash as usize) % SCRAMBLE_GLYPHS.len()];
            out.push(glyph);
        }
    }
    out
}

pub(super) const fn mode_caption(
    mode: TextTransitionMode,
    lang: crate::LuminousLanguage,
) -> &'static str {
    match mode {
        TextTransitionMode::CryptographicScramble => lang.text(
            "MODE · CRYPTOGRAPHIC SCRAMBLE (480ms)",
            "模式 · 乱码解码（480ms）",
        ),
        TextTransitionMode::GraphemeBlurMorph => lang.text(
            "MODE · GRAPHEME BLUR MORPH (18ms stagger)",
            "模式 · 逐字模糊过渡（间隔 18ms）",
        ),
    }
}

pub(super) fn readout_box_style(
    palette: LuminousPalette,
    opacity: f64,
    blur: f64,
    translate_y: f64,
) -> Style {
    Style {
        background: palette.obsidian_core,
        border_color: palette.border_strong,
        border_radii: CornerRadii::uniform(10.0),
        opacity: opacity.clamp(0.0, 1.0),
        blur: blur.max(0.0),
        transform: if translate_y.abs() < 1e-4 {
            Affine::IDENTITY
        } else {
            Affine::new([1.0, 0.0, 0.0, 1.0, 0.0, translate_y])
        },
        layout: LayoutStyle {
            border_width: Edges::all(1.0),
            padding: Edges {
                top: Length::Points(14.0),
                right: Length::Points(18.0),
                bottom: Length::Points(14.0),
                left: Length::Points(18.0),
            },
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}
