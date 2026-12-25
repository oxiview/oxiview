//! Core Luminous Precision chrome and tactile interactive controls.

pub mod button;
pub mod command_palette;
pub mod dock;
pub mod morph_dialog;
pub mod primitives;
pub mod scroll_area;
pub mod segmented;

pub use button::{ButtonVariant, LuminousButton};
pub use command_palette::{LuminousCommandItem, OpticalCommandPalette};
pub use dock::{DockItem, OpticalDock};
pub use morph_dialog::FlipMorphDialog;
pub use primitives::{LuminousKeycap, SquishSwitch, StatusCapsule, StatusTone};
pub use scroll_area::LuminousScrollArea;
pub use segmented::{DualSpeedSegmented, LuminousSegmentOption};
