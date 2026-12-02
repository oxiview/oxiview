//! Tracks successive primary presses and drags over a selectable paragraph.

use super::{Handler, PointerEventKind, UiCommands};
use crate::ui::{
    FocusPolicy, NodeId, UiError, UiTree,
    commands::{Command, Work},
};
use oxiview_base::Point;
use oxiview_platform::PointerButton;
use std::time::Duration;

const MULTI_CLICK_INTERVAL: Duration = Duration::from_millis(500);
const CLICK_RADIUS_POINTS: f64 = 4.0;

#[derive(Clone, Copy)]
pub(super) struct TextClick {
    target: NodeId,
    position: Point,
    timestamp: Duration,
    count: u8,
}

impl TextClick {
    fn near(self, position: Point) -> bool {
        (self.position.x() - position.x()).hypot(self.position.y() - position.y())
            <= CLICK_RADIUS_POINTS
    }
}

#[derive(Clone, Copy, Default)]
pub(super) enum TextGesture {
    #[default]
    Idle,
    Pressed(TextClick),
    Dragging(TextClick),
    Released(TextClick),
}

impl TextGesture {
    fn active(self) -> Option<TextClick> {
        match self {
            Self::Pressed(click) | Self::Dragging(click) => Some(click),
            Self::Idle | Self::Released(_) => None,
        }
    }

    fn next_click(self, target: NodeId, position: Point, timestamp: Duration) -> TextClick {
        let count = match self {
            Self::Released(last)
                if last.target == target
                    && last.count < 3
                    && last.near(position)
                    && timestamp
                        .checked_sub(last.timestamp)
                        .is_some_and(|elapsed| elapsed <= MULTI_CLICK_INTERVAL) =>
            {
                last.count + 1
            }
            _ => 1,
        };
        TextClick {
            target,
            position,
            timestamp,
            count,
        }
    }

    fn moved(self, position: Point, released: bool) -> Self {
        match self {
            Self::Pressed(click) if click.near(position) => {
                if released {
                    Self::Released(click)
                } else {
                    self
                }
            }
            Self::Pressed(click) | Self::Dragging(click) if !released => Self::Dragging(click),
            _ => Self::Idle,
        }
    }
}

impl UiTree {
    pub(super) fn route_text_selection(
        &mut self,
        kind: PointerEventKind,
        button: Option<PointerButton>,
        route: &[NodeId],
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<bool, UiError> {
        if !self.accepts_input() {
            return Ok(false);
        }
        let pointer = &self.interaction.pointer;
        let position = pointer.position;
        let primary = button == Some(PointerButton::Primary);
        if kind == PointerEventKind::Down && primary {
            let Some(target) = self.selection_press_target(route)? else {
                return Ok(false);
            };
            let click = pointer
                .text_gesture
                .next_click(target, position, pointer.timestamp);
            let local = self.pointer_local_position(target, position)?;
            self.transition_focus(Some(target), Some(false))?;
            self.set_armed(None)?;
            self.begin_text_selection(target, local, click.count)?;
            self.apply(Command::Capture(target), handler, work)?;
            self.interaction.pointer.text_gesture = TextGesture::Pressed(click);
            return Ok(true);
        }
        let released = kind == PointerEventKind::Up && primary;
        if !released && kind != PointerEventKind::Move {
            return Ok(false);
        }
        let gesture = pointer.text_gesture;
        let Some(click) = gesture.active() else {
            return Ok(false);
        };
        let target = click.target;
        if route.first() != Some(&target) || pointer.capture != Some(target) {
            return Ok(false);
        }
        let release_capture = released && !pointer.pressed.is_empty();
        let local = self.pointer_local_position(target, position)?;
        self.extend_text_selection(target, local, click.count)?;
        self.interaction.pointer.text_gesture = gesture.moved(position, released);
        if release_capture {
            // The generic pointer route releases automatically on the last button up.
            self.release_text_capture(target)?;
        }
        Ok(true)
    }

    fn selection_press_target(&self, route: &[NodeId]) -> Result<Option<NodeId>, UiError> {
        let Some(index) = route.iter().position(|&id| self.is_text_selectable(id)) else {
            return Ok(None);
        };
        let target = route[index];
        if self.capture_holder().is_some_and(|holder| holder != target)
            || !self.focus_eligible(target)?
        {
            return Ok(None);
        }
        // Passive inline content shares the paragraph; an embedded control owns
        // its own focus, activation, and pointer handlers.
        for &child in &route[..index] {
            let node = self.node(child)?;
            if node.blocks_interaction()
                || node.focus_policy != FocusPolicy::None
                || self.interaction.handlers.contains(child.slot)
                || self.activation_action(child)?.is_some()
            {
                return Ok(None);
            }
        }
        Ok(Some(target))
    }

    pub(in crate::ui) fn cancel_text_gesture(&mut self, id: NodeId) -> Result<(), UiError> {
        if self.take_text_capture(id) {
            self.direct_command(Command::Release(id))?;
        }
        Ok(())
    }

    pub(in crate::ui) fn blur_text_gesture(&mut self, id: NodeId) -> Result<(), UiError> {
        if self.take_text_capture(id) {
            self.release_text_capture(id)?;
        }
        Ok(())
    }

    fn take_text_capture(&mut self, id: NodeId) -> bool {
        let gesture = self.interaction.pointer.text_gesture;
        if matches!(gesture, TextGesture::Pressed(c) | TextGesture::Dragging(c) | TextGesture::Released(c) if c.target == id)
        {
            self.interaction.pointer.text_gesture = TextGesture::Idle;
        }
        gesture.active().is_some_and(|click| click.target == id)
            && self.interaction.pointer.capture == Some(id)
    }

    fn release_text_capture(&mut self, id: NodeId) -> Result<(), UiError> {
        // Focus callbacks and subtree removal can release or replace capture
        // before this queued operation is applied.
        let mut commands = UiCommands::new(self);
        commands.push(Command::Mutation(
            self.root(),
            Box::new(move |tree, handler, work| {
                if tree.capture_holder() == Some(id) {
                    tree.apply(Command::Release(id), handler, work)?;
                }
                Ok(())
            }),
        ));
        self.enqueue(commands)
    }
}
