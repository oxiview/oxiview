//! Keyboard dispatch, shortcuts, and focus navigation for the UI tree.

use super::{
    ActionSource, KeyChord, Keymap, NodeId, UiError, UiTree, View,
    editable::ClipboardRouter,
    interaction::{ArmedActivation, ArmedInput},
};
use oxiview_platform::{
    ClipboardRequest, KeyCode, KeyModifiers, LogicalKey, PlatformCommand, RequestId, WindowEvent,
};
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

/// Maximum time between strokes of a shortcut, measured on the backend clock.
pub const KEY_SEQUENCE_TIMEOUT: Duration = Duration::from_secs(1);

// Host-generated request sequences grow from zero. Framework copies count down
// from the upper end and have distinct identities across trees in a window.
static NEXT_TEXT_COPY_ID: AtomicU64 = AtomicU64::new(u64::MAX);

#[derive(PartialEq, Eq)]
pub(super) enum HeldKey {
    Physical(KeyCode),
    Logical(LogicalKey),
}

impl HeldKey {
    fn from_input(input: &KeyInput<'_>) -> Self {
        if input.code == KeyCode::Unidentified {
            Self::Logical(input.logical.clone())
        } else {
            Self::Physical(input.code)
        }
    }
}

struct KeyInput<'a> {
    code: KeyCode,
    logical: &'a LogicalKey,
    modifiers: KeyModifiers,
    repeat: bool,
    timestamp: Duration,
}

enum TextShortcut {
    Clear,
    Copy,
    SelectAll,
}

impl KeyInput<'_> {
    fn text_shortcut(&self) -> Option<TextShortcut> {
        let key = match self.logical {
            LogicalKey::Named(key) => *key,
            LogicalKey::Unidentified => self.code,
            LogicalKey::Character(c) if c.eq_ignore_ascii_case("a") => KeyCode::KeyA,
            LogicalKey::Character(c) if c.eq_ignore_ascii_case("c") => KeyCode::KeyC,
            _ => return None,
        };
        let m = self.modifiers;
        if key == KeyCode::Escape && m == KeyModifiers::default() {
            return Some(TextShortcut::Clear);
        }
        if m.alt || m.shift || m.control == m.meta {
            return None;
        }
        match key {
            KeyCode::KeyC => Some(TextShortcut::Copy),
            KeyCode::KeyA => Some(TextShortcut::SelectAll),
            _ => None,
        }
    }
}

struct PendingSequence {
    context: NodeId,
    prefix: Vec<KeyChord>,
    deadline: Duration,
}

enum SequenceStep {
    Prefix(KeyChord),
    Action { id: String, repeat: bool },
}

#[derive(Default)]
pub(super) struct KeyboardState {
    sequence: Option<PendingSequence>,
    suppressed: Vec<HeldKey>,
    clipboard: Vec<PlatformCommand>,
    pub(super) clipboard_router: ClipboardRouter,
}

impl KeyboardState {
    pub(super) fn push_clipboard_command(&mut self, command: PlatformCommand) {
        self.clipboard.push(command);
    }

    pub(super) fn clear_sequence(&mut self) {
        self.sequence = None;
    }

    pub(super) fn pending_context(&self) -> Option<NodeId> {
        self.sequence.as_ref().map(|pending| pending.context)
    }

    fn suppress(&mut self, key: HeldKey) {
        if !self.suppressed.contains(&key) {
            self.suppressed.push(key);
        }
    }

    fn release_suppression(&mut self, key: &HeldKey) -> bool {
        if let Some(index) = self.suppressed.iter().position(|held| held == key) {
            self.suppressed.swap_remove(index);
            true
        } else {
            false
        }
    }
}

impl View {
    /// Installs this node as a focus context with the supplied Keymap.
    pub fn keymap(mut self, keymap: Keymap) -> Self {
        self.setup
            .push(Box::new(move |tree, id, _| tree.set_keymap(id, keymap)));
        self
    }
}

impl UiTree {
    /// Appends queued framework clipboard commands (static-text copies and editor
    /// copy/cut/paste requests) to the window host's platform command batch in dispatch order.
    pub fn drain_text_clipboard_commands(&mut self, commands: &mut Vec<PlatformCommand>) {
        commands.append(&mut self.interaction.state.keyboard.clipboard);
    }

