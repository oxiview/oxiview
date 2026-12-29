//! Projects DOM UTF-16 offsets onto the latest acknowledged Rust editor snapshot.
//! Only plain editing messages cross this boundary. Clipboard errors contain no text.

use super::State;
use oxiview_platform::{
    ClipboardResponse, EditAction, Error, RequestId, TextCommitKind, TextEditingCommand,
    TextInputEdit, TextInputEvent, TextInputSnapshot, WindowEvent,
};
use serde_json::Value;
use std::{ops::Range, time::Duration};

fn invalid() -> Error {
    Error::OperationFailed("invalid browser editor message".into())
}

fn identifier(value: &Value) -> Result<u64, Error> {
    value
        .as_str()
        .and_then(|s| s.parse().ok())
        .ok_or_else(invalid)
}

fn units(value: &Value) -> Result<usize, Error> {
    value
        .as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(invalid)
}

fn byte_position(text: &str, mut offset: usize) -> Option<usize> {
    for (byte, ch) in text.char_indices() {
        if offset == 0 {
            return Some(byte);
        }
        offset = offset.checked_sub(ch.len_utf16())?;
    }
    (offset == 0).then_some(text.len())
}

fn byte_range(text: &str, start: usize, end: usize) -> Result<Range<usize>, Error> {
    if start > end {
        return Err(invalid());
    }
    let start = byte_position(text, start).ok_or_else(invalid)?;
    let end = byte_position(text, end).ok_or_else(invalid)?;
    Ok(start..end)
}

fn action(op: &str, timestamp: Duration) -> Result<WindowEvent, Error> {
    let action = match op {
        "selectAll" => EditAction::SelectAll,
        "copy" => EditAction::Copy,
        "cut" => EditAction::Cut,
        "paste" => EditAction::Paste,
        "undo" => EditAction::Undo,
        "redo" => EditAction::Redo,
        _ => return Err(invalid()),
    };
    Ok(WindowEvent::EditAction { action, timestamp })
}

fn clipboard(data: &Value, current: bool) -> Result<WindowEvent, Error> {
    let id = RequestId(identifier(&data["id"])?);
    let result = if current && data["ok"].as_bool() == Some(true) {
        match data["op"].as_str() {
            Some("write") => Ok(ClipboardResponse::Written),
            Some("read") => Ok(ClipboardResponse::Read(Some(
                data["text"].as_str().ok_or_else(invalid)?.to_owned(),
            ))),
            _ => return Err(invalid()),
        }
    } else {
        // Still retire the request in the framework's router on denial or refocus.
        Err("clipboard operation unavailable or stale".to_owned())
    };
    Ok(WindowEvent::Clipboard { id, result })
}

fn replacement(
    snapshot: &TextInputSnapshot,
    data: &Value,
    op: &str,
) -> Result<TextInputEdit, Error> {
    let range = byte_range(&snapshot.text, units(&data["start"])?, units(&data["end"])?)?;
    if let Some(marked) = &snapshot.marked
        && (marked != &range || op == "type")
    {
        return Err(invalid());
    }
    let text = data["text"].as_str().ok_or_else(invalid)?.to_owned();
    if op == "mark" {
        let selection = byte_range(
            &text,
            units(&data["selectStart"])?,
            units(&data["selectEnd"])?,
        )?;
        return Ok(TextInputEdit::SetMarked {
            range,
            text,
            selection,
        });
    }
    let kind = if op == "commit" {
        TextCommitKind::Composition
    } else {
        TextCommitKind::Typing
    };
    Ok(TextInputEdit::Commit { range, text, kind })
}

fn command(op: &str, select: bool) -> Result<TextEditingCommand, Error> {
    use TextEditingCommand as Cmd;
    Ok(match op {
        "left" => Cmd::MoveLeft { select },
        "right" => Cmd::MoveRight { select },
        "wordLeft" => Cmd::MoveWordLeft { select },
        "wordRight" => Cmd::MoveWordRight { select },
        "home" => Cmd::MoveLineStart { select },
        "end" => Cmd::MoveLineEnd { select },
        "backspace" => Cmd::DeleteBackward,
        "delete" => Cmd::DeleteForward,
        "wordBackspace" => Cmd::DeleteWordBackward,
        "wordDelete" => Cmd::DeleteWordForward,
        "lineBackspace" => Cmd::DeleteToLineStart,
        "lineDelete" => Cmd::DeleteToLineEnd,
        _ => return Err(invalid()),
    })
}

