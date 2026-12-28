//! Routes native text input, pointer selection, focus, and caret timing to the active editor.

use super::{
    BLINK_INTERVAL, Blink, EditorInputError, EditorNode, EditorWindowState, NEXT_EDITOR_SESSION,
    caret_for_geometry, clamp_scroll, intersect, keys::is_mutating_command, nonempty,
    projection::projected_rect, real_caret, ui_edit_error,
};
use crate::ui::{NodeId, PointerEventKind, UiError, UiPointerEvent, UiTree, allocate_tree_owner};
use oxiview_base::{Point, Rect, Size};
use oxiview_platform::{TextCommitKind, TextInputEdit, TextInputEvent, TextInputSnapshot};
use oxiview_text::{EditError, MaskedText, NativeEdit, Selection};
use std::time::Duration;

impl UiTree {
    /// Schedules repaint and caret reveal after an application edits the shared model.
    pub fn refresh_editor(&mut self, id: NodeId) -> Result<bool, UiError> {
        let edited = self.editor(id)?.note_edit(true)?;
        if edited {
            self.dirty_editor(id);
        }
        let synced = self.sync_editor_committed(id)?;
        Ok(edited || synced)
    }

    /// Scrolls the viewport by logical horizontal and vertical distances.
    pub fn scroll_editor(&mut self, id: NodeId, delta: Point) -> Result<bool, UiError> {
        if !delta.x().is_finite() || !delta.y().is_finite() {
            return Err(UiError::InvalidViewport);
        }
        self.layout(self.spatial.viewport)?;
        if self.suppressed(id)? {
            return Ok(false);
        }
        let editor = self.editor(id)?;
        let prepared = editor.prepare_geometry(self.editor_viewport(id)?)?;
        let old = editor.scroll.get();
        let scroll = clamp_scroll(
            Point::new(old.x() + delta.x(), old.y() + delta.y()),
            prepared.layout.bounds(),
            prepared.viewport.size(),
        );
        if old == scroll {
            return Ok(false);
        }
        editor.scroll.set(scroll);
        editor.reveal.set(false);
        self.dirty_editor(id);
        Ok(true)
    }

    /// Returns the current focused presentation and its window-space editing geometry.
    pub fn focused_editor_state(
        &mut self,
        viewport: Size,
    ) -> Result<Option<EditorWindowState>, UiError> {
        if self.active_editor_id().is_none() {
            return Ok(None);
        }
        self.layout(viewport)?;
        let Some(id) = self.active_editor_id() else {
            return Ok(None);
        };
        self.refresh_editor(id)?;
        let editor = self.editor(id)?;
        let geometry = editor.prepare_geometry(self.editor_viewport(id)?)?;
        let projection = self.editor_projection(id, geometry.viewport)?;
        let model = editor.control.model()?;
        let Some(session) = model.session() else {
            return Ok(None);
        };
        let presentation = model.presentation();
        let display_selection = geometry.display_selection(presentation.selection);
        let display_marked = presentation
            .marked
            .map(|range| geometry.display_range(range));
        let display_text = geometry.masked.as_ref().map_or_else(
            || presentation.text.to_owned(),
            |mask| mask.text().to_owned(),
        );
        let caret = caret_for_geometry(&geometry, display_selection.active)?;
        Ok(Some(EditorWindowState {
            node: id,
            session,
            revision: presentation.revision,
            input_revision: model.input_revision(),
            acknowledged: model.acknowledged(),
            text: display_text,
            selection: display_selection,
            marked: display_marked,
            caret: projected_rect(projection.transform, caret),
            viewport: projection.visible,
            read_only: editor.control.is_read_only(),
            secure: editor.control.is_secure(),
            can_undo: model.can_undo(),
            can_redo: model.can_redo(),
            transform: projection.transform,
            layout: geometry.layout,
            origin: geometry.origin,
        }))
    }

