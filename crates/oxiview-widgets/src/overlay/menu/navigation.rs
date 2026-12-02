//! Focus-context bindings for menu traversal and layout-aware initial-letter matching.

use super::{CANCEL, CHOOSE, Row};
use oxiview_core::{Action, KeyBinding, KeyChord, Keymap, UiError, View};
use oxiview_platform::{KeyCode, KeyModifiers, LogicalKey};
use std::{collections::BTreeMap, rc::Rc};

#[derive(Clone, Copy)]
enum Move {
    Previous,
    Next,
    First,
    Last,
}

impl Move {
    fn destination(self, rows: &[usize], current: Option<usize>) -> Option<usize> {
        match (self, current) {
            (Self::First, _) | (Self::Next, None) => rows.first(),
            (Self::Last, _) | (Self::Previous, None) => rows.last(),
            (Self::Next, Some(current)) => rows
                .get(rows.partition_point(|&index| index <= current))
                .or(rows.first()),
            (Self::Previous, Some(current)) => rows
                .get(..rows.partition_point(|&index| index < current))?
                .last()
                .or(rows.last()),
        }
        .copied()
    }
}

pub(super) fn bind_trigger(view: View, action: &'static str) -> View {
    view.on_setup(move |tree, trigger| {
        let chords = [KeyCode::ArrowDown, KeyCode::Enter, KeyCode::Space].map(named);
        let mut bindings: Vec<_> = chords
            .iter()
            .map(|chord| KeyBinding::new(action, [chord.clone()]))
            .collect();
        if let Some(existing) = tree.keymap(trigger)? {
            bindings.extend(
                existing
                    .effective_bindings()
                    .filter(|binding| {
                        !binding
                            .sequence
                            .first()
                            .is_some_and(|chord| chords.contains(chord))
                    })
                    .cloned(),
            );
        }
        tree.set_keymap(trigger, keymap(bindings)?)
    })
}

pub(super) fn bind(mut view: View, rows: &[Row]) -> Result<View, UiError> {
    let mut enabled = Vec::new();
    let mut initials: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (index, row) in rows.iter().enumerate().filter(|(_, r)| r.enabled()) {
        enabled.push(index);
        if let Some(initial) = row
            .label()
            .and_then(|label| label.trim_start().chars().next())
        {
            // Captured logical letters are lowercase even when Shift was held.
            let key: String = initial.to_lowercase().collect();
            initials.entry(key).or_default().push(index);
        }
    }
    let enabled: Rc<[usize]> = enabled.into();
    let mut bindings = vec![
        KeyBinding::new(CHOOSE, [named(KeyCode::Enter)]),
        KeyBinding::new(CHOOSE, [named(KeyCode::Space)]),
        KeyBinding::new(CANCEL, [named(KeyCode::Escape)]),
    ];
    for (key, action, description, movement) in [
        (
            KeyCode::ArrowDown,
            "oxiview.menu.next",
            "Next menu item",
            Move::Next,
        ),
        (
            KeyCode::ArrowUp,
            "oxiview.menu.previous",
            "Previous menu item",
            Move::Previous,
        ),
        (
            KeyCode::Home,
            "oxiview.menu.first",
            "First menu item",
            Move::First,
        ),
        (
            KeyCode::End,
            "oxiview.menu.last",
            "Last menu item",
            Move::Last,
        ),
    ] {
        bindings.push(KeyBinding::new(action, [named(key)]).repeatable());
        view = move_action(
            view,
            Action::new(action, description),
            movement,
            enabled.clone(),
        );
    }
    for (initial, rows) in initials {
        let action = format!("oxiview.menu.initial.{initial}");
        let description = format!("Focus a menu item starting with {initial}");
        for shift in [false, true] {
            let modifiers = KeyModifiers {
                shift,
                ..Default::default()
            };
            let key = KeyChord::logical(LogicalKey::Character(initial.clone()), modifiers);
            bindings.push(KeyBinding::new(&action, [key]));
        }
        view = move_action(
            view,
            Action::new(action, description),
            Move::Next,
            rows.into(),
        );
    }
    Ok(view.keymap(keymap(bindings)?))
}

fn named(key: KeyCode) -> KeyChord {
    KeyChord::logical(LogicalKey::Named(key), KeyModifiers::default())
}

fn keymap(bindings: Vec<KeyBinding>) -> Result<Keymap, UiError> {
    Keymap::new(bindings).map_err(|error| UiError::View(error.to_string()))
}

fn move_action(view: View, action: Action, movement: Move, rows: Rc<[usize]>) -> View {
    view.on_action(action, move |event, tree, commands| {
        let Ok(children) = tree.children(event.target) else {
            return;
        };
        let current = tree
            .focused_node()
            .and_then(|focused| children.iter().position(|&id| id == focused));
        if let Some(id) = movement
            .destination(&rows, current)
            .and_then(|index| children.get(index))
        {
            commands.focus(*id);
        }
    })
}
