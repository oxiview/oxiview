//! Owned clipboard, panel, menu, drop, and window appearance messages.
//! The window thread submits requests; backends report completion through events.

use crate::RequestId;
use oxiview_base::{Point, Rect};
use std::path::PathBuf;

/// Desktop services implemented by a backend. The default declares no support.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each desktop service is an independent backend capability."
)]
pub struct DesktopCapabilities {
    /// Reads and writes UTF-8 text and PNG clipboard representations.
    pub rich_clipboard: bool,
    /// Opens a folder picker.
    pub open_folders: bool,
    /// Opens a file picker that permits multiple selections.
    pub open_multiple_files: bool,
    /// Installs window menus and reports item activation.
    pub menus: bool,
    /// Accepts dropped file paths.
    pub file_drop: bool,
    /// Accepts dropped text.
    pub text_drop: bool,
    /// Starts outbound drags carrying file paths or text.
    pub drag_source: bool,
    /// Supports extending content into the title bar and configuring its drag regions.
    pub extended_title_bar: bool,
    /// Supports a sidebar window material.
    pub window_material: bool,
    /// Supports setting the native cursor over a window's content.
    pub pointer_cursor: bool,
}

impl DesktopCapabilities {
    /// Declares support for every desktop service.
    pub const fn all() -> Self {
        Self {
            rich_clipboard: true,
            open_folders: true,
            open_multiple_files: true,
            menus: true,
            file_drop: true,
            text_drop: true,
            drag_source: true,
            extended_title_bar: true,
            window_material: true,
            pointer_cursor: true,
        }
    }
}

/// System pointer cursor requested for a window's content.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PointerCursor {
    /// Allow the platform's default cursor.
    #[default]
    Default,
    /// Indicate that the target does not allow the action.
    NotAllowed,
    /// Indicate a text insertion or selection target.
    Text,
    /// Indicate a target with a primary click Action.
    Hand,
}

/// A desktop operation and the identity used for its reply on the same window.
/// Panel replies can follow user interaction. Destroying the window retires
/// outstanding requests.
#[derive(Clone, Debug, PartialEq)]
pub struct DesktopRequest {
    /// Application-assigned identity.
    pub id: RequestId,
    /// Operation to perform.
    pub command: DesktopCommand,
}

/// Desktop operations requested by a window.
#[derive(Clone, Debug, PartialEq)]
pub enum DesktopCommand {
    /// Replace this window's menus. An empty list removes them.
    SetMenu(Vec<Menu>),
    /// Replace the types of drop this window accepts.
    SetDropAcceptance(DropAcceptance),
    /// Set the window's title bar and material.
    SetWindowChrome(WindowChrome),
    /// Set drag regions for custom artwork in the extended title bar.
    /// Requires [`DesktopCapabilities::extended_title_bar`]. `None` restores
    /// default native title-bar dragging. `Some` with an empty list disables
    /// dragging from the custom artwork. Rectangles use top-left-origin logical
    /// content coordinates. The backend clips them to the eligible title-bar
    /// area and excludes native window buttons. Invalid rectangles fail the
    /// request without changing the setting.
    SetTitleBarDragRegions(Option<Vec<Rect>>),
    /// Read the available text and PNG representations.
    ReadClipboard,
    /// Replace the clipboard with the supplied representations. Empty contents clear it.
    WriteClipboard(ClipboardContents),
    /// Open a picker. The application owns file system access to its paths.
    OpenPanel(OpenPanelKind),
    /// Start a drag carrying the supplied file paths or text.
    /// An applied response acknowledges the start. The source receives a
    /// [`DesktopEvent::DragEnded`] with the same request identity when it ends.
    BeginDrag(DropPayload),
}

/// Checks that every drag region has finite, ordered edges and finite extents.
/// Zero-width and zero-height rectangles are valid.
pub fn valid_title_bar_drag_regions(regions: &[Rect]) -> bool {
    regions.iter().all(|rect| {
        let [left, top, right, bottom] = rect.edges();
        [left, top, right, bottom].into_iter().all(f64::is_finite)
            && left <= right
            && top <= bottom
            && (right - left).is_finite()
            && (bottom - top).is_finite()
    })
}

/// Desktop request completion or native input delivered to one window.
#[derive(Clone, Debug, PartialEq)]
pub enum DesktopEvent {
    /// Completion of a desktop request.
    Response {
        /// Identity supplied with the request.
        id: RequestId,
        /// Operation result or failure.
        result: Result<DesktopResponse, DesktopError>,
    },
    /// The user activated an enabled menu item.
    MenuActivated(MenuItemId),
    /// The user dropped one or more accepted representations.
    Dropped {
        /// Top-left-origin logical coordinates relative to the content view.
        position: Point,
        /// Accepted paths and text from the drop.
        payload: DropPayload,
    },
    /// A drag ended on the source window after its start was acknowledged.
    DragEnded {
        /// Identity supplied with the drag request.
        id: RequestId,
        /// Whether a target accepted the drop.
        dropped: bool,
    },
}

/// A desktop operation's successful result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DesktopResponse {
    /// The requested update was applied.
    Applied,
    /// Current clipboard representations.
    Clipboard(ClipboardContents),
    /// Selected paths, or the absence of a selection if the user canceled.
    Panel(Option<Vec<PathBuf>>),
}

/// A desktop operation's failure.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum DesktopError {
    /// The backend does not implement the requested operation.
    #[error("desktop operation is unsupported")]
    Unsupported,
    /// The native service failed.
    #[error("desktop operation failed: {0}")]
    Failed(String),
}

/// Available text and PNG representations on the clipboard.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClipboardContents {
    /// Plain UTF-8 text.
    pub text: Option<String>,
    /// Encoded PNG bytes.
    pub png: Option<Vec<u8>>,
}

/// Which paths the open panel lets the user select.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenPanelKind {
    /// Select one folder.
    Folder,
    /// Select one or more existing files.
    MultipleFiles,
}

/// A top-level window menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Menu {
    /// Title shown in the menu bar.
    pub title: String,
    /// Items in display order.
    pub items: Vec<MenuItem>,
}

/// Application-assigned action identity within a window's menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MenuItemId(pub u64);

/// An entry in a native menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuItem {
    /// An item that can emit a menu activation.
    Action {
        /// Identity reported when activated.
        id: MenuItemId,
        /// User-visible label.
        title: String,
        /// Whether the user can activate the item.
        enabled: bool,
    },
    /// A visual separator.
    Separator,
}

/// Which drop representations a window accepts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DropAcceptance {
    /// Accept file paths.
    pub files: bool,
    /// Accept plain text.
    pub text: bool,
}

/// File and text representations carried by a drag or drop.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DropPayload {
    /// Dropped file paths, in source order.
    pub files: Vec<PathBuf>,
    /// Dropped plain text.
    pub text: Option<String>,
}

/// Native title bar and background treatment requested for a window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WindowChrome {
    /// Title bar treatment.
    pub title_bar: TitleBarStyle,
    /// Window background treatment.
    pub material: WindowMaterial,
}

/// How window content relates to the native title bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[must_use]
pub enum TitleBarStyle {
    /// Use the ordinary native title bar.
    #[default]
    System,
    /// Extend window content into the title bar.
    Extended,
}

/// Native window background treatment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WindowMaterial {
    /// Use an opaque window background.
    #[default]
    Opaque,
    /// Use the system's sidebar material.
    Sidebar,
}
