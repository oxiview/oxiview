//! Owned, serde-serializable schema types mirroring platform window events and metadata.
//!
//! Coordinates use top-left-origin logical window points unless named as physical pixels;
//! timestamps use integer microseconds on the backend monotonic clock; colors use straight sRGB.

use serde::{Deserialize, Serialize};

/// Window content dimensions in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordedSize {
    /// Width in physical pixels.
    pub width: u32,
    /// Height in physical pixels.
    pub height: u32,
}

/// Effective light or dark system appearance mirrored for serialization.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordedSystemAppearance {
    /// Light appearance.
    Light,
    /// Dark appearance.
    Dark,
}

/// Owned system preferences snapshot mirrored for serialization.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RecordedSystemPreferences {
    /// Effective system appearance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appearance: Option<RecordedSystemAppearance>,
    /// System accent color as straight sRGB `[r, g, b, a]` channels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent_color: Option<[f32; 4]>,
    /// Whether to increase contrast.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub increased_contrast: Option<bool>,
    /// Whether to reduce motion.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reduced_motion: Option<bool>,
    /// Finite positive multiplier for logical font sizes, independent of display scale.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_scale: Option<f64>,
}

/// Initial window metadata captured when recording begins.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RecordedWindow {
    /// Event-loop-local window identity (`WindowId::as_u64()`).
    pub id: u64,
    /// Initial content dimensions in physical pixels.
    pub initial_size: RecordedSize,
    /// Initial physical pixels per logical unit.
    pub scale_factor: f64,
    /// Initial system preferences snapshot for this window.
    pub initial_preferences: RecordedSystemPreferences,
}

/// Platform-neutral pointer button mirrored for serialization.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "button", content = "code", rename_all = "snake_case")]
pub enum RecordedPointerButton {
    /// Primary button.
    Primary,
    /// Secondary button.
    Secondary,
    /// Middle button.
    Middle,
    /// Numbered auxiliary button.
    Other(u16),
}

/// Momentum producer for a continuous scroll stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordedScrollMomentum {
    /// Native adapter delivers phased momentum.
    Native,
    /// Framework estimates and decays velocity.
    Framework,
    /// Movement ends with the direct gesture.
    None,
}

/// Phase of a continuous scroll stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "phase", content = "momentum", rename_all = "snake_case")]
pub enum RecordedScrollPhase {
    /// Starts a new direct scroll gesture.
    Begin(RecordedScrollMomentum),
    /// Updates the direct gesture.
    Update,
    /// Ends direct input.
    End,
    /// Cancels the gesture without applying distance.
    Cancel,
    /// Starts native momentum.
    MomentumBegin,
    /// Delivers native momentum distance.
    MomentumUpdate,
    /// Ends native momentum.
    MomentumEnd,
}

/// Logical key identity for shortcut resolution.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum RecordedLogicalKey {
    /// Named control key persisted via `KeyCode::name()`.
    Named(String),
    /// Layout-produced shortcut character normalized to lowercase.
    Character(String),
    /// No logical identity available.
    Unidentified,
}

/// Modifier key flags held at capture time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Modifier keys report four independent flag bits."
)]
pub struct RecordedKeyModifiers {
    /// Shift key held.
    pub shift: bool,
    /// Control key held.
    pub control: bool,
    /// Alt / Option key held.
    pub alt: bool,
    /// Meta / Command key held.
    pub meta: bool,
}

/// UTF-8 byte range mirrored for serialization.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordedRange {
    /// Inclusive start byte offset.
    pub start: usize,
    /// Exclusive end byte offset.
    pub end: usize,
}

/// Origin of a committed text edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordedTextCommitKind {
    /// Direct typing.
    Typing,
    /// Input-method confirmation.
    Composition,
}

