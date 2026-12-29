//! Opt-in Luminous Precision optical visual design system and kinetic controls for `oxiview`.
//!
//! Coexists independently alongside the default Linear Precision house style (`oxiview-widgets`).
//! All tokens resolve to straight-alpha sRGB colors across `ObsidianDark` and `PorcelainLight`
//! appearances, with pure-Rust OKLCH photometry, constant-arc-length `CometBorderTrail` geometry,
//! analytical 240 Hz spring presets, `0 ms` keyboard lock, and `0.0 FPS` idle settlement.

pub mod comet;
pub mod controls;
mod dot_grid;
pub mod error;
pub mod kinetic_text;
mod language;
pub mod oklch;
pub mod oscilloscope;
pub mod palette;
mod pointer;
pub mod primitives;
pub mod readout;
pub mod rim_card;
pub mod signal_dag;
pub mod telemetry_chart;

pub use comet::{
    CometBorderTrail, CometClock, CometFrame, CometMode, CometPreset, CometTrailOptions,
    REDUCED_MOTION_PHASE, comet_primitives, point_on_rounded_rect, rounded_rect_path,
};
pub use controls::{
    ButtonVariant, DockItem, DualSpeedSegmented, FlipMorphDialog, LuminousButton,
    LuminousCommandItem, LuminousKeycap, LuminousScrollArea, LuminousSegmentOption,
    OpticalCommandPalette, OpticalDock, SquishSwitch, StatusCapsule, StatusTone,
};
pub use dot_grid::DotGrid;
pub use error::Error;
pub use kinetic_text::{BlurTextHandle, BlurTextHeadline, OdometerHandle, RollingOdometer};
pub use language::LuminousLanguage;
pub use oklch::{contrast_ratio, oklch_to_srgb, relative_luminance, with_alpha};
pub use oscilloscope::{
    KEYBOARD_LOCK_HEADER, OscilloscopeHandle, OscilloscopeMode, POINTER_SPRING_HEADER,
    SpringOscilloscope, TRACE_CAPACITY,
};
pub use palette::{
    AURORA_LIGHT_FIELD_WGSL, AuroraLightFieldSpec, DEFAULT_ACCENT_HUE_DEG, LuminousAppearance,
    LuminousPalette, LuminousSprings, LuminousTypeRole, MAX_ACCENT_HUE_DEG, MIN_ACCENT_HUE_DEG,
    MONO_FONT_STACK, SANS_FONT_STACK, luminous_text_style, render_aurora_cpu,
};
pub use primitives::{
    AnimatedBeamHandle, AnimatedBeamHub, BlurEdgeMode, BorderTrailLab, BorderTrailLabHandle,
    ClearGlassStudio, ClearGlassStudioHandle, CursorGlowingGrid, DynamicIslandHandle,
    DynamicStatusIsland, GlowingGridTile, IslandState, LampTemperature, MultiPlaneParallaxCard,
    PrismLampHandle, PrismLampHeader, ProgressiveBlurHandle, ProgressiveBlurScroll,
    ScenicBackdropPreset, TextScrambleHandle, TextScrambleLab, TextTransitionMode,
    render_scenic_backdrop,
};
pub use rim_card::ProximityRimCard;
pub use signal_dag::{
    DagNodeId, DagNodeState, LOUPE_MAGNIFICATION, OpticalLoupe, SignalDagHandle, SignalPulseDag,
    edge_bezier_path,
};
pub use telemetry_chart::{
    DEFAULT_SAMPLE_COUNT, FRAME_BUDGET_MS, LuminousTelemetryChart, MAX_Y_MS, RangeScrubber,
    TelemetryChartHandle, TelemetryHudReadout, TelemetryMode, TelemetrySample, decimate_window,
    generate_telemetry_series,
};