    /// Builds the snapshot sent to the platform when the focused editor changes.
    pub fn focused_text_input_snapshot(
        &mut self,
        viewport: Size,
    ) -> Result<Option<TextInputSnapshot>, UiError> {
        self.focused_editor_state(viewport)
            .map(|state| state.map(EditorWindowState::into_platform))
    }

    /// Applies one ordered operation to the active editor and schedules visual updates.
    pub fn apply_focused_editor_input(
        &mut self,
        session: u64,
        revision: u64,
        sequence: u64,
        edit: NativeEdit,
        now: Duration,
    ) -> Result<bool, EditorInputError> {
        self.apply_editor_input((session, revision, sequence), edit, now, None)
    }

    /// Routes the platform's owned input and resolved text commands to the focused editor.
    pub fn apply_text_input_event(
        &mut self,
        event: TextInputEvent,
        viewport: Size,
    ) -> Result<bool, EditorInputError> {
        let id = self.active_editor_id().ok_or(EditError::StaleInput)?;
        let session = event.session.0;
        let revision = event.revision;
        let sequence = event.sequence;
        let (read_only, secure) = {
            let editor = self.editor(id)?;
            (editor.control.is_read_only(), editor.control.is_secure())
        };
        if read_only && is_mutating_text_input(&event.edit) {
            let mut model = self.editor(id)?.control.model_mut()?;
            model.check_native(session, revision, sequence)?;
            model.rebase_input()?;
            return Ok(false);
        }
        let map_masked_range = |tree: &Self, range: std::ops::Range<usize>| -> Result<_, UiError> {
            if !secure {
                return Ok(range);
            }
            let model = tree.editor(id)?.control.model()?;
            let masked = MaskedText::new(model.presentation().text);
            Ok(masked.masked_to_real_range(range))
        };
        let (edit, desired) = match event.edit {
            TextInputEdit::SetMarked {
                range,
                text,
                selection,
            } => (
                NativeEdit::Mark {
                    text,
                    replacement: Some(map_masked_range(self, range)?),
                    selection,
                },
                None,
            ),
            TextInputEdit::Commit { range, text, kind } => {
                let replacement = Some(map_masked_range(self, range)?);
                let edit = match kind {
                    TextCommitKind::Typing => NativeEdit::Typing { text, replacement },
                    TextCommitKind::Composition => NativeEdit::Commit { text, replacement },
                };
                (edit, None)
            }
            TextInputEdit::Cancel => (NativeEdit::Cancel, None),
            TextInputEdit::Command(command) => {
                self.editor(id)?
                    .control
                    .model()?
                    .check_native(session, revision, sequence)?;
                self.layout(viewport)?;
                if self.active_editor_id() != Some(id) {
                    return Err(EditError::StaleInput.into());
                }
                let Some((edit, desired)) = self
                    .editor(id)?
                    .resolve_command(self.editor_viewport(id)?, command)?
                else {
                    return Ok(false);
                };
                (NativeEdit::Command(edit), desired)
            }
            _ => return Ok(false),
        };
        self.apply_editor_input(
            (session, revision, sequence),
            edit,
            event.timestamp,
            desired,
        )
    }

    fn apply_editor_input(
        &mut self,
        (session, revision, sequence): (u64, u64, u64),
        edit: NativeEdit,
        now: Duration,
        desired: Option<f64>,
    ) -> Result<bool, EditorInputError> {
        let id = self.active_editor_id().ok_or(EditError::StaleInput)?;
        let changed = {
            let editor = self.editor(id)?;
            let secure = editor.control.is_secure();
            let mut model = editor.control.model_mut()?;
            let changed = model.apply_native(session, revision, sequence, edit, now)?;
            if secure && changed {
                // Masked UTF-8 byte lengths differ from plaintext; publish an authoritative
                // masked snapshot so main-thread speculation cannot diverge.
                model.rebase_input()?;
            }
            drop(model);
            editor.desired_x.set(desired);
            if changed {
                editor.note_edit(false)?;
            }
            changed
        };
        if changed {
            self.dirty_editor(id);
        }
        let synced = self.sync_editor_committed(id)?;
        if !self.commands.queue.is_empty() || self.visual.theme.has_pending_styles() {
            self.finish_input(&mut |_, _, _| {}, &mut crate::ui::commands::Work::default())?;
            self.publish_pointer_cursor();
        }
        Ok(changed || synced)
    }

