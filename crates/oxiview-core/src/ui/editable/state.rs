//! Retained editor window snapshot, IME-safe external staging, and commit notifications.

use super::{
    Command, NodeId, UiCommands, UiError, UiTree, View, intersect, nonempty,
    projection::projected_rect, relative, translate_rect, ui_edit_error,
};
use crate::ui::{SemanticRole, UiCommandSender};
use oxiview_base::{Affine, Point, Rect};
use oxiview_platform::{TextInputGeometry, TextInputSession, TextInputSnapshot};
use oxiview_text::{EditLayout, Selection};
use std::{cell::RefCell, ops::Range, rc::Rc, time::Duration};

pub(super) type EditorCommitHandler = dyn FnMut(&str, &UiTree, &mut UiCommands);

/// Retained editor geometry and native text state in logical window coordinates.
#[derive(Clone)]
pub struct EditorWindowState {
    /// Focused editor node.
    pub node: NodeId,
    /// Focus lifetime.
    pub session: u64,
    /// Revision of the editor's current presentation.
    pub revision: u64,
    /// Base revision for input-method callbacks.
    pub input_revision: u64,
    /// Highest native event sequence already accepted.
    pub acknowledged: u64,
    /// The displayed text, including active preedit.
    pub text: String,
    /// Selection and active caret in displayed UTF-8 bytes.
    pub selection: Selection,
    /// Marked range in displayed UTF-8 bytes.
    pub marked: Option<Range<usize>>,
    /// Active insertion rectangle.
    pub caret: Rect,
    /// Visible content box in the window.
    pub viewport: Rect,
    pub(super) layout: EditLayout,
    pub(super) origin: Point,
    pub(super) transform: Affine,
}

impl EditorWindowState {
    /// Returns the actual range and geometry of the first connected visual segment.
    pub fn first_rect(&self, range: Range<usize>) -> Option<(Range<usize>, Rect)> {
        if range.is_empty() && range.start == self.selection.active.offset {
            return Some((range, self.caret));
        }
        self.layout
            .first_rect(range)
            .map(|(range, rect)| (range, self.window_rect(rect)))
    }

    /// Finds the UTF-8 insertion offset nearest the supplied window point.
    pub fn character_index_at_point(&self, point: Point) -> usize {
        let point = if self.transform == Affine::IDENTITY {
            point
        } else if let Ok(inverse) = self.transform.inverse() {
            inverse.transform_point(point)
        } else {
            return self.selection.active.offset;
        };
        self.layout.hit_test(relative(point, self.origin)).offset
    }

    fn window_rect(&self, rect: Rect) -> Rect {
        projected_rect(self.transform, translate_rect(rect, self.origin))
    }

    pub(super) fn into_platform(self) -> TextInputSnapshot {
        let local = if self.transform == Affine::IDENTITY {
            self.viewport
        } else {
            self.transform.inverse().map_or(Rect::default(), |inverse| {
                projected_rect(inverse, self.viewport)
            })
        };
        let [_, y0, _, y1] = local.edges();
        let visible_y = y0 - self.origin.y()..y1 - self.origin.y();
        let mut geometry = Vec::new();
        let mut last = None;
        let active = self.selection.active.offset;
        let mut active_included = false;
        for (range, rect) in self.layout.visible_range_rects(visible_y) {
            let rect = self.window_rect(rect);
            if !nonempty(intersect(self.viewport, rect)) {
                continue;
            }
            if last != Some(range.start) {
                active_included |= range.start == active;
                if let Some((range, rect)) = self.first_rect(range.start..range.start) {
                    geometry.push(TextInputGeometry { range, rect });
                }
                last = Some(range.start);
            }
            geometry.push(TextInputGeometry { range, rect });
        }
        if !active_included && nonempty(intersect(self.viewport, self.caret)) {
            let index = geometry.partition_point(|fragment| fragment.range.start < active);
            geometry.insert(
                index,
                TextInputGeometry {
                    range: active..active,
                    rect: self.caret,
                },
            );
        }
        TextInputSnapshot {
            session: TextInputSession(self.session),
            revision: self.input_revision,
            acknowledged: self.acknowledged,
            text: self.text,
            selection: self.selection.range(),
            marked: self.marked,
            caret: self.caret,
            geometry,
        }
    }
}

impl View {
    /// Installs a callback invoked whenever an editable field's committed source changes.
    pub fn on_editor_commit(
        mut self,
        handler: impl FnMut(&str, &UiTree, &mut UiCommands) + 'static,
    ) -> Self {
        self.setup.push(Box::new(move |tree, id, _| {
            tree.set_editor_commit_handler(id, handler)
        }));
        self
    }
}

impl UiTree {
    /// Installs or replaces the callback notified when this editor's committed text changes.
    pub fn set_editor_commit_handler(
        &mut self,
        id: NodeId,
        handler: impl FnMut(&str, &UiTree, &mut UiCommands) + 'static,
    ) -> Result<(), UiError> {
        self.node(id)?;
        let editor = self
            .interaction
            .editors
            .get_mut(id.slot)
            .ok_or_else(|| UiError::View("node is not an editable field".into()))?;
        editor.commit_handler = Some(Rc::new(RefCell::new(Box::new(handler))));
        Ok(())
    }

