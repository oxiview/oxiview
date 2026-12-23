//! Applies native callbacks in capture order. Text waits for the preceding
//! input turn's snapshot, including focus changes from clicks or Tab.

use oxiview_base::Rect;
use oxiview_platform::{
    TextCommitKind, TextInputEdit, TextInputEvent, TextInputSession, TextInputSnapshot, WindowEvent,
};
use std::{collections::VecDeque, ops::Range, time::Duration};

pub(super) enum Capture {
    Event(WindowEvent),
    Begin,
    Mark(String, usize),
    Result(String),
    End,
    Unit(u16),
    Character(char),
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Source(TextInputSession, u64);

struct Pending {
    capture: Capture,
    timestamp: Duration,
    source: Option<Source>,
}

struct Editor {
    source: Source,
    sequence: u64,
    acknowledged: u64,
    replacement: Range<usize>,
    marked: bool,
    caret: Rect,
}

impl Editor {
    fn new(snapshot: TextInputSnapshot) -> Self {
        Self {
            source: Source(snapshot.session, snapshot.revision),
            sequence: snapshot.acknowledged,
            acknowledged: snapshot.acknowledged,
            marked: snapshot.marked.is_some(),
            replacement: snapshot.marked.unwrap_or(snapshot.selection),
            caret: snapshot.caret,
        }
    }

    fn send(&mut self, timestamp: Duration, edit: TextInputEdit) -> Option<WindowEvent> {
        self.sequence = self.sequence.checked_add(1)?;
        Some(WindowEvent::TextInput(TextInputEvent {
            session: self.source.0,
            revision: self.source.1,
            sequence: self.sequence,
            timestamp,
            edit,
        }))
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Composition {
    #[default]
    Idle,
    Bound(Source),
    Retired,
}

#[derive(Default)]
pub(super) struct Queue {
    editor: Option<Editor>,
    composition: Composition,
    high: Option<u16>,
    pending: VecDeque<Pending>,
    in_flight: usize,
}

impl Queue {
    pub(super) fn caret(&self) -> Option<Rect> {
        self.editor.as_ref().map(|editor| editor.caret)
    }

    /// Returns whether a native composition must be retired before the new snapshot is used.
    pub(super) fn publish(&mut self, snapshot: Option<TextInputSnapshot>) -> bool {
        let mut next = snapshot
            .filter(|snapshot| !snapshot.read_only && snapshot.is_valid())
            .map(Editor::new);
        if let (Some(old), Some(new)) = (&self.editor, &mut next)
            && old.source.0 == new.source.0
        {
            if old.source.1 > new.source.1 || old.acknowledged > new.acknowledged {
                return false;
            }
            new.sequence = new.sequence.max(old.sequence);
        }
        let changed = self.editor.as_ref().map(|e| e.source) != next.as_ref().map(|e| e.source);
        self.editor = next;
        if changed {
            self.high = None;
            if matches!(self.composition, Composition::Bound(_)) {
                self.composition = Composition::Retired;
                return true;
            }
        }
        false
    }

    pub(super) fn blur(&mut self, now: Duration) {
        // End the mark in capture order. Earlier characters and confirmed
        // compositions still belong to the field that is losing focus.
        self.push(Capture::End, now);
    }

    pub(super) fn push(&mut self, capture: Capture, now: Duration) {
        self.pending.push_back(Pending {
            capture,
            timestamp: now,
            source: self.editor.as_ref().map(|editor| editor.source),
        });
    }

    pub(super) fn complete(&mut self) {
        self.in_flight = self.in_flight.saturating_sub(1);
    }

    pub(super) fn take(&mut self) -> Option<WindowEvent> {
        loop {
            // Ordinary input can stream until an edit requires the current
            // selection. A flush acknowledges exactly one delivered event.
            if self.in_flight != 0
                && !matches!(
                    self.pending.front(),
                    Some(Pending {
                        capture: Capture::Event(_),
                        ..
                    })
                )
            {
                return None;
            }
            let Pending {
                capture,
                timestamp: now,
                source,
            } = self.pending.pop_front()?;
            // An IME callback was produced for a particular native document.
            // A queued click or Tab may have changed it before this flush.
            if matches!(
                capture,
                Capture::Begin | Capture::Mark(..) | Capture::Result(_)
            ) && source != self.editor.as_ref().map(|editor| editor.source)
            {
                self.composition = Composition::Retired;
                continue;
            }
            let event = match capture {
                Capture::Event(event) => Some(event),
                other => self.edit(other, now),
            };
            if let Some(event) = event {
                self.in_flight = self.in_flight.saturating_add(1);
                return Some(event);
            }
        }
    }

    fn edit(&mut self, capture: Capture, now: Duration) -> Option<WindowEvent> {
        if matches!(capture, Capture::Begin) {
            self.composition = self.editor.as_ref().map_or(Composition::Retired, |editor| {
                Composition::Bound(editor.source)
            });
            self.high = None;
            return None;
        }
        if matches!(capture, Capture::End) {
            self.high = None;
            let active = std::mem::take(&mut self.composition);
            let editor = self.editor.as_mut()?;
            return if editor.marked && active == Composition::Bound(editor.source) {
                editor.send(now, TextInputEdit::Cancel)
            } else {
                None
            };
        }
        let editor = self.editor.as_mut()?;
        let range = editor.replacement.clone();
        let edit = match capture {
            Capture::Unit(unit) => typing(scalar(&mut self.high, unit)?, range)?,
            Capture::Character(ch) => typing(ch, range)?,
            Capture::Mark(text, cursor) if self.composition != Composition::Retired => {
                self.composition = Composition::Bound(editor.source);
                if text.is_empty() {
                    if !editor.marked {
                        return None;
                    }
                    TextInputEdit::Cancel
                } else {
                    let position = caret_byte(&text, cursor);
                    TextInputEdit::SetMarked {
                        range,
                        text,
                        selection: position..position,
                    }
                }
            }
            Capture::Result(text) if self.composition != Composition::Retired => {
                self.composition = Composition::Idle;
                TextInputEdit::Commit {
                    range,
                    text,
                    kind: TextCommitKind::Composition,
                }
            }
            _ => return None,
        };
        editor.send(now, edit)
    }
}

fn typing(ch: char, range: Range<usize>) -> Option<TextInputEdit> {
    // Controls (including Enter, Tab, Backspace and Ctrl+letter) go through Keymaps.
    (!ch.is_control()).then(|| TextInputEdit::Commit {
        range,
        text: ch.to_string(),
        kind: TextCommitKind::Typing,
    })
}

fn scalar(high: &mut Option<u16>, unit: u16) -> Option<char> {
    let first = high.take();
    match unit {
        0xd800..=0xdbff => {
            *high = Some(unit);
            None
        }
        0xdc00..=0xdfff => char::decode_utf16([first?, unit]).next()?.ok(),
        _ => char::from_u32(u32::from(unit)),
    }
}

fn caret_byte(text: &str, mut units: usize) -> usize {
    for (index, ch) in text.char_indices() {
        if units < ch.len_utf16() {
            return index;
        }
        units -= ch.len_utf16();
    }
    text.len()
}
