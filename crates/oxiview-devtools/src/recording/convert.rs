//! Conversions between [`oxiview_platform`] event types and [`super::schema`] types.
//!
//! Unmapped or future `#[non_exhaustive]` variants degrade cleanly into
//! [`RecordedEvent::Unsupported`] during recording rather than panicking.

use super::schema::{
    RecordedClipboardResult, RecordedEditAction, RecordedEvent, RecordedFilePanelResult,
    RecordedKeyModifiers, RecordedLogicalKey, RecordedPointerButton, RecordedRange,
    RecordedScrollMomentum, RecordedScrollPhase, RecordedSize, RecordedSystemAppearance,
    RecordedSystemPreferences, RecordedTextCommitKind, RecordedTextEditingCommand,
    RecordedTextInputEdit,
};
use oxiview_base::Color;
use oxiview_platform::{
    ClipboardResponse, EditAction, KeyCode, KeyModifiers, LogicalKey, PhysicalSize, PointerButton,
    ScrollMomentum, ScrollPhase, SystemAppearance, SystemPreferences, TextCommitKind,
    TextEditingCommand, TextInputEdit, TextInputEvent, TextInputSession, WindowEvent,
};
use std::{ops::Range, path::PathBuf, time::Duration};

impl From<PhysicalSize> for RecordedSize {
    fn from(size: PhysicalSize) -> Self {
        Self {
            width: size.width,
            height: size.height,
        }
    }
}

impl From<RecordedSize> for PhysicalSize {
    fn from(size: RecordedSize) -> Self {
        Self {
            width: size.width,
            height: size.height,
        }
    }
}

impl From<SystemPreferences> for RecordedSystemPreferences {
    fn from(prefs: SystemPreferences) -> Self {
        Self {
            appearance: prefs.appearance.and_then(|appearance| match appearance {
                SystemAppearance::Light => Some(RecordedSystemAppearance::Light),
                SystemAppearance::Dark => Some(RecordedSystemAppearance::Dark),
                _ => None,
            }),
            accent_color: prefs.accent_color.map(Color::to_srgb),
            increased_contrast: prefs.increased_contrast,
            reduced_motion: prefs.reduced_motion,
            text_scale: prefs.text_scale,
        }
    }
}

impl From<RecordedSystemPreferences> for SystemPreferences {
    fn from(prefs: RecordedSystemPreferences) -> Self {
        Self {
            appearance: prefs.appearance.map(|appearance| match appearance {
                RecordedSystemAppearance::Light => SystemAppearance::Light,
                RecordedSystemAppearance::Dark => SystemAppearance::Dark,
            }),
            accent_color: prefs.accent_color.map(Color::from_srgb),
            increased_contrast: prefs.increased_contrast,
            reduced_motion: prefs.reduced_motion,
            text_scale: prefs.text_scale,
        }
    }
}

impl From<RecordedPointerButton> for PointerButton {
    fn from(button: RecordedPointerButton) -> Self {
        match button {
            RecordedPointerButton::Primary => Self::Primary,
            RecordedPointerButton::Secondary => Self::Secondary,
            RecordedPointerButton::Middle => Self::Middle,
            RecordedPointerButton::Other(code) => Self::Other(code),
        }
    }
}

impl From<RecordedScrollMomentum> for ScrollMomentum {
    fn from(momentum: RecordedScrollMomentum) -> Self {
        match momentum {
            RecordedScrollMomentum::Native => Self::Native,
            RecordedScrollMomentum::Framework => Self::Framework,
            RecordedScrollMomentum::None => Self::None,
        }
    }
}

impl From<RecordedScrollPhase> for ScrollPhase {
    fn from(phase: RecordedScrollPhase) -> Self {
        match phase {
            RecordedScrollPhase::Begin(momentum) => Self::Begin(momentum.into()),
            RecordedScrollPhase::Update => Self::Update,
            RecordedScrollPhase::End => Self::End,
            RecordedScrollPhase::Cancel => Self::Cancel,
            RecordedScrollPhase::MomentumBegin => Self::MomentumBegin,
            RecordedScrollPhase::MomentumUpdate => Self::MomentumUpdate,
            RecordedScrollPhase::MomentumEnd => Self::MomentumEnd,
        }
    }
}

impl From<KeyModifiers> for RecordedKeyModifiers {
    fn from(modifiers: KeyModifiers) -> Self {
        Self {
            shift: modifiers.shift,
            control: modifiers.control,
            alt: modifiers.alt,
            meta: modifiers.meta,
        }
    }
}

