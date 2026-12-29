//! Converts byte-indexed editor snapshots to browser UTF-16 coordinates.

use super::State;
use oxiview_platform::*;
use serde_json::json;

pub(super) fn publish(state: &mut State, command: PlatformCommand) -> Result<(), Error> {
    let msg = match command {
        PlatformCommand::TextInput(input) => {
            if input.as_ref().is_some_and(|s| !s.is_valid()) {
                return Err(Error::OperationFailed("invalid text snapshot".into()));
            }
            if state.snapshot.as_ref().map(|s| s.session) != input.as_ref().map(|s| s.session) {
                state.next_input = 0;
            }
            state.snapshot = input;
            let editor=state.snapshot.as_ref().map(|s|{
                let offset=|byte|s.text.get(..byte).map_or(0,|t|t.encode_utf16().count());
                json!({"session":s.session.0.to_string(),"revision":s.revision.to_string(),
                    "ack":s.acknowledged.to_string(),"text":s.text,"start":offset(s.selection.start),
                    "end":offset(s.selection.end),"markStart":s.marked.as_ref().map(|r|offset(r.start)),"markEnd":s.marked.as_ref().map(|r|offset(r.end)),"marked":s.marked.is_some(),"caret":s.caret.edges(),
                    "readOnly":s.read_only})
            });
            json!({"editor":editor})
        }
        PlatformCommand::SetPointerCursor(cursor) => json!({"cursor":match cursor{
            PointerCursor::Hand=>"pointer",PointerCursor::Text=>"text",PointerCursor::Grab=>"grab",
            PointerCursor::Grabbing=>"grabbing",PointerCursor::ColResize=>"col-resize",PointerCursor::RowResize=>"row-resize",
            PointerCursor::Crosshair=>"crosshair",PointerCursor::NotAllowed=>"not-allowed",_=>"default"
        }}),
        PlatformCommand::Clipboard(ClipboardRequest::Read { id }) => {
            json!({"read":id.0.to_string()})
        }
        PlatformCommand::Clipboard(ClipboardRequest::Write { id, text }) => {
            json!({"write":id.0.to_string(),"text":text})
        }
        PlatformCommand::Close => {
            state.queue.push_back(WindowEvent::Destroyed);
            return Ok(());
        }
        PlatformCommand::EditMenuState(_) => return Ok(()),
        _ => return Err(Error::OperationFailed("unsupported browser command".into())),
    };
    state.commands.push(msg.to_string());
    Ok(())
}

fn invalid(message: &str) -> Error {
    Error::OperationFailed(message.into())
}
fn number(data: &serde_json::Value, key: &str) -> Result<f64, Error> {
    data[key]
        .as_f64()
        .filter(|v| v.is_finite())
        .ok_or_else(|| invalid("invalid numeric event field"))
}

impl super::BrowserPort {
    /// Translates one browser event with logical canvas coordinates and a
    /// monotonic timestamp in milliseconds. The caller drains the queue synchronously.
    /// # Errors
    /// Reports malformed input or an event addressed to a retired window.
    pub fn input(&self, message: &str) -> Result<(), Error> {
        let data: serde_json::Value =
            serde_json::from_str(message).map_err(|_| invalid("invalid browser event"))?;
        let kind = data["kind"]
            .as_str()
            .ok_or_else(|| invalid("missing event kind"))?;
        let timestamp = super::millis(number(&data, "time")?);
        let point = || -> Result<oxiview_base::Point, Error> {
            Ok(oxiview_base::Point::new(
                number(&data, "x")?,
                number(&data, "y")?,
            ))
        };
        let flag = |key: &str| data[key].as_bool().unwrap_or(false);
        let event = match kind {
            "pointermove" => WindowEvent::PointerMoved {
                position: point()?,
                timestamp,
            },
            "pointerdown" | "pointerup" => WindowEvent::PointerButton {
                position: point()?,
                timestamp,
                pressed: kind == "pointerdown",
                button: match data["button"].as_u64() {
                    Some(1) => PointerButton::Middle,
                    Some(2) => PointerButton::Secondary,
                    _ => PointerButton::Primary,
                },
            },
            "pointerleave" => WindowEvent::PointerLeft { timestamp },
            "pointercancel" => WindowEvent::PointerInterrupted { timestamp },
            "wheel" => WindowEvent::Wheel {
                position: point()?,
                delta_x: number(&data, "dx")?,
                delta_y: number(&data, "dy")?,
                timestamp,
            },
            "activate" => WindowEvent::ActivationChanged {
                active: flag("active"),
                timestamp,
            },
            "visible" => WindowEvent::VisibilityChanged {
                visible: flag("visible"),
                timestamp,
            },
            "preferences" => WindowEvent::PreferencesChanged {
                preferences: SystemPreferences {
                    appearance: Some(if flag("dark") {
                        SystemAppearance::Dark
                    } else {
                        SystemAppearance::Light
                    }),
                    reduced_motion: Some(flag("reduced")),
                    ..Default::default()
                },
            },
            "keydown" | "keyup" => {
                let code = data["code"]
                    .as_str()
                    .and_then(KeyCode::from_name)
                    .unwrap_or(KeyCode::Unidentified);
                let key = data["key"].as_str().unwrap_or("");
                let logical = if key == " " {
                    LogicalKey::Named(KeyCode::Space)
                } else if key.chars().count() == 1 {
                    LogicalKey::Character(key.to_lowercase())
                } else {
                    KeyCode::from_name(key).map_or(LogicalKey::Unidentified, LogicalKey::Named)
                };
                WindowEvent::Key {
                    code,
                    logical,
                    pressed: kind == "keydown",
                    repeat: flag("repeat"),
                    timestamp,
                    modifiers: KeyModifiers {
                        shift: flag("shift"),
                        alt: flag("alt"),
                        control: flag("control"),
                        meta: flag("meta"),
                    },
                }
            }
            "redraw" => WindowEvent::RedrawRequested,
            "edit" | "clipboard" | "action" => {
                let mut state = self.lock();
                if state.closed {
                    return Err(Error::WindowDestroyed);
                }
                if let Some(e) = super::editor::edit(&mut state, &data, timestamp)? {
                    state.queue.push_back(e);
                }
                return Ok(());
            }
            _ => return Err(invalid("unknown browser event")),
        };
        self.push(event)
    }
}
