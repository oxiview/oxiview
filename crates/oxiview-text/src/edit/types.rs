//! Defines owned editor commands, UTF-8 positions, and presentation snapshots.

use std::ops::Range;

/// Which side of a logical position owns the caret at a wrap or directional boundary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Affinity {
    /// The caret follows the preceding logical grapheme.
    Upstream,
    /// The caret precedes the following logical grapheme.
    #[default]
    Downstream,
}

/// A UTF-8 byte offset and visual affinity.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Caret {
    /// Byte offset in the corresponding text.
    pub offset: usize,
    /// Visual side of the position.
    pub affinity: Affinity,
}

impl Caret {
    /// Sets downstream affinity.
    pub const fn new(offset: usize) -> Self {
        Self::with_affinity(offset, Affinity::Downstream)
    }

    /// Sets an explicit visual affinity.
    pub const fn with_affinity(offset: usize, affinity: Affinity) -> Self {
        Self { offset, affinity }
    }
}

/// The fixed anchor and moving end of a selection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    /// Fixed end when extending the selection.
    pub anchor: Caret,
    /// Moving end and caret location.
    pub active: Caret,
}

impl Selection {
    /// Selects the bytes between the two offsets, preserving their direction.
    pub const fn new(anchor: usize, active: usize) -> Self {
        if anchor == active {
            return Self::caret(anchor);
        }
        let start = Caret::new(if anchor < active { anchor } else { active });
        let end = Caret::with_affinity(
            if anchor < active { active } else { anchor },
            Affinity::Upstream,
        );
        if anchor < active {
            Self {
                anchor: start,
                active: end,
            }
        } else {
            Self {
                anchor: end,
                active: start,
            }
        }
    }

    /// Collapses the selection to a downstream caret.
    pub const fn caret(offset: usize) -> Self {
        Self::at(Caret::new(offset))
    }

    /// Collapses the selection to a caret with its existing affinity.
    pub const fn at(caret: Caret) -> Self {
        Self {
            anchor: caret,
            active: caret,
        }
    }

    /// The ascending UTF-8 range, regardless of selection direction.
    pub fn range(self) -> Range<usize> {
        self.anchor.offset.min(self.active.offset)..self.anchor.offset.max(self.active.offset)
    }

    /// Whether the selection has zero logical length.
    pub const fn is_empty(self) -> bool {
        self.anchor.offset == self.active.offset
    }
}

/// Editing policy shared by retained fields and standalone models.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditMode {
    /// Line breaks introduced through text input become spaces.
    SingleLine,
    /// Source line endings are retained.
    MultiLine,
}

/// An editing operation rejected before document mutation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum EditError {
    /// The range was reversed, past the end, or split a UTF-8 scalar.
    #[error("invalid UTF-8 editing range")]
    InvalidRange,
    /// The session, input revision, or event sequence no longer matches the editor.
    #[error("stale text input")]
    StaleInput,
    /// No new revision can be issued.
    #[error("editor revisions exhausted")]
    RevisionExhausted,
}

/// Model operations also usable for commands supplied by a native text system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditCommand {
    /// Move or extend the selection to committed text offsets.
    Select(Selection),
    /// Delete selection or text before the caret.
    DeleteBackward {
        /// Use a word boundary instead of a grapheme boundary.
        word: bool,
    },
    /// Delete selection or text after the caret.
    DeleteForward {
        /// Use a word boundary instead of a grapheme boundary.
        word: bool,
    },
    /// Delete the selection or reach a supplied committed text offset.
    DeleteTo(usize),
    /// Insert a newline in a multiline editor.
    InsertNewline,
}

/// An ordered update from the current native input session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NativeEdit {
    /// Start or update the inline preedit.
    Mark {
        /// Incoming marked text.
        text: String,
        /// Absolute byte range in the current presentation. The default is mark or selection.
        replacement: Option<Range<usize>>,
        /// Byte range relative to the incoming marked text.
        selection: Range<usize>,
    },
    /// Confirm a replacement as one undoable transaction.
    Commit {
        /// Confirmed text.
        text: String,
        /// Absolute byte range in the current presentation. The default is mark or selection.
        replacement: Option<Range<usize>>,
    },
    /// Direct typing, eligible for grouping when it inserts at an unmarked caret.
    Typing {
        /// Typed text.
        text: String,
        /// Absolute byte range in the current presentation. The default is mark or selection.
        replacement: Option<Range<usize>>,
    },
    /// Discard the mark and restore the preceding text and selection.
    Cancel,
    /// A native editing command resolved against the committed source.
    Command(EditCommand),
}

impl NativeEdit {
    pub(super) fn text(&self) -> Option<&str> {
        match self {
            Self::Mark { text, .. } | Self::Commit { text, .. } | Self::Typing { text, .. } => {
                Some(text)
            }
            Self::Cancel | Self::Command(_) => None,
        }
    }
}

/// Text, selection, and mark currently presented by an editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorPresentation<'a> {
    /// Committed text with the pending replacement overlaid, if any.
    pub text: &'a str,
    /// Selection in presented UTF-8 bytes.
    pub selection: Selection,
    /// Marked range in presented UTF-8 bytes.
    pub marked: Option<Range<usize>>,
    /// Changes whenever text, mark, or selection changes in the presentation.
    pub revision: u64,
    /// Changes when the displayed text must be remeasured.
    pub text_revision: u64,
}
