//! Delayed-exit conditional mounting with interruptible enter and exit transitions.

use super::{
    AnimationStatus, NodeId, UiError, UiTree, View,
    commands::Command,
    view::{as_reactive, as_ui, node},
};
use oxiview_reactive::{Scope, Signal, effect};
use oxiview_style::{
    Display, Style, TransformOrigin,
    motion::{Easing, MotionSpec},
};
use std::{cell::RefCell, rc::Rc, time::Duration};

/// Visual endpoint and motion timing for a [`presence_show`] conditional branch.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct PresenceSpec {
    /// Motion curve used when transitioning into the visible state.
    pub enter: MotionSpec,
    /// Motion curve used when transitioning into the exiting state before unmount.
    pub exit: MotionSpec,
    /// Opacity at the start of enter and end of exit (`0.0..=1.0`).
    pub hidden_opacity: f64,
    /// Uniform scale at the start of enter and end of exit.
    pub hidden_scale: f64,
    /// Subtree Gaussian blur sigma in logical points at the start of enter and end of exit.
    pub hidden_blur: f64,
}

impl Default for PresenceSpec {
    fn default() -> Self {
        Self {
            enter: MotionSpec::Timed {
                duration: Duration::from_millis(160),
                easing: Easing::EaseOut,
            },
            exit: MotionSpec::Timed {
                duration: Duration::from_millis(120),
                easing: Easing::EaseIn,
            },
            hidden_opacity: 0.0,
            hidden_scale: 1.0,
            hidden_blur: 0.0,
        }
    }
}

impl PresenceSpec {
    /// Creates a presence specification with explicit enter and exit curves.
    pub const fn new(enter: MotionSpec, exit: MotionSpec) -> Self {
        Self {
            enter,
            exit,
            hidden_opacity: 0.0,
            hidden_scale: 1.0,
            hidden_blur: 0.0,
        }
    }

    /// Sets the hidden endpoint opacity (`0.0..=1.0`).
    pub const fn with_hidden_opacity(mut self, opacity: f64) -> Self {
        self.hidden_opacity = opacity;
        self
    }

    /// Sets the hidden endpoint uniform scale factor.
    pub const fn with_hidden_scale(mut self, scale: f64) -> Self {
        self.hidden_scale = scale;
        self
    }

    /// Sets the hidden endpoint subtree blur standard deviation in logical points.
    pub const fn with_hidden_blur(mut self, blur: f64) -> Self {
        self.hidden_blur = blur;
        self
    }

    fn visible_style(&self) -> Style {
        let mut style = Style::default();
        style.layout.display = Display::Block;
        style.transform_origin = TransformOrigin::CENTER;
        style.hit_test = false;
        style
    }

