//! Framework-owned editor clipboard state, stale-reply validation, and semantic edit routing.
//!
//! # IME Preedit Policy
//!
//! While an editor displays active inline IME preedit (`presentation().marked.is_some()`),
//! `Copy`, `Cut`, and `Paste` are uniformly ignored as no-ops: the shortcut is still
//! consumed so it does not leak to enclosing views, no clipboard request is queued, and
//! the active composition remains intact until committed or canceled.

use super::{EditorAction, NodeId, UiError, UiTree, ui_edit_error};
use oxiview_platform::{
    ClipboardRequest, ClipboardResponse, EditAction, EditMenuState, PlatformCommand, RequestId,
};
use oxiview_text::Selection;
use std::{
    collections::{HashMap, VecDeque},
    time::Duration,
};

const MAX_TRACKED_WRITES: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClipboardOpKind {
    Cut,
    Paste,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PendingClipboardOp {
    node: NodeId,
    session: u64,
    revision: u64,
    selection: Selection,
    kind: ClipboardOpKind,
}

#[derive(Default)]
pub(in crate::ui) struct ClipboardRouter {
    pending_writes: VecDeque<RequestId>,
    pending_ops: HashMap<RequestId, PendingClipboardOp>,
}

impl ClipboardRouter {
    pub(in crate::ui) fn track_write(&mut self, id: RequestId) {
        if self.pending_writes.len() >= MAX_TRACKED_WRITES {
            self.pending_writes.pop_front();
        }
        self.pending_writes.push_back(id);
    }

    fn take_write(&mut self, id: RequestId) -> bool {
        let Some(position) = self.pending_writes.iter().position(|&item| item == id) else {
            return false;
        };
        self.pending_writes.remove(position);
        true
    }

    fn track_op(&mut self, id: RequestId, op: PendingClipboardOp) {
        self.pending_ops.insert(id, op);
    }

    fn take_op(&mut self, id: RequestId) -> Option<PendingClipboardOp> {
        self.pending_ops.remove(&id)
    }
}

impl UiTree {
    /// Returns native Edit menu availability for a focused non-editor selectable text node.
    ///
    /// Focused editors publish their own state through [`Self::focused_text_input_snapshot`],
    /// so this returns the empty default while an editor is active.
    #[must_use]
    pub fn edit_menu_state(&self) -> EditMenuState {
        if !self.accepts_input() || self.active_editor_id().is_some() {
            return EditMenuState::default();
        }
        let Some(id) = self
            .focused_node()
            .filter(|id| self.is_text_selectable(*id))
        else {
            return EditMenuState::default();
        };
        EditMenuState {
            can_copy: self.text_selection(id).ok().flatten().is_some(),
            can_select_all: true,
        }
    }

    pub(super) fn editor_copy(&mut self, id: NodeId) -> Result<(), UiError> {
        if !self.interaction_available(id)? {
            return Ok(());
        }
        let selected = {
            let editor = self.editor(id)?;
            if editor.control.is_secure() {
                return Ok(());
            }
            let model = editor.control.model()?;
            if model.presentation().marked.is_some() {
                return Ok(());
            }
            let selection = model.selection();
            if selection.is_empty() {
                return Ok(());
            }
            model
                .source()
                .get(selection.range())
                .unwrap_or_default()
                .to_owned()
        };
        self.enqueue_framework_clipboard_write(selected)?;
        Ok(())
    }

    pub(super) fn editor_cut(&mut self, id: NodeId) -> Result<(), UiError> {
        if !self.interaction_available(id)? {
            return Ok(());
        }
        let (read_only, selected, session, revision, selection) = {
            let editor = self.editor(id)?;
            if editor.control.is_secure() {
                return Ok(());
            }
            let read_only = editor.control.is_read_only();
            let model = editor.control.model()?;
            if model.presentation().marked.is_some() {
                return Ok(());
            }
            let selection = model.selection();
            if selection.is_empty() {
                return Ok(());
            }
            let text = model
                .source()
                .get(selection.range())
                .unwrap_or_default()
                .to_owned();
            (
                read_only,
                text,
                model.session(),
                model.presentation().revision,
                selection,
            )
        };
        if read_only {
            self.enqueue_framework_clipboard_write(selected)?;
            return Ok(());
        }
        let Some(session) = session else {
            return Ok(());
        };
        let request_id = self.allocate_clipboard_request_id()?;
        self.interaction.state.keyboard.clipboard_router.track_op(
            request_id,
            PendingClipboardOp {
                node: id,
                session,
                revision,
                selection,
                kind: ClipboardOpKind::Cut,
            },
        );
        self.interaction
            .state
            .keyboard
            .push_clipboard_command(PlatformCommand::Clipboard(ClipboardRequest::Write {
                id: request_id,
                text: selected,
            }));
        Ok(())
    }

    pub(super) fn editor_paste(&mut self, id: NodeId) -> Result<(), UiError> {
        if !self.interaction_available(id)? {
            return Ok(());
        }
        let (session, revision, selection) = {
            let editor = self.editor(id)?;
            if editor.control.is_read_only() {
                return Ok(());
            }
            let model = editor.control.model()?;
            if model.presentation().marked.is_some() {
                return Ok(());
            }
            (
                model.session(),
                model.presentation().revision,
                model.selection(),
            )
        };
        let Some(session) = session else {
            return Ok(());
        };
        let request_id = self.allocate_clipboard_request_id()?;
        self.interaction.state.keyboard.clipboard_router.track_op(
            request_id,
            PendingClipboardOp {
                node: id,
                session,
                revision,
                selection,
                kind: ClipboardOpKind::Paste,
            },
        );
        self.interaction
            .state
            .keyboard
            .push_clipboard_command(PlatformCommand::Clipboard(ClipboardRequest::Read {
                id: request_id,
            }));
        Ok(())
    }

    pub(in crate::ui) fn handle_clipboard_event(
        &mut self,
        id: RequestId,
        result: &Result<ClipboardResponse, String>,
    ) -> Result<bool, UiError> {
        if self
            .interaction
            .state
            .keyboard
            .clipboard_router
            .take_write(id)
        {
            return Ok(true);
        }
        let Some(pending) = self.interaction.state.keyboard.clipboard_router.take_op(id) else {
            return Ok(false);
        };
        let replacement = match (pending.kind, result) {
            (ClipboardOpKind::Cut, Ok(ClipboardResponse::Written)) => "",
            (ClipboardOpKind::Paste, Ok(ClipboardResponse::Read(Some(text))))
                if !text.is_empty() =>
            {
                text.as_str()
            }
            _ => return Ok(true),
        };
        if !self.accepts_input()
            || self.focused_node() != Some(pending.node)
            || !self.interaction_available(pending.node)?
        {
            return Ok(true);
        }
        let changed = {
            let editor = self.editor(pending.node)?;
            if editor.control.is_read_only() {
                return Ok(true);
            }
            let mut model = editor.control.model_mut()?;
            let presentation = model.presentation();
            let valid = model.session() == Some(pending.session)
                && presentation.marked.is_none()
                && presentation.revision == pending.revision
                && model.selection() == pending.selection;
            if !valid {
                return Ok(true);
            }
            let changed = model
                .replace(pending.selection.range(), replacement, Duration::ZERO)
                .map_err(ui_edit_error)?;
            drop(model);
            if changed {
                editor.note_edit(false)?;
            }
            changed
        };
        if changed {
            self.dirty_editor(pending.node);
        }
        self.sync_editor_committed(pending.node)?;
        Ok(true)
    }

    pub(in crate::ui) fn handle_edit_action(
        &mut self,
        action: EditAction,
        timestamp: Duration,
    ) -> Result<bool, UiError> {
        if !self.accepts_input() {
            return Ok(false);
        }
        if let Some(id) = self.active_editor_id() {
            let editor_action = match action {
                EditAction::Copy => EditorAction::Copy,
                EditAction::Cut => EditorAction::Cut,
                EditAction::Paste => EditorAction::Paste,
                EditAction::SelectAll => EditorAction::SelectAll,
                EditAction::Undo => EditorAction::Undo,
                EditAction::Redo => EditorAction::Redo,
                _ => return Ok(false),
            };
            self.run_editor_action(id, editor_action, timestamp)?;
            return Ok(true);
        }
        let Some(id) = self
            .focused_node()
            .filter(|id| self.is_text_selectable(*id))
        else {
            return Ok(false);
        };
        match action {
            EditAction::SelectAll => {
                self.select_all_text(id)?;
                Ok(true)
            }
            EditAction::Copy => {
                if let Some(text) = self.selected_text(id)? {
                    self.enqueue_framework_clipboard_write(text)?;
                }
                Ok(true)
            }
            _ => Ok(false),
        }
    }
}