impl From<RecordedKeyModifiers> for KeyModifiers {
    fn from(modifiers: RecordedKeyModifiers) -> Self {
        Self {
            shift: modifiers.shift,
            control: modifiers.control,
            alt: modifiers.alt,
            meta: modifiers.meta,
        }
    }
}

impl From<Range<usize>> for RecordedRange {
    fn from(range: Range<usize>) -> Self {
        Self {
            start: range.start,
            end: range.end,
        }
    }
}

impl From<RecordedRange> for Range<usize> {
    fn from(range: RecordedRange) -> Self {
        range.start..range.end
    }
}

impl From<RecordedEditAction> for EditAction {
    fn from(action: RecordedEditAction) -> Self {
        match action {
            RecordedEditAction::Copy => Self::Copy,
            RecordedEditAction::Cut => Self::Cut,
            RecordedEditAction::Paste => Self::Paste,
            RecordedEditAction::SelectAll => Self::SelectAll,
            RecordedEditAction::Undo => Self::Undo,
            RecordedEditAction::Redo => Self::Redo,
        }
    }
}

impl From<RecordedClipboardResult> for Result<ClipboardResponse, String> {
    fn from(result: RecordedClipboardResult) -> Self {
        match result {
            RecordedClipboardResult::Read { text } => Ok(ClipboardResponse::Read(text)),
            RecordedClipboardResult::Written => Ok(ClipboardResponse::Written),
            RecordedClipboardResult::Error { message } => Err(message),
        }
    }
}

impl From<RecordedFilePanelResult> for Result<Option<PathBuf>, String> {
    fn from(result: RecordedFilePanelResult) -> Self {
        match result {
            RecordedFilePanelResult::Selected { path } => Ok(Some(PathBuf::from(path))),
            RecordedFilePanelResult::Cancelled => Ok(None),
            RecordedFilePanelResult::Error { message } => Err(message),
        }
    }
}

impl RecordedLogicalKey {
    /// Converts this recorded logical key back into a platform [`LogicalKey`].
    ///
    /// Unknown named key strings fall back to [`LogicalKey::Named(KeyCode::Unidentified)`].
    pub fn to_platform(&self) -> LogicalKey {
        match self {
            Self::Named(name) => {
                LogicalKey::Named(KeyCode::from_name(name).unwrap_or(KeyCode::Unidentified))
            }
            Self::Character(text) => LogicalKey::Character(text.clone()),
            Self::Unidentified => LogicalKey::Unidentified,
        }
    }
}

impl RecordedTextInputEdit {
    /// Builds a platform [`TextInputEvent`] at the given monotonic `timestamp`.
    pub fn into_platform_event(
        self,
        session: u64,
        revision: u64,
        sequence: u64,
        timestamp: Duration,
    ) -> TextInputEvent {
        let edit = match self {
            Self::SetMarked {
                range,
                text,
                selection,
            } => TextInputEdit::SetMarked {
                range: range.into(),
                text,
                selection: selection.into(),
            },
            Self::Commit { range, text, kind } => TextInputEdit::Commit {
                range: range.into(),
                text,
                kind: match kind {
                    RecordedTextCommitKind::Typing => TextCommitKind::Typing,
                    RecordedTextCommitKind::Composition => TextCommitKind::Composition,
                },
            },
            Self::Cancel => TextInputEdit::Cancel,
            Self::Command(command) => TextInputEdit::Command(command.to_platform()),
        };
        TextInputEvent {
            session: TextInputSession(session),
            revision,
            sequence,
            timestamp,
            edit,
        }
    }
}

impl RecordedTextEditingCommand {
    /// Converts this recorded command into a platform [`TextEditingCommand`].
    pub const fn to_platform(self) -> TextEditingCommand {
        match self {
            Self::MoveLeft { select } => TextEditingCommand::MoveLeft { select },
            Self::MoveRight { select } => TextEditingCommand::MoveRight { select },
            Self::MoveUp { select } => TextEditingCommand::MoveUp { select },
            Self::MoveDown { select } => TextEditingCommand::MoveDown { select },
            Self::MoveWordLeft { select } => TextEditingCommand::MoveWordLeft { select },
            Self::MoveWordRight { select } => TextEditingCommand::MoveWordRight { select },
            Self::MoveLineStart { select } => TextEditingCommand::MoveLineStart { select },
            Self::MoveLineEnd { select } => TextEditingCommand::MoveLineEnd { select },
            Self::MoveDocumentStart { select } => TextEditingCommand::MoveDocumentStart { select },
            Self::MoveDocumentEnd { select } => TextEditingCommand::MoveDocumentEnd { select },
            Self::DeleteBackward => TextEditingCommand::DeleteBackward,
            Self::DeleteForward => TextEditingCommand::DeleteForward,
            Self::DeleteWordBackward => TextEditingCommand::DeleteWordBackward,
            Self::DeleteWordForward => TextEditingCommand::DeleteWordForward,
            Self::DeleteToLineStart => TextEditingCommand::DeleteToLineStart,
            Self::DeleteToLineEnd => TextEditingCommand::DeleteToLineEnd,
            Self::InsertNewline => TextEditingCommand::InsertNewline,
        }
    }
}

