//! Window-local notification queue and its non-modal, viewport-aligned presentation.

mod card;

use crate::theme::ensure_theme;
use oxiview_core::{
    OverlayLayer, OverlayOptions, OverlayPlacement, UiError, View, ViewportAlign,
    ViewportPlacement, component, keyed_for,
};
use oxiview_reactive::{ReactiveError, Signal, effect, signal};
use oxiview_style::{
    Display, FlexDirection, LayoutPatch,
    Length::{Percent, Points},
    StylePatch,
};
use std::{collections::VecDeque, rc::Rc};

/// Severity conveyed by a toast's icon and accessible status.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToastTone {
    /// Informational update.
    #[default]
    Info,
    /// Successful operation.
    Success,
    /// Condition that warrants attention.
    Warning,
    /// Failed operation.
    Error,
}

/// Immutable message and optional one-shot action for a window-thread notification.
#[must_use]
pub struct ToastSpec {
    message: String,
    tone: ToastTone,
    action: Option<(String, Box<dyn FnOnce()>)>,
}

/// Stable identity within the queue that returned it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ToastId(u64);

/// Copyable window-thread handle to notifications owned by the current reactive scope.
#[derive(Clone, Copy)]
pub struct ToastQueue(Signal<Queue>);

/// Non-modal stack that promotes waiting notifications in insertion order.
#[must_use]
pub struct ToastHost {
    queue: ToastQueue,
    placement: ViewportPlacement,
    max_visible: usize,
}

impl ToastSpec {
    /// Creates an informational notification with no action.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            tone: ToastTone::Info,
            action: None,
        }
    }

    /// Uses the corresponding status icon and severity.
    pub fn tone(mut self, tone: ToastTone) -> Self {
        self.tone = tone;
        self
    }

    /// Offers a named action that removes the notification before invoking the callback.
    pub fn action(mut self, label: impl Into<String>, callback: impl FnOnce() + 'static) -> Self {
        self.action = Some((label.into(), Box::new(callback)));
        self
    }
}

impl ToastQueue {
    /// Creates an empty notification queue on the owning window thread.
    ///
    /// # Errors
    /// Returns a reactive error if the current scope cannot allocate the queue.
    pub fn new() -> Result<Self, ReactiveError> {
        Ok(Self(signal(Queue::default())?))
    }

    /// Appends a notification and returns its identity for later dismissal.
    ///
    /// # Errors
    /// Returns a reactive error if the scope is unavailable, IDs are exhausted,
    /// or subscribers fail to settle.
    pub fn push(&self, spec: ToastSpec) -> Result<ToastId, ReactiveError> {
        self.0.update(move |state| {
            let id = ToastId(state.next);
            state.next = state.next.checked_add(1).ok_or(ReactiveError::Exhausted)?;
            let (action_label, callback) = spec.action.unzip();
            let card = Rc::new(Card {
                id,
                message: spec.message,
                tone: spec.tone,
                action_label,
            });
            state.entries.push_back(Entry { card, callback });
            Ok(id)
        })?
    }

    /// Removes a visible or waiting notification. Returns whether it was present.
    ///
    /// # Errors
    /// Returns a reactive error for a disposed queue or a failed subscriber update.
    pub fn dismiss(&self, id: ToastId) -> Result<bool, ReactiveError> {
        Ok(self.take(id)?.is_some())
    }

    fn take(&self, id: ToastId) -> Result<Option<Entry>, ReactiveError> {
        self.0.update(|state| {
            let index = state.entries.iter().position(|entry| entry.card.id == id)?;
            state.entries.remove(index)
        })
    }
}

impl ToastHost {
    /// Creates a bottom-right host showing up to three notifications without stealing focus.
    pub fn new(queue: ToastQueue) -> Self {
        Self {
            queue,
            placement: ViewportPlacement::new(ViewportAlign::End, ViewportAlign::End),
            max_visible: 3,
        }
    }

    /// Sets the alignment, logical-point inset, and offset within the window viewport.
    pub fn placement(mut self, placement: ViewportPlacement) -> Self {
        self.placement = placement;
        self
    }

    /// Sets the maximum number displayed. Zero keeps all notifications waiting.
    pub fn max_visible(mut self, count: usize) -> Self {
        self.max_visible = count;
        self
    }

    /// Builds the retained host. Repeated pushes preserve the focus and identity of visible cards.
    pub fn view(self) -> View {
        ensure_theme(component(move || {
            let visible = signal(Vec::new()).map_err(ui_error)?;
            let queue = self.queue;
            let options = OverlayOptions::new(
                OverlayLayer::Toast,
                OverlayPlacement::Viewport(self.placement),
            );
            Ok(keyed_for(
                visible,
                |card: &Rc<Card>| card.id,
                move |item| Ok(card::view(item.get().map_err(ui_error)?.as_ref(), queue)),
            )
            .style_patch(StylePatch {
                layout: LayoutPatch {
                    display: Some(Display::Flex),
                    flex_direction: Some(FlexDirection::Column),
                    width: Some(Points(360.)),
                    max_width: Some(Percent(1.)),
                    row_gap: Some(Points(8.)),
                    ..Default::default()
                },
                ..Default::default()
            })
            .overlay(options)
            .on_binding(move |host, sender| {
                effect(move || {
                    let cards = queue.0.with(|state| {
                        state
                            .entries
                            .iter()
                            .take(self.max_visible)
                            .map(|entry| Rc::clone(&entry.card))
                            .collect::<Vec<_>>()
                    })?;
                    let show = !cards.is_empty();
                    if visible.set_if_changed(cards)? || !show {
                        sender
                            .set_visible(host, show)
                            .map_err(|error| ReactiveError::User(error.to_string()))?;
                    }
                    Ok(())
                })
                .map(|_| ())
                .map_err(ui_error)
            }))
        }))
    }
}

#[derive(Default)]
struct Queue {
    next: u64,
    entries: VecDeque<Entry>,
}

struct Entry {
    card: Rc<Card>,
    callback: Option<Box<dyn FnOnce()>>,
}

#[derive(PartialEq, Eq)]
struct Card {
    id: ToastId,
    message: String,
    tone: ToastTone,
    action_label: Option<String>,
}

fn ui_error(error: ReactiveError) -> UiError {
    UiError::Reactive(error.to_string())
}
