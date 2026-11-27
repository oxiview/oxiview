//! Native retained controls and virtual collections.
//!
//! The default features include all standard controls. A downstream dependency can set
//! `default-features = false` and enable `button`, `toggle`, `segmented`, `text-field`,
//! `scrollbar`, or `collection` individually. Each visual control includes its own
//! Linear Precision theme fragment. Mounting a visual control ensures that fallback
//! theme when the tree does not already have one. `oxiview_widgets::controls::install_theme`
//! remains available for eager installation.

#[cfg(feature = "collection")]
pub mod collection;
#[cfg(any(
    feature = "button",
    feature = "toggle",
    feature = "segmented",
    feature = "text-field",
    feature = "scrollbar",
))]
pub mod controls;