pub(super) fn duration_to_micros(duration: Duration) -> u64 {
    u64::try_from(duration.as_micros()).unwrap_or(u64::MAX)
}

/// Converts a platform [`WindowEvent`] into `(timestamp_us, RecordedEvent)`.
///
/// Returns `None` for internal scheduling/lifecycle events (`Frame`, `ScaleFactorChanged`,
/// `Wake`, `PresentationReady`, `Destroyed`) that are not recorded as input events.
pub(super) fn map_window_event(
    event: &WindowEvent,
    fallback_now: Duration,
) -> Option<(u64, RecordedEvent)> {
    match event {
        WindowEvent::Frame { .. }
        | WindowEvent::ScaleFactorChanged { .. }
        | WindowEvent::Wake
        | WindowEvent::PresentationReady
        | WindowEvent::Destroyed => None,
        _ => Some(
            map_pointer_or_keyboard_event(event)
                .unwrap_or_else(|| map_window_or_service_event(event, fallback_now)),
        ),
    }
}

fn map_pointer_or_keyboard_event(event: &WindowEvent) -> Option<(u64, RecordedEvent)> {
    match event {
        WindowEvent::PointerMoved {
            position,
            timestamp,
        } => Some((
            duration_to_micros(*timestamp),
            RecordedEvent::PointerMoved {
                x: position.x(),
                y: position.y(),
            },
        )),
        WindowEvent::PointerButton {
            button,
            pressed,
            position,
            timestamp,
        } => Some((
            duration_to_micros(*timestamp),
            map_pointer_button(*button, *pressed, position.x(), position.y()),
        )),
        WindowEvent::PointerLeft { timestamp } => {
            Some((duration_to_micros(*timestamp), RecordedEvent::PointerLeft))
        }
        WindowEvent::PointerInterrupted { timestamp } => Some((
            duration_to_micros(*timestamp),
            RecordedEvent::PointerInterrupted,
        )),
        WindowEvent::Wheel {
            position,
            delta_x,
            delta_y,
            timestamp,
        } => Some((
            duration_to_micros(*timestamp),
            RecordedEvent::Wheel {
                x: position.x(),
                y: position.y(),
                delta_x: *delta_x,
                delta_y: *delta_y,
            },
        )),
        WindowEvent::Scroll {
            position,
            delta_x,
            delta_y,
            phase,
            timestamp,
        } => Some((
            duration_to_micros(*timestamp),
            map_scroll(position.x(), position.y(), *delta_x, *delta_y, *phase),
        )),
        WindowEvent::Key {
            code,
            logical,
            modifiers,
            pressed,
            repeat,
            timestamp,
        } => Some((
            duration_to_micros(*timestamp),
            map_key(*code, logical, *modifiers, *pressed, *repeat),
        )),
        WindowEvent::TextInput(input) => {
            Some((duration_to_micros(input.timestamp), map_text_input(input)))
        }
        WindowEvent::EditAction { action, timestamp } => {
            Some((duration_to_micros(*timestamp), map_edit_action(*action)))
        }
        _ => None,
    }
}

