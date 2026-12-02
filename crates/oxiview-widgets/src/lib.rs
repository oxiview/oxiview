//! Native retained controls and virtual collections.
//!
//! The default features include all standard controls. A downstream dependency can set
//! `default-features = false` and enable `button`, `toggle`, `segmented`, `tabs`, `text-field`,
//! `scrollbar`, `split-pane`, `collection`, or `icon` individually. The Linear Precision theme includes
//! rules for the enabled controls. Mounting a visual control installs the fallback
//! theme when the tree does not already have one. `oxiview_widgets::theme::install_theme`
//! is available for eager installation. The `button` feature also supplies keycaps,
//! and `toggle` supplies multi-select filter chips.

#[cfg(feature = "collection")]
pub mod collection;
#[cfg(any(
    feature = "button",
    feature = "toggle",
    feature = "segmented",
    feature = "tabs",
    feature = "text-field",
    feature = "scrollbar",
    feature = "split-pane",
))]
pub mod controls;
#[cfg(any(feature = "button", feature = "text-field", feature = "icon"))]
#[path = "controls/glyph.rs"]
mod glyph;
#[cfg(feature = "icon")]
pub mod icon;
#[cfg(any(
    feature = "button",
    feature = "toggle",
    feature = "segmented",
    feature = "tabs",
    feature = "text-field",
    feature = "scrollbar",
    feature = "split-pane",
    feature = "icon",
))]
#[path = "controls/theme.rs"]
pub mod theme;

#[cfg(feature = "toggle")]
pub use controls::FilterChip;
#[cfg(feature = "button")]
pub use controls::keycap;
#[cfg(feature = "segmented")]
pub use controls::{SegmentOption, Segmented};
#[cfg(feature = "split-pane")]
pub use controls::{SplitAxis, SplitPane};
#[cfg(feature = "tabs")]
pub use controls::{TabItem, TabOrientation, TabStyleVariant, Tabs};
#[cfg(feature = "icon")]
pub use icon::{Icon, IconName, IconTone, icon};
