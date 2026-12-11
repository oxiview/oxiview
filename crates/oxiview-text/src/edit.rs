//! Applies committed editing commands and maintains UTF-8 selection and revision invariants.

mod boundaries;
mod history;
mod mask;
mod native;
mod types;

pub(super) use boundaries::{grapheme_boundaries, paragraph_ranges, word_ranges, word_segmenter};
pub use mask::{MASK_CHAR, MaskedText};
pub use types::{
    Affinity, Caret, EditCommand, EditError, EditMode, EditorPresentation, NativeEdit, Selection,
};

use boundaries::{normalize, truncate_chars};
use history::{EditKind, HistoryEntry};
use native::Preedit;
use std::{borrow::Cow, cell::OnceCell, ops::Range, time::Duration};

/// Time allowed between adjacent direct edits in one undo step.
pub const TYPING_GROUP_INTERVAL: Duration = Duration::from_millis(500);

/// A UTF-8 editing model with independent committed and presented revisions.
pub struct Editor {
    source: String,
    mode: EditMode,
    max_chars: Option<usize>,
    selection: Selection,
    graphemes: OnceCell<Vec<usize>>,
    preedit: Option<Preedit>,
    undo: Vec<HistoryEntry>,
    redo: Vec<HistoryEntry>,
    group: Option<(EditKind, Duration)>,
    committed_revision: u64,
    document_state: u64,
    presentation_revision: u64,
    text_revision: u64,
    input_revision: u64,
    session: Option<u64>,
    acknowledged: u64,
}

impl Editor {
    /// Creates an editor with an insertion point at the start.
    pub fn new(source: impl Into<String>, mode: EditMode) -> Self {
        let source = source.into();
        let source = match normalize(mode, &source) {
            Cow::Borrowed(_) => source,
            Cow::Owned(normalized) => normalized,
        };
        Self {
            source,
            mode,
            max_chars: None,
            selection: Selection::default(),
            graphemes: OnceCell::new(),
            preedit: None,
            undo: Vec::new(),
            redo: Vec::new(),
            group: None,
            committed_revision: 0,
            document_state: 0,
            presentation_revision: 0,
            text_revision: 0,
            input_revision: 0,
            session: None,
            acknowledged: 0,
        }
    }

    /// The current committed source for preview, saving, and direct edits.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// Whether this editor accepts hard line breaks.
    pub fn mode(&self) -> EditMode {
        self.mode
    }

    /// Optional Unicode scalar limit enforced before committed edits are recorded.
    pub fn max_chars(&self) -> Option<usize> {
        self.max_chars
    }

    /// Updates the Unicode scalar limit, truncating existing source in place if needed.
    ///
    /// # Errors
    /// Returns an error if revisions are exhausted while truncating overlong source.
    pub fn set_max_chars(&mut self, limit: Option<usize>) -> Result<bool, EditError> {
        self.max_chars = limit;
        let Some(limit) = limit else {
            return Ok(false);
        };
        let truncated_len = truncate_chars(&self.source, limit).len();
        if truncated_len == self.source.len() {
            return Ok(false);
        }
        self.change(true, |editor| {
            let revision = next_revision(editor.committed_revision)?;
            editor.committed_revision = revision;
            editor.document_state = revision;
            editor.source.truncate(truncated_len);
            editor.graphemes.take();
            editor.touch_text();
            editor.discard_preedit();
            let clamped = |caret: Caret| {
                Caret::with_affinity(caret.offset.min(truncated_len), caret.affinity)
            };
            editor.selection = Selection {
                anchor: clamped(editor.selection.anchor),
                active: clamped(editor.selection.active),
            };
            editor.undo.clear();
            editor.redo.clear();
            editor.group = None;
            Ok(true)
        })
    }

    /// Advances the input revision so native speculative projections rebase to this snapshot.
    ///
    /// # Errors
    /// Returns an error if the input revision is exhausted.
    pub fn rebase_input(&mut self) -> Result<(), EditError> {
        self.input_revision = next_revision(self.input_revision)?;
        Ok(())
    }

    /// The selection in committed source, including while preedit is displayed.
    pub fn selection(&self) -> Selection {
        self.selection
    }

    /// Increases on each committed content change, including undo and redo.
    pub fn committed_revision(&self) -> u64 {
        self.committed_revision
    }

    /// The content identity restored by undo or redo, suitable for a savepoint.
    pub fn document_state(&self) -> u64 {
        self.document_state
    }

    /// The currently focused input session, if any.
    pub fn session(&self) -> Option<u64> {
        self.session
    }