pub(super) fn edit(
    state: &mut State,
    data: &Value,
    timestamp: Duration,
) -> Result<Option<WindowEvent>, Error> {
    let current = state.snapshot.as_ref().is_some_and(|s| {
        identifier(&data["session"]).ok() == Some(s.session.0)
            && identifier(&data["revision"]).ok() == Some(s.revision)
            && identifier(&data["ack"]).ok() == Some(s.acknowledged)
    });
    if data["kind"] == "clipboard" {
        return clipboard(data, current).map(Some);
    }
    let Some(snapshot) = state.snapshot.as_ref().filter(|_| current) else {
        return Ok(None);
    };
    let op = data["op"].as_str().ok_or_else(invalid)?;
    if data["kind"] == "action" {
        return action(op, timestamp).map(Some);
    }
    let edit = match op {
        "cancel" if snapshot.marked.is_none() => return Ok(None),
        "cancel" => TextInputEdit::Cancel,
        "type" | "mark" | "commit" if snapshot.read_only => return Ok(None),
        "type" | "mark" | "commit" => replacement(snapshot, data, op)?,
        _ => TextInputEdit::Command(command(op, data["select"].as_bool().unwrap_or(false))?),
    };
    state.next_input = state
        .next_input
        .max(snapshot.acknowledged)
        .checked_add(1)
        .ok_or_else(invalid)?;
    Ok(Some(WindowEvent::TextInput(TextInputEvent {
        session: snapshot.session,
        revision: snapshot.revision,
        sequence: state.next_input,
        timestamp,
        edit,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn active() -> State {
        let s = TextInputSnapshot {
            session: oxiview_platform::TextInputSession(17),
            revision: 5,
            acknowledged: 9,
            text: "A🐍中".into(),
            selection: 1..5,
            marked: None,
            caret: oxiview_base::Rect::new(10., 20., 11., 36.),
            geometry: Vec::new(),
            read_only: false,
            secure: false,
            can_undo: false,
            can_redo: false,
        };
        State {
            snapshot: Some(s),
            ..State::default()
        }
    }

    #[test]
    fn selection_utf16_units_reject_split_surrogates() -> Result<(), Error> {
        assert_eq!(byte_range("A🐍中", 1, 3)?, 1..5);
        for (a, b) in [(2, 3), (1, 2), (3, 2), (4, 5), (5, 5), (0, usize::MAX)] {
            assert!(byte_range("A🐍中", a, b).is_err());
        }
        Ok(())
    }

    #[test]
    fn composition_translates_selection_and_ignores_stale_callbacks() -> Result<(), Error> {
        let mut state = active();
        let mut data = json!({"kind":"edit","op":"mark","session":"17","revision":"5","ack":"9",
            "start":1,"end":3,"text":"中文","selectStart":2,"selectEnd":2});
        let at = Duration::ZERO;
        let Some(WindowEvent::TextInput(mark)) = edit(&mut state, &data, at)? else {
            return Err(invalid());
        };
        assert_eq!(mark.sequence, 10);
        assert_eq!(
            mark.edit,
            TextInputEdit::SetMarked {
                range: 1..5,
                text: "中文".into(),
                selection: 6..6
            }
        );
        for key in ["session", "revision", "ack"] {
            let old = data[key].take();
            data[key] = json!("2");
            assert!(edit(&mut state, &data, at)?.is_none());
            data[key] = old;
        }
        Ok(())
    }

    #[test]
    fn clipboard_denied_and_stale_replies_retire_the_request() -> Result<(), Error> {
        let mut state = active();
        for (ok, session) in [(false, "17"), (true, "16")] {
            let data = json!({"kind":"clipboard","id":"27","op":"write","ok":ok,
                "session":session,"revision":"5","ack":"9"});
            let event = edit(&mut state, &data, Duration::ZERO)?;
            assert!(matches!(
                event,
                Some(WindowEvent::Clipboard {
                    id: RequestId(27),
                    result: Err(_)
                })
            ));
        }
        Ok(())
    }
}