    /// Removes any committed-text callback installed on this editor.
    pub fn clear_editor_commit_handler(&mut self, id: NodeId) -> Result<(), UiError> {
        self.node(id)?;
        let editor = self
            .interaction
            .editors
            .get_mut(id.slot)
            .ok_or_else(|| UiError::View("node is not an editable field".into()))?;
        editor.commit_handler = None;
        Ok(())
    }

    /// Replaces the committed source of an editable field, staging updates during active IME preedit.
    ///
    /// Returns `Ok(false)` without disturbing selection, undo history, or inline composition when
    /// active preedit is present or when `source` already matches the committed text.
    pub fn set_editor_source(
        &mut self,
        id: NodeId,
        source: impl Into<String>,
    ) -> Result<bool, UiError> {
        let source = source.into();
        let (changed, final_source) = {
            let editor = self.editor(id)?;
            let has_mark = editor.control.model()?.presentation().marked.is_some();
            if has_mark {
                *editor
                    .staged_external
                    .try_borrow_mut()
                    .map_err(|_| UiError::HandlerBusy)? = Some(source);
                return Ok(false);
            }
            *editor
                .staged_external
                .try_borrow_mut()
                .map_err(|_| UiError::HandlerBusy)? = None;
            let same_source = editor.control.model()?.source() == source;
            if same_source {
                return Ok(false);
            }
            let (changed, new_rev, final_source) = {
                let mut model = editor.control.model_mut()?;
                let len = model.source().len();
                let changed = model
                    .replace(0..len, &source, Duration::ZERO)
                    .map_err(ui_edit_error)?;
                (
                    changed,
                    model.committed_revision(),
                    model.source().to_owned(),
                )
            };
            editor.committed_revision.set(new_rev);
            if changed {
                editor.note_edit(true)?;
            }
            (changed, final_source)
        };
        if changed {
            self.dirty_editor(id);
        }
        self.sync_editor_semantics_value(id, &final_source);
        Ok(changed)
    }

    pub(in crate::ui) fn sync_editor_committed(&mut self, id: NodeId) -> Result<bool, UiError> {
        if !self.interaction.editors.contains(id.slot) {
            return Ok(false);
        }
        let mut staged_changed = false;
        let pending_commit = {
            let editor = self.editor(id)?;
            let is_unmarked = editor.control.model()?.presentation().marked.is_none();
            if is_unmarked {
                let staged = editor
                    .staged_external
                    .try_borrow_mut()
                    .map_err(|_| UiError::HandlerBusy)?
                    .take();
                if let Some(staged) = staged {
                    let differs = editor.control.model()?.source() != staged;
                    if differs {
                        let replaced = {
                            let mut model = editor.control.model_mut()?;
                            let len = model.source().len();
                            model
                                .replace(0..len, &staged, Duration::ZERO)
                                .map_err(ui_edit_error)?
                        };
                        if replaced {
                            editor.note_edit(true)?;
                            staged_changed = true;
                        }
                    }
                }
            }
            let (rev, source_if_changed) = {
                let model = editor.control.model()?;
                let rev = model.committed_revision();
                if rev != editor.committed_revision.get() {
                    (rev, Some(model.source().to_owned()))
                } else {
                    (rev, None)
                }
            };
            if let Some(current_source) = source_if_changed {
                editor.committed_revision.set(rev);
                Some((current_source, editor.commit_handler.clone()))
            } else {
                None
            }
        };
        if staged_changed {
            self.dirty_editor(id);
        }
        let Some((current_source, handler)) = pending_commit else {
            return Ok(staged_changed);
        };
        self.sync_editor_semantics_value(id, &current_source);
        if let Some(handler) = handler {
            let mut callback = handler.try_borrow_mut().map_err(|_| UiError::HandlerBusy)?;
            let owner = self.lifetime_owner(id)?;
            let mut commands = UiCommands::new(self);
            {
                let _active = self.commands.mailbox.activate(&commands)?;
                let _span = tracing::trace_span!("ui.editor_commit_handler", target_slot = id.slot)
                    .entered();
                match owner.run(|| {
                    callback(&current_source, self, &mut commands);
                    Ok(())
                }) {
                    Ok(()) => {}
                    Err(oxiview_reactive::ReactiveError::Disposed) => return Ok(true),
                    Err(error) => return Err(crate::ui::reactive_error(error)),
                }
            }
            self.enqueue(commands)?;
        }
        Ok(true)
    }

    pub(super) fn sync_editor_semantics_value(&mut self, id: NodeId, source: &str) {
        if let Some(sem) = self.arena.semantics.get_mut(id.slot)
            && matches!(sem.role, SemanticRole::TextBox | SemanticRole::SearchBox)
            && sem.value != source
        {
            sem.value.clear();
            sem.value.push_str(source);
        }
    }
}

impl UiCommands {
    /// Queues an IME-safe replacement of an editable field's committed source.
    pub fn set_editor_source(&mut self, id: NodeId, source: impl Into<String>) {
        let source = source.into();
        self.push(Command::Mutation(
            id,
            Box::new(move |tree, _, _| tree.set_editor_source(id, source).map(|_| ())),
        ));
    }
}

impl UiCommandSender {
    /// Queues an IME-safe replacement of an editable field's committed source.
    pub fn set_editor_source(
        &self,
        node: NodeId,
        source: impl Into<String>,
    ) -> Result<(), UiError> {
        let source = source.into();
        self.mutate(
            node,
            Box::new(move |tree, _, _| tree.set_editor_source(node, source).map(|_| ())),
        )
    }
}