    /// Advances the focused caret and returns its next absolute update deadline.
    pub fn advance_editor_caret(
        &mut self,
        now: Duration,
    ) -> Result<(bool, Option<Duration>), UiError> {
        let Some(id) = self.active_editor_id() else {
            return Ok((false, None));
        };
        let editor = self.editor(id)?;
        let viewport = self.editor_viewport(id)?;
        let projection = self.editor_projection(id, viewport)?;
        let visible = projection.visible;
        let selection = editor.control.model()?.presentation().selection;
        if !selection.is_empty() || !nonempty(visible) {
            editor.blink.set(Blink::default());
            return Ok((false, None));
        }
        let geometry = editor.prepare_geometry(viewport)?;
        let caret = caret_for_geometry(&geometry, geometry.display_caret(selection.active))?;
        if !nonempty(intersect(
            visible,
            projected_rect(projection.transform, caret),
        )) {
            editor.blink.set(Blink::default());
            return Ok((false, None));
        }
        let mut blink = editor.blink.get();
        let changed = blink.deadline.is_some_and(|deadline| now >= deadline);
        if changed {
            blink.visible = !blink.visible;
        }
        if blink.deadline.is_none() || changed {
            blink.deadline = now.checked_add(BLINK_INTERVAL);
        }
        editor.blink.set(blink);
        if changed {
            self.dirty_editor(id);
        }
        Ok((changed, blink.deadline))
    }

    /// Updates editor activation for hosts that manage window lifecycle separately.
    /// Ordinary dispatch handles activation and visibility changes automatically.
    pub fn set_editor_window_active(&mut self, active: bool) -> Result<bool, UiError> {
        let had_editor = self.active_editor_id().is_some();
        self.update_window_input(Some(active), None)?;
        if !self.commands.queue.is_empty() || self.visual.theme.has_pending_styles() {
            self.finish_input(&mut |_, _, _| {}, &mut crate::ui::commands::Work::default())?;
            self.publish_pointer_cursor();
        }
        Ok(had_editor != self.active_editor_id().is_some())
    }

    pub(super) fn active_editor_id(&self) -> Option<NodeId> {
        self.focused_node()
            .filter(|id| self.accepts_input() && self.interaction.editors.contains(id.slot))
    }

    pub(in crate::ui) fn handle_preedit_key(&mut self, cancel: bool) -> Result<bool, UiError> {
        let Some(id) = self.active_editor_id() else {
            return Ok(false);
        };
        let control = &self.editor(id)?.control;
        if control.model()?.presentation().marked.is_none() {
            return Ok(false);
        }
        if cancel {
            let mut model = control.model_mut()?;
            let committed_selection = model.selection();
            model
                .set_selection(committed_selection)
                .map_err(ui_edit_error)?;
            drop(model);
            self.refresh_editor(id)?;
        }
        Ok(true)
    }

    pub(super) fn editor(&self, id: NodeId) -> Result<&EditorNode, UiError> {
        self.node(id)?;
        self.interaction
            .editors
            .get(id.slot)
            .ok_or_else(|| UiError::View("node is not an editable field".into()))
    }

