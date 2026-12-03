//! Categorical series colors and reactive scene appearance.

use oxiview_base::Color;
use oxiview_core::{PreferenceSignals, UiTree};
use oxiview_platform::SystemAppearance;
use oxiview_reactive::{ReactiveError, Signal};
use oxiview_style::{AppearanceMode, linear::LinearPalette};

/// Eight recurring categorical colors, indexed independently of series visibility.
#[derive(Clone, Copy, Debug)]
pub struct SeriesPalette([u32; 8]);
impl SeriesPalette {
    /// Categorical inks for light surfaces.
    pub const fn light() -> Self {
        Self([
            0x4252ac, 0xad4c13, 0x14755e, 0xa13674, 0x24678d, 0x856212, 0x7643a5, 0xa13f3f,
        ])
    }
    /// Categorical inks for dark surfaces.
    pub const fn dark() -> Self {
        Self([
            0x989ff8, 0xf19158, 0x60cbae, 0xea8cc0, 0x76bee6, 0xdec16e, 0xc69af4, 0xf39393,
        ])
    }
    /// Selects by explicit appearance. System mode defaults to light without window context.
    pub fn for_mode(mode: AppearanceMode) -> Self {
        if mode == AppearanceMode::Dark {
            Self::dark()
        } else {
            Self::light()
        }
    }
    /// Selects by the luminance of the resolved window base.
    pub fn for_palette(palette: LinearPalette) -> Self {
        if palette.base.to_linear()[1] < 0.45 {
            Self::dark()
        } else {
            Self::light()
        }
    }
    /// Returns the opaque series ink, wrapping every eight slots.
    pub fn color(&self, index: usize) -> Color {
        let [_, r, g, b] = self.0[index % 8].to_be_bytes();
        Color::from_rgba8(r, g, b, 255)
    }
    /// Returns the series ink with the requested opacity in the unit interval. Non-finite opacity becomes transparent.
    pub fn fill_tint(&self, index: usize, alpha: f32) -> Color {
        let mut rgba = self.color(index).to_srgb();
        rgba[3] = if alpha.is_finite() {
            alpha.clamp(0., 1.)
        } else {
            0.
        };
        Color::from_srgb(rgba)
    }
}

/// Window preferences and optional application appearance for reactive scene painters.
#[derive(Clone, Copy, Debug)]
pub struct SceneAppearance {
    signal: Option<Signal<AppearanceMode>>,
    preferences: PreferenceSignals,
}
impl SceneAppearance {
    /// Captures the window appearance during view setup.
    pub fn new(tree: &UiTree, appearance: Option<Signal<AppearanceMode>>) -> Self {
        Self {
            signal: appearance,
            preferences: tree.preference_signals(),
        }
    }
    /// Reads and tracks the effective palette inside a reactive painting binding.
    ///
    /// # Errors
    /// Returns a reactive error if its window or appearance signal was disposed.
    pub fn palette(self) -> Result<LinearPalette, ReactiveError> {
        let mode = match self.signal {
            Some(mode) => mode.get()?,
            None => return Ok(LinearPalette::for_dark(self.preferences.is_dark()?)),
        };
        Ok(match mode {
            AppearanceMode::Light => LinearPalette::light(),
            AppearanceMode::Dark => LinearPalette::dark(),
            AppearanceMode::System => LinearPalette::for_dark(
                self.preferences.appearance()? == Some(SystemAppearance::Dark),
            ),
        })
    }
}