/// Semantic text editing command mirrored for serialization.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum RecordedTextEditingCommand {
    /// Move visually left.
    MoveLeft {
        /// Extend the selection from its anchor.
        select: bool,
    },
    /// Move visually right.
    MoveRight {
        /// Extend the selection from its anchor.
        select: bool,
    },
    /// Move to the preceding visual line.
    MoveUp {
        /// Extend the selection from its anchor.
        select: bool,
    },
    /// Move to the next visual line.
    MoveDown {
        /// Extend the selection from its anchor.
        select: bool,
    },
    /// Move left a word.
    MoveWordLeft {
        /// Extend the selection from its anchor.
        select: bool,
    },
    /// Move right a word.
    MoveWordRight {
        /// Extend the selection from its anchor.
        select: bool,
    },
    /// Move to the beginning of the line.
    MoveLineStart {
        /// Extend the selection from its anchor.
        select: bool,
    },
    /// Move to the end of the line.
    MoveLineEnd {
        /// Extend the selection from its anchor.
        select: bool,
    },
    /// Move to the beginning of the document.
    MoveDocumentStart {
        /// Extend the selection from its anchor.
        select: bool,
    },
    /// Move to the end of the document.
    MoveDocumentEnd {
        /// Extend the selection from its anchor.
        select: bool,
    },
    /// Delete the selection or the preceding grapheme.
    DeleteBackward,
    /// Delete the selection or the following grapheme.
    DeleteForward,
    /// Delete the selection or the preceding word.
    DeleteWordBackward,
    /// Delete the selection or the following word.
    DeleteWordForward,
    /// Delete the selection or text back to the beginning of the line.
    DeleteToLineStart,
    /// Delete the selection or text to the end of the line.
    DeleteToLineEnd,
    /// Insert a line break.
    InsertNewline,
}

/// Owned text-input editing callback mirrored for serialization.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum RecordedTextInputEdit {
    /// Start or update inline IME preedit.
    SetMarked {
        /// UTF-8 byte range replaced in the preceding presentation.
        range: RecordedRange,
        /// Replacement marked text.
        text: String,
        /// Selection relative to the replacement's UTF-8 bytes.
        selection: RecordedRange,
    },
    /// Commit a text replacement.
    Commit {
        /// UTF-8 byte range replaced in the preceding presentation.
        range: RecordedRange,
        /// Confirmed text.
        text: String,
        /// Distinguishes ordinary typing from IME confirmation.
        kind: RecordedTextCommitKind,
    },
    /// Cancel active inline preedit.
    Cancel,
    /// Execute a semantic text editing command.
    Command(RecordedTextEditingCommand),
}

/// Semantic edit action routed from a menu bar or responder chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordedEditAction {
    /// Copy selection to clipboard.
    Copy,
    /// Cut selection to clipboard.
    Cut,
    /// Paste clipboard text.
    Paste,
    /// Select all text.
    SelectAll,
    /// Undo last committed edit.
    Undo,
    /// Redo last undone edit.
    Redo,
}

/// Successful plain-text clipboard reply mirrored for serialization.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum RecordedClipboardResult {
    /// Clipboard read succeeded with optional UTF-8 text.
    Read {
        /// Plain text returned by the clipboard, if any.
        text: Option<String>,
    },
    /// Clipboard write succeeded.
    Written,
    /// Clipboard request failed.
    Error {
        /// Owned failure description.
        message: String,
    },
}

/// Single-file panel reply mirrored for serialization.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum RecordedFilePanelResult {
    /// User selected a path (UTF-8 lossy representation for cross-platform JSON).
    Selected {
        /// Selected file path.
        path: String,
    },
    /// User cancelled the file panel.
    Cancelled,
    /// File panel failed.
    Error {
        /// Owned failure description.
        message: String,
    },
}