    pub(super) fn allocate_clipboard_request_id(&self) -> Result<RequestId, UiError> {
        NEXT_TEXT_COPY_ID
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_sub(1))
            .map(RequestId)
            .map_err(|_| UiError::IdentityExhausted)
    }

    pub(super) fn enqueue_framework_clipboard_write(
        &mut self,
        text: String,
    ) -> Result<RequestId, UiError> {
        let id = self.allocate_clipboard_request_id()?;
        self.interaction
            .state
            .keyboard
            .clipboard_router
            .track_write(id);
        self.interaction
            .state
            .keyboard
            .clipboard
            .push(PlatformCommand::Clipboard(ClipboardRequest::Write {
                id,
                text,
            }));
        Ok(id)
    }

    /// Installs a validated Keymap. A Keymap on the root supplies window defaults.
    pub fn set_keymap(&mut self, id: NodeId, keymap: Keymap) -> Result<(), UiError> {
        let changed = {
            let slot = &mut self.interaction_mut(id)?.keymap;
            if slot.as_ref() != Some(&keymap) {
                *slot = Some(keymap);
                true
            } else {
                false
            }
        };
        if changed {
            self.interaction.state.keyboard.clear_sequence();
        }
        Ok(())
    }

    /// Reads the Keymap attached to a node, if present.
    pub fn keymap(&self, id: NodeId) -> Result<Option<&Keymap>, UiError> {
        self.node(id)?;
        Ok(self
            .interaction
            .node_interactions
            .get(id.slot)
            .and_then(|interaction| interaction.keymap.as_ref()))
    }

    pub(super) fn route_key(
        &mut self,
        event: &WindowEvent,
        consumed: bool,
    ) -> Result<bool, UiError> {
        let WindowEvent::Key {
            code,
            logical,
            modifiers,
            pressed,
            repeat,
            timestamp,
        } = event
        else {
            return Ok(false);
        };
        let input = KeyInput {
            code: *code,
            logical,
            modifiers: *modifiers,
            repeat: *repeat,
            timestamp: *timestamp,
        };
        let held = HeldKey::from_input(&input);
        // A raw Enter cannot supply the chosen candidate. Escape can discard
        // the marked range locally when the input method did not consume it.
        let named = match input.logical {
            LogicalKey::Named(code) => *code,
            LogicalKey::Unidentified => input.code,
            _ => KeyCode::Unidentified,
        };
        if consumed
            || (matches!(named, KeyCode::Enter | KeyCode::Escape)
                && self.handle_preedit_key(named == KeyCode::Escape && *pressed)?)
        {
            self.interaction.state.keyboard.clear_sequence();
            self.take_arm(|source| matches!(source, ArmedInput::Keyboard(_)))?;
            if *pressed {
                self.interaction.state.keyboard.suppress(held);
            } else {
                self.interaction.state.keyboard.release_suppression(&held);
            }
            return Ok(true);
        }
        if !self.accepts_input() {
            return Ok(!pressed && self.interaction.state.keyboard.release_suppression(&held));
        }
        if !pressed {
            if self.interaction.state.keyboard.release_suppression(&held) {
                return Ok(true);
            }
            if let Some(arm) =
                self.take_arm(|source| matches!(source, ArmedInput::Keyboard(key) if *key == held))?
            {
                self.perform_action(
                    arm.target,
                    &arm.action,
                    ActionSource::Keyboard,
                    Some(input.timestamp),
                )?;
                return Ok(true);
            }
            return Ok(false);
        }
        if *repeat && self.interaction.state.keyboard.suppressed.contains(&held) {
            return Ok(true);
        }
        self.interaction.state.keyboard.release_suppression(&held);
        let KeyModifiers {
            shift,
            alt,
            control,
            meta,
        } = input.modifiers;
        if matches!(input.logical, LogicalKey::Named(KeyCode::Tab)) && !alt && !control && !meta {
            self.interaction.state.keyboard.clear_sequence();
            self.tab_focus(shift)?;
            return Ok(true);
        }
        self.transition_focus(self.focused_node(), Some(true))?;
        if self.route_text_shortcut(&input)? {
            self.interaction.state.keyboard.clear_sequence();
            self.interaction.state.keyboard.suppress(held);
            return Ok(true);
        }
        if self.route_shortcut(&input, held)? {
            return Ok(true);
        }
        self.activate_from_key(&input)
    }

    fn route_text_shortcut(&mut self, input: &KeyInput<'_>) -> Result<bool, UiError> {
        let Some(id) = self
            .focused_node()
            .filter(|id| self.is_text_selectable(*id))
        else {
            return Ok(false);
        };
        match input.text_shortcut() {
            Some(TextShortcut::Clear)
                if self.text_selection(id)?.is_some() || self.capture_holder() == Some(id) =>
            {
                self.cancel_text_gesture(id)?;
                self.clear_text_selection(id)?;
            }
            Some(TextShortcut::SelectAll) => self.select_all_text(id)?,
            Some(TextShortcut::Copy) => {
                let Some(text) = self.selected_text(id)? else {
                    return Ok(false);
                };
                self.enqueue_framework_clipboard_write(text)?;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn route_shortcut(&mut self, input: &KeyInput<'_>, held: HeldKey) -> Result<bool, UiError> {
        let pending = self
            .interaction
            .state
            .keyboard
            .sequence
            .take()
            .filter(|pending| {
                input.timestamp < pending.deadline
                    && self.interaction_available(pending.context).unwrap_or(false)
            });
        if let Some(pending) = pending {
            if input.repeat {
                self.interaction.state.keyboard.sequence = Some(pending);
                return Ok(true);
            }
            if let Some(step) = self.sequence_step(pending.context, &pending.prefix, input)? {
                self.finish_step(pending.context, pending.prefix, step, input, held)?;
                return Ok(true);
            }
        }
        let top_modal = self.top_active_modal()?;
        let start = self.focused_node().or(top_modal).unwrap_or(self.arena.root);
        if !self.interaction_available(start)? {
            return Ok(false);
        }
        let mut context = Some(start);
        while let Some(id) = context {
            let parent = self.node(id)?.parent;
            if let Some(step) = self.sequence_step_in_slot(id.slot, &[], input) {
                self.finish_step(id, Vec::new(), step, input, held)?;
                return Ok(true);
            }
            if Some(id) == top_modal {
                break;
            }
            context = match parent {
                Some(p) if top_modal.is_some() && self.is_inert_by_modal(p, None)? => {
                    top_modal.filter(|&m| self.interaction_available(m).unwrap_or(false))
                }
                other => other,
            };
        }
        Ok(false)
    }

    fn sequence_step(
        &self,
        context: NodeId,
        prefix: &[KeyChord],
        input: &KeyInput<'_>,
    ) -> Result<Option<SequenceStep>, UiError> {
        self.node(context)?;
        Ok(self.sequence_step_in_slot(context.slot, prefix, input))
    }

    fn sequence_step_in_slot(
        &self,
        slot: usize,
        prefix: &[KeyChord],
        input: &KeyInput<'_>,
    ) -> Option<SequenceStep> {
        self.interaction
            .node_interactions
            .get(slot)
            .and_then(|interaction| interaction.keymap.as_ref())
            .and_then(|map| {
                map.matching_binding(prefix, input.code, input.logical, input.modifiers)
            })
            .map(|(binding, chord)| {
                if binding.sequence.len() == prefix.len() + 1 {
                    SequenceStep::Action {
                        id: binding.action.clone(),
                        repeat: binding.repeat,
                    }
                } else {
                    SequenceStep::Prefix(chord.clone())
                }
            })
    }

    fn finish_step(
        &mut self,
        context: NodeId,
        mut prefix: Vec<KeyChord>,
        step: SequenceStep,
        input: &KeyInput<'_>,
        held: HeldKey,
    ) -> Result<(), UiError> {
        match step {
            SequenceStep::Prefix(chord) => {
                if !input.repeat {
                    self.take_arm(|source| matches!(source, ArmedInput::Keyboard(_)))?;
                    self.interaction.state.keyboard.suppress(held);
                    prefix.push(chord);
                    self.interaction.state.keyboard.sequence = Some(PendingSequence {
                        context,
                        prefix,
                        deadline: input.timestamp.saturating_add(KEY_SEQUENCE_TIMEOUT),
                    });
                }
            }
            SequenceStep::Action { id, repeat } if !input.repeat || repeat => {
                self.take_arm(|source| matches!(source, ArmedInput::Keyboard(_)))?;
                if !prefix.is_empty() {
                    self.interaction.state.keyboard.suppress(held);
                }
                self.perform_focused_action(&id, input.timestamp)?;
            }
            SequenceStep::Action { .. } => {}
        }
        Ok(())
    }

    fn activate_from_key(&mut self, input: &KeyInput<'_>) -> Result<bool, UiError> {
        if matches!(input.logical, LogicalKey::Named(KeyCode::Escape)) && !input.repeat {
            if self
                .take_arm(|source| matches!(source, ArmedInput::Keyboard(_)))?
                .is_some()
            {
                return Ok(true);
            }
            if input.modifiers == KeyModifiers::default() && self.dismiss_on_escape()? {
                self.interaction
                    .state
                    .keyboard
                    .suppress(HeldKey::from_input(input));
                return Ok(true);
            }
            return Ok(false);
        }
        if input.modifiers != KeyModifiers::default() {
            return Ok(false);
        }
        let Some(target) = self.focused_node() else {
            return Ok(false);
        };
        let Some(action) = self.activation_action(target)?.map(str::to_owned) else {
            return Ok(false);
        };
        match input.logical {
            LogicalKey::Named(KeyCode::Space) => {
                if !input.repeat {
                    self.set_armed(Some(ArmedActivation {
                        target,
                        action,
                        input: ArmedInput::Keyboard(HeldKey::from_input(input)),
                    }))?;
                }
                Ok(true)
            }
            LogicalKey::Named(KeyCode::Enter) => {
                if !input.repeat {
                    self.take_arm(|source| matches!(source, ArmedInput::Keyboard(_)))?;
                    self.perform_action(
                        target,
                        &action,
                        ActionSource::Keyboard,
                        Some(input.timestamp),
                    )?;
                }
                Ok(true)
            }
            _ => Ok(false),
        }
    }
}