    fn hidden_style(&self) -> Style {
        Style {
            opacity: self.hidden_opacity,
            scale: self.hidden_scale,
            blur: self.hidden_blur,
            ..self.visible_style()
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Unmounted,
    Visible,
    Exiting,
}

struct PresenceState {
    child: Option<NodeId>,
    phase: Phase,
}

/// Creates a real container whose conditional child remains mounted during its
/// exit transition and unmounts automatically once the exit motion settles.
///
/// Under reduced motion, hiding unmounts the child immediately without delay.
/// Flipping `condition` back to `true` mid-exit cancels the pending unmount and
/// smoothly retargets the wrapper back to visible.
pub fn presence_show(
    condition: Signal<bool>,
    spec: PresenceSpec,
    factory: impl Fn() -> Result<View, UiError> + 'static,
) -> View {
    let factory = Rc::new(factory);
    let mut view = node().style(spec.visible_style());
    view.setup.push(Box::new(move |tree, container, owner| {
        let sender = tree.commands.mailbox.scoped(owner);
        let state = Rc::new(RefCell::new(PresenceState {
            child: None,
            phase: Phase::Unmounted,
        }));
        effect(move || {
            let visible = condition.get()?;
            let state = Rc::clone(&state);
            let factory = Rc::clone(&factory);
            let spec = spec.clone();
            sender
                .mutate(
                    container,
                    Box::new(move |tree, handler, work| {
                        let context = PresenceContext {
                            container,
                            owner,
                            spec: &spec,
                            state: &state,
                        };
                        reconcile_presence(tree, visible, &context, &*factory, handler, work)
                    }),
                )
                .map_err(as_reactive)
        })
        .map_err(as_ui)?;
        Ok(())
    }));
    view
}

struct PresenceContext<'a> {
    container: NodeId,
    owner: oxiview_reactive::Owner,
    spec: &'a PresenceSpec,
    state: &'a Rc<RefCell<PresenceState>>,
}

fn reconcile_presence(
    tree: &mut UiTree,
    visible: bool,
    context: &PresenceContext<'_>,
    factory: &impl Fn() -> Result<View, UiError>,
    handler: &mut super::pointer::Handler<'_>,
    work: &mut super::commands::Work,
) -> Result<(), UiError> {
    let container = context.container;
    let owner = context.owner;
    let spec = context.spec;
    let state = context.state;
    let (phase, current_child) = {
        let guard = state.try_borrow().map_err(|_| UiError::CommandBufferBusy)?;
        (guard.phase, guard.child)
    };
    if visible {
        tree.clear_animation_driver(container)?;
        if phase == Phase::Exiting && current_child.is_some_and(|id| tree.contains(id)) {
            state
                .try_borrow_mut()
                .map_err(|_| UiError::CommandBufferBusy)?
                .phase = Phase::Visible;
            tree.apply(Command::Visible(container, true), handler, work)?;
            tree.transition_style(container, spec.visible_style(), spec.enter)?;
            return Ok(());
        }
        if current_child.is_none_or(|id| !tree.contains(id)) {
            let child = owner
                .run(|| {
                    let scope = Scope::new()?;
                    let child = scope.owner().run(|| {
                        let view = factory().map_err(as_reactive)?;
                        tree.mount_view(container, view).map_err(as_reactive)
                    })?;
                    tree.node_mut(child)
                        .map_err(as_reactive)?
                        .scopes
                        .push(scope);
                    Ok(child)
                })
                .map_err(as_ui)?;
            let mut guard = state
                .try_borrow_mut()
                .map_err(|_| UiError::CommandBufferBusy)?;
            guard.child = Some(child);
            guard.phase = Phase::Visible;
        }
        tree.apply(Command::Visible(container, true), handler, work)?;
        if tree.reduced_motion() {
            tree.set_style(container, spec.visible_style())?;
        } else {
            tree.set_style(container, spec.hidden_style())?;
            tree.transition_style(container, spec.visible_style(), spec.enter)?;
        }
        return Ok(());
    }

    if phase == Phase::Unmounted {
        tree.apply(Command::Visible(container, false), handler, work)?;
        return Ok(());
    }

    if tree.reduced_motion() {
        unmount_presence_child(tree, container, state, handler, work)?;
        return Ok(());
    }

    state
        .try_borrow_mut()
        .map_err(|_| UiError::CommandBufferBusy)?
        .phase = Phase::Exiting;
    tree.transition_style(container, spec.hidden_style(), spec.exit)?;
    if !tree.has_active_style_transition(container) {
        unmount_presence_child(tree, container, state, handler, work)?;
        return Ok(());
    }
    let state_watch = Rc::clone(state);
    tree.set_animation_driver(container, move |tree, id, _at| {
        let exiting = state_watch
            .try_borrow()
            .map_err(|_| UiError::CommandBufferBusy)?
            .phase
            == Phase::Exiting;
        if !exiting {
            return Ok(AnimationStatus::Settled);
        }
        if tree.has_active_style_transition(id) && !tree.reduced_motion() {
            return Ok(AnimationStatus::Active);
        }
        let child = {
            let mut guard = state_watch
                .try_borrow_mut()
                .map_err(|_| UiError::CommandBufferBusy)?;
            guard.phase = Phase::Unmounted;
            guard.child.take()
        };
        if let Some(child) = child
            && tree.contains(child)
        {
            tree.remove(child)?;
        }
        tree.set_visible(id, false)?;
        Ok(AnimationStatus::Settled)
    })?;
    Ok(())
}

fn unmount_presence_child(
    tree: &mut UiTree,
    container: NodeId,
    state: &Rc<RefCell<PresenceState>>,
    handler: &mut super::pointer::Handler<'_>,
    work: &mut super::commands::Work,
) -> Result<(), UiError> {
    tree.clear_animation_driver(container)?;
    let child = {
        let mut guard = state
            .try_borrow_mut()
            .map_err(|_| UiError::CommandBufferBusy)?;
        guard.phase = Phase::Unmounted;
        guard.child.take()
    };
    tree.apply(Command::Visible(container, false), handler, work)?;
    if let Some(child) = child
        && tree.contains(child)
    {
        tree.apply(Command::Remove(child), handler, work)?;
    }
    Ok(())
}