/// Framework-owned serializable mirror of [`oxiview_platform::WindowEvent`].
///
/// Pointer coordinates and scroll deltas use top-left-origin logical window points.
/// Resize dimensions use physical pixels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RecordedEvent {
    /// Pointer motion in logical content coordinates.
    PointerMoved {
        /// Logical X coordinate.
        x: f64,
        /// Logical Y coordinate.
        y: f64,
    },
    /// Pointer button transition in logical content coordinates.
    PointerButton {
        /// Changed pointer button.
        button: RecordedPointerButton,
        /// `true` on press, `false` on release.
        pressed: bool,
        /// Logical X coordinate.
        x: f64,
        /// Logical Y coordinate.
        y: f64,
    },
    /// Pointer left the window's content area.
    PointerLeft,
    /// System interrupted pointer delivery without a normal button release.
    PointerInterrupted,
    /// Discrete wheel step in logical content coordinates.
    Wheel {
        /// Logical pointer X coordinate.
        x: f64,
        /// Logical pointer Y coordinate.
        y: f64,
        /// Horizontal scroll delta in logical points (positive right).
        delta_x: f64,
        /// Vertical scroll delta in logical points (positive down).
        delta_y: f64,
    },
    /// Continuous scroll gesture or momentum phase in logical content coordinates.
    Scroll {
        /// Logical pointer X coordinate.
        x: f64,
        /// Logical pointer Y coordinate.
        y: f64,
        /// Horizontal scroll delta in logical points (positive right).
        delta_x: f64,
        /// Vertical scroll delta in logical points (positive down).
        delta_y: f64,
        /// Gesture or momentum phase.
        phase: RecordedScrollPhase,
    },
    /// Physical and logical keyboard key transition.
    Key {
        /// Stable physical key name from `KeyCode::name()`.
        code: String,
        /// Logical key identity.
        logical: RecordedLogicalKey,
        /// Modifiers held at capture.
        modifiers: RecordedKeyModifiers,
        /// `true` on press, `false` on release.
        pressed: bool,
        /// `true` for key repeat presses.
        repeat: bool,
    },
    /// Native text input or IME composition callback.
    TextInput {
        /// Text input focus lifetime identity (`TextInputSession.0`).
        session: u64,
        /// Input-state revision.
        revision: u64,
        /// Arrival sequence within the session.
        sequence: u64,
        /// Text edit operation.
        edit: RecordedTextInputEdit,
    },
    /// Window input activation changed.
    ActivationChanged {
        /// Whether the window is now active.
        active: bool,
    },
    /// Window visibility changed.
    VisibilityChanged {
        /// Whether the window is now visible.
        visible: bool,
    },
    /// System preferences changed.
    PreferencesChanged {
        /// Updated preferences snapshot.
        preferences: RecordedSystemPreferences,
    },
    /// Window physical size and/or display scale factor changed.
    Resized {
        /// New content width in physical pixels.
        width: u32,
        /// New content height in physical pixels.
        height: u32,
        /// Finite positive physical pixels per logical unit.
        scale_factor: f64,
    },
    /// Semantic edit action from menu bar or responder chain.
    EditAction {
        /// Requested edit action.
        action: RecordedEditAction,
    },
    /// Reply to a plain-text clipboard request.
    Clipboard {
        /// Request identity (`RequestId.0`).
        request_id: u64,
        /// Clipboard reply payload.
        result: RecordedClipboardResult,
    },
    /// Reply to a single-file panel request.
    FilePanel {
        /// Request identity (`RequestId.0`).
        request_id: u64,
        /// File panel reply payload.
        result: RecordedFilePanelResult,
    },
    /// Explicit system redraw request.
    RedrawRequested,
    /// User or system close request.
    CloseRequested,
    /// Fallback for unmapped or future `#[non_exhaustive]` `WindowEvent` variants.
    Unsupported {
        /// Diagnostic variant name captured during recording.
        kind: String,
    },
}

/// One timestamped recorded event targeting a specific window.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RecordedEventEntry {
    /// Target window identity (`WindowId::as_u64()`).
    pub window_id: u64,
    /// Monotonic backend clock timestamp in microseconds.
    pub timestamp_us: u64,
    /// Recorded event payload.
    pub event: RecordedEvent,
}
