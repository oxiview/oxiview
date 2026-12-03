//! Native retained controls and virtual collections.
//!
//! The default features include all standard controls. A downstream dependency can set
//! `default-features = false` and enable `button`, `toggle`, `segmented`, `tabs`, `text-field`,
//! `scrollbar`, `split-pane`, `collection`, `icon`, `tree`, `overlay`, or `productivity` individually.
//! The Linear Precision theme includes rules for the enabled controls. Mounting a visual control installs the fallback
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
#[cfg(feature = "overlay")]
pub mod overlay;
#[cfg(feature = "productivity")]
pub mod productivity;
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
#[cfg_attr(feature = "productivity", path = "productivity/theme.rs")]
#[cfg_attr(
    all(feature = "overlay", not(feature = "productivity")),
    path = "overlay/theme.rs"
)]
#[cfg_attr(not(feature = "overlay"), path = "controls/theme.rs")]
pub mod theme;

#[cfg(feature = "collection")]
pub use collection::{
    CellKey, CellSelection, CollectionError, ListAnchor, ListRow, MountStats, RowOrderChange,
    TableColumn, TableItem, TableMountStats, TableViewport, VirtualList, VirtualTable,
};
#[cfg(feature = "button")]
pub use controls::{Button, keycap};
#[cfg(feature = "toggle")]
pub use controls::{FilterChip, RadioGroup, RadioOption, RadioOrientation, Toggle, ToggleKind};
#[cfg(feature = "text-field")]
pub use controls::{NumberInput, TextArea, TextField};
#[cfg(feature = "scrollbar")]
pub use controls::{ScrollArea, ScrollViewport, Scrollbar, ScrollbarAxis, ScrollbarMetrics};
#[cfg(feature = "segmented")]
pub use controls::{SegmentOption, Segmented};
#[cfg(feature = "split-pane")]
pub use controls::{SplitAxis, SplitPane};
#[cfg(feature = "tabs")]
pub use controls::{TabItem, TabOrientation, TabStyleVariant, Tabs};
#[cfg(feature = "tree")]
pub use controls::{TreeNode, TreeView};
#[cfg(feature = "icon")]
pub use icon::{Icon, IconName, IconTone, icon};

#[cfg(feature = "overlay")]
pub use overlay::{ContextMenu, DropdownMenu, MenuEntry, Select, SelectOption, Tooltip};
#[cfg(feature = "productivity")]
pub use productivity::{
    CommandItem, CommandPalette, Dialog, Progress, Slider, ToastHost, ToastId, ToastQueue,
    ToastSpec, ToastTone,
};
