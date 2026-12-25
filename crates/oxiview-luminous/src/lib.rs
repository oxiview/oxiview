//! Opt-in Luminous Precision optical visual design system and kinetic controls for `oxiview`.
//!
//! Coexists independently alongside the default Linear Precision house style (`oxiview-widgets`).
//! All tokens resolve to straight-alpha sRGB colors across `ObsidianDark` and `PorcelainLight`
//! appearances, with pure-Rust OKLCH photometry, constant-arc-length `CometBorderTrail` geometry,
//! analytical 240 Hz spring presets, `0 ms` keyboard lock, and `0.0 FPS` idle settlement.

pub mod comet;
pub mod controls;
pub mod error;
pub mod oklch;
pub mod palette;
pub mod rim_card;

pub use comet::{
    CometBorderTrail, CometMode, CometTrailOptions, REDUCED_MOTION_PHASE, comet_primitives,
    point_on_rounded_rect, rounded_rect_path,
};
pub use controls::{
    ButtonVariant, DockItem, DualSpeedSegmented, FlipMorphDialog, LuminousButton,
    LuminousCommandItem, LuminousKeycap, LuminousScrollArea, LuminousSegmentOption,
    OpticalCommandPalette, OpticalDock, SquishSwitch, StatusCapsule, StatusTone,
};
pub use error::Error;
pub use oklch::{contrast_ratio, oklch_to_srgb, relative_luminance, with_alpha};
pub use palette::{
    AURORA_LIGHT_FIELD_WGSL, AuroraLightFieldSpec, DEFAULT_ACCENT_HUE_DEG, LuminousAppearance,
    LuminousPalette, LuminousSprings, LuminousTypeRole, MAX_ACCENT_HUE_DEG, MIN_ACCENT_HUE_DEG,
    MONO_FONT_STACK, SANS_FONT_STACK, luminous_text_style, render_aurora_cpu,
};
pub use rim_card::ProximityRimCard;