    /// Native callbacks must address this revision. Host edits supersede it.
    pub fn input_revision(&self) -> u64 {
        self.input_revision
    }

    /// Highest accepted native sequence in the current session.
    pub fn acknowledged(&self) -> u64 {
        self.acknowledged
    }

    /// Data currently shown to the writer and served to the text system.
    /// Sets a committed selection and closes the previous typing or deletion group.
    ///
    /// # Errors
    /// Returns an error for an invalid UTF-8 selection or exhausted revisions.
    pub fn set_selection(&mut self, selection: Selection) -> Result<bool, EditError> {
        self.apply_command(EditCommand::Select(selection), Duration::ZERO)
    }

    /// Replaces an explicit committed byte range in one undo step.
    ///
    /// # Errors
    /// Returns an error for an invalid UTF-8 range or exhausted revisions.
    pub fn replace(
        &mut self,
        range: Range<usize>,
        text: &str,
        now: Duration,
    ) -> Result<bool, EditError> {
        self.change(true, |editor| {
            editor.replace_text(range, text, EditKind::Atomic, now)
        })
    }

    /// Replaces the current selection, grouping adjacent typing at a caret.
    ///
    /// # Errors
    /// Returns an error for an invalid replacement range or exhausted revisions.
    pub fn insert(&mut self, text: &str, now: Duration) -> Result<bool, EditError> {
        self.change(true, |editor| {
            let kind = if editor.selection.is_empty() {
                EditKind::Typing
            } else {
                EditKind::Atomic
            };
            editor.replace_text(editor.selection.range(), text, kind, now)
        })
    }

    /// Deletes the selection or preceding grapheme or word.
    ///
    /// # Errors
    /// Returns an error for an invalid replacement range or exhausted revisions.
    pub fn delete_backward(&mut self, word: bool, now: Duration) -> Result<bool, EditError> {
        self.apply_command(EditCommand::DeleteBackward { word }, now)
    }

    /// Deletes the selection or following grapheme or word.
    ///
    /// # Errors
    /// Returns an error for an invalid replacement range or exhausted revisions.
    pub fn delete_forward(&mut self, word: bool, now: Duration) -> Result<bool, EditError> {
        self.apply_command(EditCommand::DeleteForward { word }, now)
    }

    /// Applies a command on behalf of the host and supersedes native speculation if it changes presentation.
    ///
    /// # Errors
    /// Returns an error for invalid UTF-8 ranges or exhausted revisions.
    pub fn apply_command(
        &mut self,
        command: EditCommand,
        now: Duration,
    ) -> Result<bool, EditError> {
        self.change(true, |editor| editor.command(command, now))
    }

    /// Whether a committed undo step is available.
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Whether a committed redo step is available.
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Restores the text, selection, and savepoint identity before the last undo group.
    ///
    /// # Errors
    /// Returns an error if the committed, input, or presentation revision cannot advance.
    pub fn undo(&mut self) -> Result<bool, EditError> {
        self.change(true, |editor| editor.replay(false))
    }

    /// Reapplies the most recently undone group.
    ///
    /// # Errors
    /// Returns an error if the committed, input, or presentation revision cannot advance.
    pub fn redo(&mut self) -> Result<bool, EditError> {
        self.change(true, |editor| editor.replay(true))
    }

    /// Installs a document with an empty history, keeping the current focus session.
    ///
    /// # Errors
    /// Returns an error if the committed, input, or presentation revision cannot advance.
    pub fn reset(&mut self, source: impl Into<String>) -> Result<bool, EditError> {
        let source = source.into();
        let changed = self.change(true, |editor| {
            let source = normalize(editor.mode, &source);
            let source = editor
                .max_chars
                .map_or(source.as_ref(), |limit| truncate_chars(&source, limit));
            let text_changed = source != editor.source;
            if text_changed {
                let revision = next_revision(editor.committed_revision)?;
                editor.committed_revision = revision;
                editor.document_state = revision;
                editor.source = source.to_owned();
                editor.graphemes.take();
                editor.touch_text();
            }
            let mark_removed = editor.discard_preedit();
            let selection = std::mem::take(&mut editor.selection);
            editor.undo.clear();
            editor.redo.clear();
            editor.group = None;
            Ok(text_changed || mark_removed || selection != editor.selection)
        })?;
        if !changed {
            self.input_revision += 1;
        }
        Ok(changed)
    }

