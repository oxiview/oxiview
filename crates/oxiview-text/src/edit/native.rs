//! Validates native input envelopes and maps IME preedit to committed UTF-8 ranges.

use super::{
    EditError, EditKind, EditMode, Editor, EditorPresentation, NativeEdit, Selection,
    boundaries::{has_line_break, normalize, normalize_mark},
    validate_range,
};
use std::{ops::Range, time::Duration};

#[derive(PartialEq, Eq)]
pub(super) struct Preedit {
    text: String,
    selection: Selection,
    marked: Range<usize>,
    // The original committed range covered by the current mark.
    target: Range<usize>,
}

struct NativeReplacement {
    range: Range<usize>,
    target: Range<usize>,
    affected: Range<usize>,
}

impl Editor {
    /// Data currently shown to the writer and served to the text system.
    pub fn presentation(&self) -> EditorPresentation<'_> {
        let (text, selection, marked) =
            self.preedit
                .as_ref()
                .map_or((self.source.as_str(), self.selection, None), |preedit| {
                    (
                        preedit.text.as_str(),
                        preedit.selection,
                        Some(preedit.marked.clone()),
                    )
                });
        EditorPresentation {
            text,
            selection,
            marked,
            revision: self.presentation_revision,
            text_revision: self.text_revision,
        }
    }

    /// Opens a freshly allocated focus session and closes any previous one.
    ///
    /// # Errors
    /// Returns an error if the input or presentation revision cannot advance.
    pub fn begin_session(&mut self, session: u64) -> Result<bool, EditError> {
        if self.session == Some(session) {
            return Ok(false);
        }
        let changed = self.change(true, |editor| Ok(editor.discard_preedit()))?;
        self.session = Some(session);
        self.acknowledged = 0;
        self.group = None;
        Ok(changed)
    }

    /// Closes the session, restoring committed presentation and breaking the undo group.
    ///
    /// # Errors
    /// Returns an error for a stale session or exhausted input or presentation revisions.
    pub fn end_session(&mut self, session: u64) -> Result<bool, EditError> {
        if self.session != Some(session) {
            return Err(EditError::StaleInput);
        }
        let changed = self.change(true, |editor| Ok(editor.discard_preedit()))?;
        self.session = None;
        self.acknowledged = 0;
        self.group = None;
        Ok(changed)
    }

    /// Validates the native envelope without mutating text, selection, or acknowledgement.
    ///
    /// # Errors
    /// Returns a stale-input error for an inactive session, superseded input revision, or
    /// already acknowledged sequence.
    pub fn check_native(
        &self,
        session: u64,
        revision: u64,
        sequence: u64,
    ) -> Result<(), EditError> {
        if self.session == Some(session)
            && revision == self.input_revision
            && sequence > self.acknowledged
        {
            Ok(())
        } else {
            Err(EditError::StaleInput)
        }
    }

    /// Applies one native update. Later callbacks can address its resulting text
    /// with the same input revision and a higher sequence.
    ///
    /// # Errors
    /// Returns an error for stale input, invalid UTF-8 ranges, or exhausted revisions.
    pub fn apply_native(
        &mut self,
        session: u64,
        revision: u64,
        sequence: u64,
        edit: NativeEdit,
        now: Duration,
    ) -> Result<bool, EditError> {
        self.check_native(session, revision, sequence)?;
        // When the field policy alters the incoming bytes, publish a new input
        // revision to supersede the native speculative copy.
        let rebase = self.mode == EditMode::SingleLine && edit.text().is_some_and(has_line_break);
        let mut policy_truncated = false;
        let changed = self.change(rebase, |editor| match edit {
            NativeEdit::Mark {
                text,
                replacement,
                selection,
            } => editor.mark(&text, replacement, selection),
            NativeEdit::Commit { text, replacement } => {
                let (changed, truncated) = editor.commit(&text, replacement, false, now)?;
                policy_truncated = truncated;
                Ok(changed)
            }
            NativeEdit::Typing { text, replacement } => {
                let (changed, truncated) = editor.commit(&text, replacement, true, now)?;
                policy_truncated = truncated;
                Ok(changed)
            }
            NativeEdit::Cancel => {
                editor.group = None;
                Ok(editor.discard_preedit())
            }
            NativeEdit::Command(command) => editor.command(command, now),
        })?;
        // A policy-adjusted edit or no-op must invalidate the speculative native copy.
        let rebased_in_change = rebase && changed;
        if (rebase || policy_truncated) && !rebased_in_change {
            self.input_revision = super::next_revision(self.input_revision)?;
        }
        self.acknowledged = sequence;
        Ok(changed)
    }
    pub(super) fn discard_preedit(&mut self) -> bool {
        if let Some(preedit) = self.preedit.take() {
            if preedit.text != self.source {
                self.touch_text();
            }
            true
        } else {
            false
        }
    }
    fn mark(
        &mut self,
        text: &str,
        replacement: Option<Range<usize>>,
        selection: Range<usize>,
    ) -> Result<bool, EditError> {
        validate_range(text, &selection)?;
        let NativeReplacement {
            range,
            target,
            affected,
        } = self.native_ranges(replacement)?;
        let (selection, text) = normalize_mark(self.mode, selection, text);
        let start = range.start;
        let mut displayed = self.presentation().text.to_owned();
        displayed.replace_range(range.clone(), &text);
        let preedit = Preedit {
            text: displayed,
            selection: Selection::new(start + selection.start, start + selection.end),
            marked: affected.start..affected.end - range.len() + text.len(),
            target,
        };
        self.group = None;
        if self.preedit.as_ref() == Some(&preedit) {
            return Ok(false);
        }
        if self.presentation().text != preedit.text {
            self.touch_text();
        }
        self.preedit = Some(preedit);
        Ok(true)
    }

    fn commit(
        &mut self,
        text: &str,
        replacement: Option<Range<usize>>,
        typing: bool,
        now: Duration,
    ) -> Result<(bool, bool), EditError> {
        let NativeReplacement {
            range,
            target,
            affected,
        } = self.native_ranges(replacement)?;
        let text = normalize(self.mode, text);
        let kind = if typing
            && self.preedit.is_none()
            && self.selection.is_empty()
            && target == self.selection.range()
        {
            EditKind::Typing
        } else {
            EditKind::Atomic
        };
        let untruncated_caret = range
            .start
            .checked_add(text.len())
            .ok_or(EditError::InvalidRange)?;
        let mut combined;
        let text = if affected == range {
            text.as_ref()
        } else {
            combined = self.presentation().text[affected.clone()].to_owned();
            combined.replace_range(
                range.start - affected.start..range.end - affected.start,
                &text,
            );
            &combined
        };
        let (bounded, truncated) = self.bounded_insertion(&target, text)?;
        let caret = if truncated {
            target
                .start
                .checked_add(bounded.len())
                .ok_or(EditError::InvalidRange)?
        } else {
            untruncated_caret
        };
        let changed = self.replace_at(target, bounded, caret, kind, now)?;
        Ok((changed, truncated))
    }

    fn native_ranges(
        &self,
        replacement: Option<Range<usize>>,
    ) -> Result<NativeReplacement, EditError> {
        let presentation = self.presentation();
        let range = replacement.unwrap_or_else(|| {
            presentation
                .marked
                .unwrap_or_else(|| presentation.selection.range())
        });
        validate_range(presentation.text, &range)?;
        let Some(preedit) = &self.preedit else {
            return Ok(NativeReplacement {
                target: range.clone(),
                affected: range.clone(),
                range,
            });
        };
        let affected = range.start.min(preedit.marked.start)..range.end.max(preedit.marked.end);
        let target = affected.start..preedit.target.end + (affected.end - preedit.marked.end);
        Ok(NativeReplacement {
            range,
            target,
            affected,
        })
    }
}
