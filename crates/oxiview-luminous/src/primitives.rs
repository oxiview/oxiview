//! The eight advanced optical and kinetic primitive components (Cases 01–08)
//! for Luminous Precision.

pub mod animated_beam;
pub mod border_trail_lab;
pub mod cursor_glow_grid;
pub mod dynamic_island;
pub mod parallax_card;
pub mod prism_lamp;
pub mod progressive_blur;
pub mod text_transitions;

pub use animated_beam::{AnimatedBeamHandle, AnimatedBeamHub};
pub use border_trail_lab::{BorderTrailLab, BorderTrailLabHandle};
pub use cursor_glow_grid::{CursorGlowingGrid, GlowingGridTile};
pub use dynamic_island::{DynamicIslandHandle, DynamicStatusIsland, IslandState};
pub use parallax_card::MultiPlaneParallaxCard;
pub use prism_lamp::{LampTemperature, PrismLampHandle, PrismLampHeader};
pub use progressive_blur::{BlurEdgeMode, ProgressiveBlurHandle, ProgressiveBlurScroll};
pub use text_transitions::{TextScrambleHandle, TextScrambleLab, TextTransitionMode};