    fn change(
        &mut self,
        rebase: bool,
        apply: impl FnOnce(&mut Self) -> Result<bool, EditError>,
    ) -> Result<bool, EditError> {
        let _span = tracing::trace_span!("text.edit_apply", rebase).entered();
        let presentation = next_revision(self.presentation_revision)?;
        let input = if rebase {
            next_revision(self.input_revision)?
        } else {
            self.input_revision
        };
        let changed = apply(self)?;
        if changed {
            self.presentation_revision = presentation;
            self.input_revision = input;
        }
        Ok(changed)
    }

    fn touch_text(&mut self) {
        // change() reserves this presentation revision before editing.
        self.text_revision = self.presentation_revision + 1;
    }

    fn command(&mut self, command: EditCommand, now: Duration) -> Result<bool, EditError> {
        match command {
            EditCommand::Select(selection) => {
                validate_range(&self.source, &selection.range())?;
                self.group = None;
                let mark_removed = self.discard_preedit();
                let old = std::mem::replace(&mut self.selection, selection);
                Ok(mark_removed || old != selection)
            }
            EditCommand::DeleteBackward { word } => self.delete(true, word, now),
            EditCommand::DeleteForward { word } => self.delete(false, word, now),
            EditCommand::DeleteTo(to) => {
                validate_range(&self.source, &(to..to))?;
                let range = if self.selection.is_empty() {
                    Selection::new(self.selection.active.offset, to).range()
                } else {
                    self.selection.range()
                };
                let range = self.expand_to_graphemes(range);
                self.apply_replacement(range, "", EditKind::Atomic, now)
            }
            EditCommand::InsertNewline => {
                if self.mode == EditMode::SingleLine {
                    return Ok(false);
                }
                let newline = self.source.find(['\n', '\r']).map_or("\n", |first| {
                    if self.source.as_bytes()[first] == b'\n' {
                        "\n"
                    } else if self.source.as_bytes().get(first + 1) == Some(&b'\n') {
                        "\r\n"
                    } else {
                        "\r"
                    }
                });
                self.apply_replacement(self.selection.range(), newline, EditKind::Atomic, now)
            }
        }
    }

    fn delete(&mut self, backward: bool, word: bool, now: Duration) -> Result<bool, EditError> {
        let offset = self.selection.active.offset;
        let (range, kind) = if self.selection.is_empty() {
            let (other, kind) = if backward {
                let previous = if word {
                    self.previous_word(offset)
                } else {
                    self.previous_grapheme(offset)
                };
                (previous, EditKind::DeleteBackward)
            } else {
                let next = if word {
                    self.next_word(offset)
                } else {
                    self.next_grapheme(offset)
                };
                (next, EditKind::DeleteForward)
            };
            (Selection::new(offset, other).range(), kind)
        } else {
            (self.selection.range(), EditKind::Atomic)
        };
        let range = self.expand_to_graphemes(range);
        self.apply_replacement(range, "", kind, now)
    }
    fn replace_text(
        &mut self,
        range: Range<usize>,
        text: &str,
        kind: EditKind,
        now: Duration,
    ) -> Result<bool, EditError> {
        let text = normalize(self.mode, text);
        self.apply_replacement(range, &text, kind, now)
    }

    pub(super) fn bounded_insertion<'a>(
        &self,
        range: &Range<usize>,
        text: &'a str,
    ) -> Result<(&'a str, bool), EditError> {
        let removed = self
            .source
            .get(range.clone())
            .ok_or(EditError::InvalidRange)?;
        let Some(limit) = self.max_chars else {
            return Ok((text, false));
        };
        let kept = self
            .source
            .chars()
            .count()
            .saturating_sub(removed.chars().count());
        let budget = limit.saturating_sub(kept);
        let truncated = truncate_chars(text, budget);
        Ok((truncated, truncated.len() != text.len()))
    }

    fn apply_replacement(
        &mut self,
        range: Range<usize>,
        text: &str,
        kind: EditKind,
        now: Duration,
    ) -> Result<bool, EditError> {
        let (text, _) = self.bounded_insertion(&range, text)?;
        if range.is_empty() && text.is_empty() {
            validate_range(&self.source, &range)?;
            let had_mark = self.discard_preedit();
            if kind == EditKind::Atomic || had_mark {
                self.group = None;
            }
            return Ok(had_mark);
        }
        let caret = range
            .start
            .checked_add(text.len())
            .ok_or(EditError::InvalidRange)?;
        self.replace_at(range, text, caret, kind, now)
    }
}

fn next_revision(revision: u64) -> Result<u64, EditError> {
    revision.checked_add(1).ok_or(EditError::RevisionExhausted)
}

fn validate_range(text: &str, range: &Range<usize>) -> Result<(), EditError> {
    text.get(range.clone())
        .map(|_| ())
        .ok_or(EditError::InvalidRange)
}