fn map_window_or_service_event(
    event: &WindowEvent,
    fallback_now: Duration,
) -> (u64, RecordedEvent) {
    match event {
        WindowEvent::ActivationChanged { active, timestamp } => (
            duration_to_micros(*timestamp),
            RecordedEvent::ActivationChanged { active: *active },
        ),
        WindowEvent::VisibilityChanged { visible, timestamp } => (
            duration_to_micros(*timestamp),
            RecordedEvent::VisibilityChanged { visible: *visible },
        ),
        WindowEvent::Clipboard { id, result } => (
            duration_to_micros(fallback_now),
            map_clipboard(id.0, result),
        ),
        WindowEvent::FilePanel { id, result } => (
            duration_to_micros(fallback_now),
            map_file_panel(id.0, result),
        ),
        WindowEvent::PreferencesChanged { preferences } => (
            duration_to_micros(fallback_now),
            RecordedEvent::PreferencesChanged {
                preferences: (*preferences).into(),
            },
        ),
        WindowEvent::Resized {
            physical_size,
            scale_factor,
            ..
        } => (
            duration_to_micros(fallback_now),
            RecordedEvent::Resized {
                width: physical_size.width,
                height: physical_size.height,
                scale_factor: *scale_factor,
            },
        ),
        WindowEvent::RedrawRequested => (
            duration_to_micros(fallback_now),
            RecordedEvent::RedrawRequested,
        ),
        WindowEvent::CloseRequested => (
            duration_to_micros(fallback_now),
            RecordedEvent::CloseRequested,
        ),
        WindowEvent::NativeViewFocusChanged { .. } => (
            duration_to_micros(fallback_now),
            RecordedEvent::Unsupported {
                kind: "NativeViewFocusChanged".to_owned(),
            },
        ),
        WindowEvent::Desktop(_) => (
            duration_to_micros(fallback_now),
            RecordedEvent::Unsupported {
                kind: "Desktop".to_owned(),
            },
        ),
        _ => (
            duration_to_micros(fallback_now),
            RecordedEvent::Unsupported {
                kind: "UnknownWindowEvent".to_owned(),
            },
        ),
    }
}

fn map_pointer_button(button: PointerButton, pressed: bool, x: f64, y: f64) -> RecordedEvent {
    let button = match button {
        PointerButton::Primary => RecordedPointerButton::Primary,
        PointerButton::Secondary => RecordedPointerButton::Secondary,
        PointerButton::Middle => RecordedPointerButton::Middle,
        PointerButton::Other(code) => RecordedPointerButton::Other(code),
        _ => {
            return RecordedEvent::Unsupported {
                kind: "UnknownPointerButton".to_owned(),
            };
        }
    };
    RecordedEvent::PointerButton {
        button,
        pressed,
        x,
        y,
    }
}

fn map_scroll(x: f64, y: f64, delta_x: f64, delta_y: f64, phase: ScrollPhase) -> RecordedEvent {
    let phase = match phase {
        ScrollPhase::Begin(momentum) => match momentum {
            ScrollMomentum::Native => RecordedScrollPhase::Begin(RecordedScrollMomentum::Native),
            ScrollMomentum::Framework => {
                RecordedScrollPhase::Begin(RecordedScrollMomentum::Framework)
            }
            ScrollMomentum::None => RecordedScrollPhase::Begin(RecordedScrollMomentum::None),
            _ => {
                return RecordedEvent::Unsupported {
                    kind: "UnknownScrollMomentum".to_owned(),
                };
            }
        },
        ScrollPhase::Update => RecordedScrollPhase::Update,
        ScrollPhase::End => RecordedScrollPhase::End,
        ScrollPhase::Cancel => RecordedScrollPhase::Cancel,
        ScrollPhase::MomentumBegin => RecordedScrollPhase::MomentumBegin,
        ScrollPhase::MomentumUpdate => RecordedScrollPhase::MomentumUpdate,
        ScrollPhase::MomentumEnd => RecordedScrollPhase::MomentumEnd,
        _ => {
            return RecordedEvent::Unsupported {
                kind: "UnknownScrollPhase".to_owned(),
            };
        }
    };
    RecordedEvent::Scroll {
        x,
        y,
        delta_x,
        delta_y,
        phase,
    }
}

fn map_key(
    code: KeyCode,
    logical: &LogicalKey,
    modifiers: KeyModifiers,
    pressed: bool,
    repeat: bool,
) -> RecordedEvent {
    let logical = match logical {
        LogicalKey::Named(named) => RecordedLogicalKey::Named(named.name().to_owned()),
        LogicalKey::Character(text) => RecordedLogicalKey::Character(text.clone()),
        LogicalKey::Unidentified => RecordedLogicalKey::Unidentified,
        _ => {
            return RecordedEvent::Unsupported {
                kind: "UnknownLogicalKey".to_owned(),
            };
        }
    };
    RecordedEvent::Key {
        code: code.name().to_owned(),
        logical,
        modifiers: modifiers.into(),
        pressed,
        repeat,
    }
}

