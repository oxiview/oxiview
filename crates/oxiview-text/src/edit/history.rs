//! Records committed deltas and replays undo groups without changing their document-state identity.

use super::{Affinity, Caret, EditError, Editor, Selection, TYPING_GROUP_INTERVAL, next_revision};
use std::{ops::Range, time::Duration};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EditKind {
    Typing,
    DeleteBackward,
    DeleteForward,
    Atomic,
}

#[derive(Clone, Copy)]
struct HistoryPoint {
    selection: Selection,
    state: u64,
}

struct Delta {
    start: usize,
    removed: String,
    inserted: String,
}

pub(super) struct HistoryEntry {
    edits: Vec<Delta>,
    before: HistoryPoint,
    after: HistoryPoint,
}

impl Editor {
    pub(super) fn replace_at(
        &mut self,
        range: Range<usize>,
        text: &str,
        caret: usize,
        kind: EditKind,
        now: Duration,
    ) -> Result<bool, EditError> {
        let removed = self
            .source
            .get(range.clone())
            .ok_or(EditError::InvalidRange)?;
        let selection = Selection::at(Caret::with_affinity(caret, Affinity::Upstream));
        if removed == text {
            let old = std::mem::replace(&mut self.selection, selection);
            let had_mark = self.discard_preedit();
            if kind == EditKind::Atomic || old != selection || had_mark {
                self.group = None;
            }
            return Ok(had_mark || old != selection);
        }

        let revision = next_revision(self.committed_revision)?;
        let before = HistoryPoint {
            selection: self.selection,
            state: self.document_state,
        };
        let delta = Delta {
            start: range.start,
            removed: removed.to_owned(),
            inserted: text.to_owned(),
        };
        let adjacent = match kind {
            EditKind::Typing | EditKind::DeleteForward => {
                range.start == before.selection.active.offset
            }
            EditKind::DeleteBackward => range.end == before.selection.active.offset,
            EditKind::Atomic => false,
        };
        let joins_group = adjacent
            && before.selection.is_empty()
            && self.preedit.is_none()
            && self.group.is_some_and(|(last_kind, last_time)| {
                kind == last_kind
                    && now
                        .checked_sub(last_time)
                        .is_some_and(|elapsed| elapsed <= TYPING_GROUP_INTERVAL)
            });
        self.source.replace_range(range, text);
        self.graphemes.take();
        self.touch_text();
        self.selection = selection;
        self.preedit = None;
        self.committed_revision = revision;
        self.document_state = revision;
        self.redo.clear();
        let after = HistoryPoint {
            selection,
            state: revision,
        };
        if joins_group && let Some(entry) = self.undo.last_mut() {
            entry.edits.push(delta);
            entry.after = after;
        } else {
            self.undo.push(HistoryEntry {
                edits: vec![delta],
                before,
                after,
            });
        }
        self.group = (kind != EditKind::Atomic).then_some((kind, now));
        Ok(true)
    }

    pub(super) fn replay(&mut self, redo: bool) -> Result<bool, EditError> {
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if from.is_empty() {
            self.group = None;
            return Ok(self.discard_preedit());
        }
        let revision = next_revision(self.committed_revision)?;
        let Some(entry) = from.pop() else {
            return Ok(false);
        };
        // These deltas can only be replayed from their own adjacent endpoint.
        // Source mutation is private, and a new edit clears the redo branch.
        let point = if redo {
            for edit in &entry.edits {
                self.source
                    .replace_range(edit.start..edit.start + edit.removed.len(), &edit.inserted);
            }
            entry.after
        } else {
            for edit in entry.edits.iter().rev() {
                self.source
                    .replace_range(edit.start..edit.start + edit.inserted.len(), &edit.removed);
            }
            entry.before
        };
        to.push(entry);
        self.graphemes.take();
        self.touch_text();
        self.selection = point.selection;
        self.preedit = None;
        self.group = None;
        self.committed_revision = revision;
        self.document_state = point.state;
        Ok(true)
    }
}