    pub(in crate::ui) fn editor_focus_transition(
        &mut self,
        old: Option<NodeId>,
        new: Option<NodeId>,
    ) -> Result<(), UiError> {
        {
            // Acquire both borrows before mutating either session, so a busy
            // incoming model leaves the outgoing editor focused and untouched.
            let borrow = |id: Option<NodeId>| {
                id.and_then(|id| self.interaction.editors.get(id.slot))
                    .map(|editor| editor.control.model_mut())
                    .transpose()
            };
            let outgoing = borrow(old)?;
            let incoming = borrow(new)?;
            let next_session = incoming
                .as_ref()
                .map(|_| allocate_tree_owner(&NEXT_EDITOR_SESSION))
                .transpose()?;
            if let Some(mut model) = outgoing
                && let Some(session) = model.session()
            {
                model.end_session(session).map_err(ui_edit_error)?;
            }
            if let Some((mut model, session)) = incoming.zip(next_session) {
                model.begin_session(session).map_err(ui_edit_error)?;
            }
        }
        for (target, focused) in [(old, false), (new, true)] {
            let Some(id) = target else { continue };
            let is_editor = if let Some(editor) = self.interaction.editors.get(id.slot) {
                editor.note_edit(true)?;
                editor.blink.set(Blink::default());
                editor.desired_x.set(None);
                editor.drag_anchor.set(None);
                editor.reveal.set(focused);
                true
            } else {
                false
            };
            if is_editor {
                self.dirty_editor(id);
                self.sync_editor_committed(id)?;
            }
        }
        Ok(())
    }

    pub(in crate::ui) fn dirty_editor(&mut self, id: NodeId) {
        if let Some(draws) = self.dirty_draws(id) {
            draws.editor = true;
        }
    }

    pub(super) fn editor_pointer(&mut self, event: UiPointerEvent) -> Result<(), UiError> {
        let id = event.current_target;
        let editor = self.editor(id)?;
        if event.kind == PointerEventKind::Cancel {
            editor.drag_anchor.set(None);
            return Ok(());
        }
        let geometry = editor.prepare_geometry(self.editor_viewport(id)?)?;
        let (layout, masked) = editor.committed_geometry(&geometry)?;
        let origin = self.bounds(id)?.origin();
        let point = Point::new(
            origin.x() + event.local_position.x(),
            origin.y() + event.local_position.y(),
        );
        let caret = real_caret(masked.as_ref(), layout.hit_test(geometry.local(point)));
        let anchor = match event.kind {
            PointerEventKind::Down => {
                editor.drag_anchor.set(Some(caret));
                caret
            }
            PointerEventKind::Up => editor.drag_anchor.take().unwrap_or(caret),
            _ => editor.drag_anchor.get().unwrap_or(caret),
        };
        let selection = Selection {
            anchor,
            active: caret,
        };
        editor
            .control
            .model_mut()?
            .set_selection(selection)
            .map_err(ui_edit_error)?;
        editor.desired_x.set(None);
        self.refresh_editor(id)?;
        Ok(())
    }

    pub(in crate::ui) fn editor_viewport(&self, id: NodeId) -> Result<Rect, UiError> {
        self.editor_viewport_at(id, self.bounds(id)?.origin())
    }

    pub(in crate::ui) fn editor_viewport_at(&self, id: NodeId, at: Point) -> Result<Rect, UiError> {
        let layout = self.node(id)?.layout;
        let left = layout.border.left + layout.padding.left;
        let top = layout.border.top + layout.padding.top;
        let width =
            (layout.size.width() - left - layout.border.right - layout.padding.right).max(0.0);
        let height =
            (layout.size.height() - top - layout.border.bottom - layout.padding.bottom).max(0.0);
        Ok(Rect::from_origin_size(
            Point::new(at.x() + left, at.y() + top),
            Size::new(width, height),
        ))
    }
}

fn is_mutating_text_input(edit: &TextInputEdit) -> bool {
    match edit {
        TextInputEdit::SetMarked { .. } | TextInputEdit::Commit { .. } | TextInputEdit::Cancel => {
            true
        }
        TextInputEdit::Command(command) => is_mutating_command(*command),
        _ => false,
    }
}