fn map_text_input(input: &TextInputEvent) -> RecordedEvent {
    let edit = match &input.edit {
        TextInputEdit::SetMarked {
            range,
            text,
            selection,
        } => RecordedTextInputEdit::SetMarked {
            range: range.clone().into(),
            text: text.clone(),
            selection: selection.clone().into(),
        },
        TextInputEdit::Commit { range, text, kind } => RecordedTextInputEdit::Commit {
            range: range.clone().into(),
            text: text.clone(),
            kind: match kind {
                TextCommitKind::Typing => RecordedTextCommitKind::Typing,
                TextCommitKind::Composition => RecordedTextCommitKind::Composition,
            },
        },
        TextInputEdit::Cancel => RecordedTextInputEdit::Cancel,
        TextInputEdit::Command(command) => match map_text_command(*command) {
            Some(recorded) => RecordedTextInputEdit::Command(recorded),
            None => {
                return RecordedEvent::Unsupported {
                    kind: "UnknownTextEditingCommand".to_owned(),
                };
            }
        },
        _ => {
            return RecordedEvent::Unsupported {
                kind: "UnknownTextInputEdit".to_owned(),
            };
        }
    };
    RecordedEvent::TextInput {
        session: input.session.0,
        revision: input.revision,
        sequence: input.sequence,
        edit,
    }
}

const fn map_text_command(command: TextEditingCommand) -> Option<RecordedTextEditingCommand> {
    Some(match command {
        TextEditingCommand::MoveLeft { select } => RecordedTextEditingCommand::MoveLeft { select },
        TextEditingCommand::MoveRight { select } => {
            RecordedTextEditingCommand::MoveRight { select }
        }
        TextEditingCommand::MoveUp { select } => RecordedTextEditingCommand::MoveUp { select },
        TextEditingCommand::MoveDown { select } => RecordedTextEditingCommand::MoveDown { select },
        TextEditingCommand::MoveWordLeft { select } => {
            RecordedTextEditingCommand::MoveWordLeft { select }
        }
        TextEditingCommand::MoveWordRight { select } => {
            RecordedTextEditingCommand::MoveWordRight { select }
        }
        TextEditingCommand::MoveLineStart { select } => {
            RecordedTextEditingCommand::MoveLineStart { select }
        }
        TextEditingCommand::MoveLineEnd { select } => {
            RecordedTextEditingCommand::MoveLineEnd { select }
        }
        TextEditingCommand::MoveDocumentStart { select } => {
            RecordedTextEditingCommand::MoveDocumentStart { select }
        }
        TextEditingCommand::MoveDocumentEnd { select } => {
            RecordedTextEditingCommand::MoveDocumentEnd { select }
        }
        TextEditingCommand::DeleteBackward => RecordedTextEditingCommand::DeleteBackward,
        TextEditingCommand::DeleteForward => RecordedTextEditingCommand::DeleteForward,
        TextEditingCommand::DeleteWordBackward => RecordedTextEditingCommand::DeleteWordBackward,
        TextEditingCommand::DeleteWordForward => RecordedTextEditingCommand::DeleteWordForward,
        TextEditingCommand::DeleteToLineStart => RecordedTextEditingCommand::DeleteToLineStart,
        TextEditingCommand::DeleteToLineEnd => RecordedTextEditingCommand::DeleteToLineEnd,
        TextEditingCommand::InsertNewline => RecordedTextEditingCommand::InsertNewline,
        _ => return None,
    })
}

fn map_edit_action(action: EditAction) -> RecordedEvent {
    let action = match action {
        EditAction::Copy => RecordedEditAction::Copy,
        EditAction::Cut => RecordedEditAction::Cut,
        EditAction::Paste => RecordedEditAction::Paste,
        EditAction::SelectAll => RecordedEditAction::SelectAll,
        EditAction::Undo => RecordedEditAction::Undo,
        EditAction::Redo => RecordedEditAction::Redo,
        _ => {
            return RecordedEvent::Unsupported {
                kind: "UnknownEditAction".to_owned(),
            };
        }
    };
    RecordedEvent::EditAction { action }
}

fn map_clipboard(request_id: u64, result: &Result<ClipboardResponse, String>) -> RecordedEvent {
    let result = match result {
        Ok(ClipboardResponse::Read(text)) => RecordedClipboardResult::Read { text: text.clone() },
        Ok(ClipboardResponse::Written) => RecordedClipboardResult::Written,
        Ok(_) => {
            return RecordedEvent::Unsupported {
                kind: "UnknownClipboardResponse".to_owned(),
            };
        }
        Err(message) => RecordedClipboardResult::Error {
            message: message.clone(),
        },
    };
    RecordedEvent::Clipboard { request_id, result }
}

fn map_file_panel(request_id: u64, result: &Result<Option<PathBuf>, String>) -> RecordedEvent {
    let result = match result {
        Ok(Some(path)) => RecordedFilePanelResult::Selected {
            path: path.to_string_lossy().into_owned(),
        },
        Ok(None) => RecordedFilePanelResult::Cancelled,
        Err(message) => RecordedFilePanelResult::Error {
            message: message.clone(),
        },
    };
    RecordedEvent::FilePanel { request_id, result }
}
