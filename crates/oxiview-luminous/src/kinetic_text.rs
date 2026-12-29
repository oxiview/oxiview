//! Kinetic typography primitives: [`BlurTextHeadline`] and [`RollingOdometer`].

mod odometer;
mod styles;

use crate::palette::{LuminousPalette, LuminousTypeRole, luminous_text_style};
use oxiview_base::{Affine, Color};
use oxiview_core::{
    AnimationStatus, NodeId, NodeSemantics, SemanticRole, UiError, UiTree, View, node, text,
};
use oxiview_style::{
    Alignment, FlexDirection, LayoutStyle, Length, Style,
    motion::{Easing, Motion, MotionSpec},
};
use std::{cell::RefCell, rc::Rc, time::Duration};

pub use odometer::{OdometerHandle, RollingOdometer};

const WORD_STAGGER_MS: u64 = 42;
const WORD_DURATION_MS: u64 = 520;
const WORD_START_BLUR: f64 = 10.0;
const WORD_START_OFFSET_Y: f64 = 14.0;
const WORD_EASING_POINTS: [f64; 4] = [0.23, 1.0, 0.32, 1.0];

struct WordTrack {
    node: Option<NodeId>,
    motion: Option<Motion>,
    delay_ms: u64,
    started: bool,
    settled: bool,
}

struct BlurState {
    root: Option<NodeId>,
    origin: Option<Duration>,
    tracks: Vec<WordTrack>,
    settled: bool,
}

impl BlurState {
    fn new(word_count: usize) -> Self {
        let tracks = (0..word_count)
            .map(|idx| WordTrack {
                node: None,
                motion: Motion::new(0.0).ok(),
                delay_ms: (idx as u64).saturating_mul(WORD_STAGGER_MS),
                started: false,
                settled: false,
            })
            .collect();
        Self {
            root: None,
            origin: None,
            tracks,
            settled: word_count == 0,
        }
    }

    fn reset(&mut self) {
        self.origin = None;
        self.settled = self.tracks.is_empty();
        for track in &mut self.tracks {
            track.motion = Motion::new(0.0).ok();
            track.started = false;
            track.settled = false;
        }
    }
}

/// Handle controlling a mounted [`BlurTextHeadline`].
#[derive(Clone)]
#[must_use]
pub struct BlurTextHandle {
    state: Rc<RefCell<BlurState>>,
}

impl BlurTextHandle {
    /// Replays the staggered word reveal from the initial blurred, offset state.
    ///
    /// # Errors
    /// Returns a tree error if the animation driver cannot be woken.
    pub fn replay(&self, tree: &mut UiTree) -> Result<(), UiError> {
        let (root, nodes) = {
            let mut guard = self
                .state
                .try_borrow_mut()
                .map_err(|_| UiError::HandlerBusy)?;
            guard.reset();
            let nodes: Vec<NodeId> = guard.tracks.iter().filter_map(|t| t.node).collect();
            (guard.root, nodes)
        };
        let initial = if tree.reduced_motion() {
            word_span_style(1.0, 0.0, 0.0)
        } else {
            word_span_style(0.0, WORD_START_BLUR, WORD_START_OFFSET_Y)
        };
        for id in nodes {
            if tree.contains(id) {
                tree.set_style(id, initial.clone())?;
            }
        }
        if let Some(root_id) = root
            && tree.contains(root_id)
        {
            tree.wake_animation_driver(root_id)?;
        }
        Ok(())
    }

    /// Returns whether all word reveal tracks have settled.
    #[must_use]
    pub fn is_settled(&self) -> bool {
        self.state.borrow().settled
    }

    /// Returns the mounted word span node identities.
    #[must_use]
    pub fn word_nodes(&self) -> Vec<NodeId> {
        self.state
            .borrow()
            .tracks
            .iter()
            .filter_map(|t| t.node)
            .collect()
    }
}

/// Staggered word-reveal headline (`42 ms` per word, `520 ms` cubic-bezier blur and rise)
/// with instant settlement under Reduce Motion and `0.0 FPS` idle discipline.
#[must_use]
pub struct BlurTextHeadline {
    palette: LuminousPalette,
    headline: String,
    role: LuminousTypeRole,
    state: Rc<RefCell<BlurState>>,
}

impl BlurTextHeadline {
    /// Creates a staggered kinetic headline for `headline`.
    pub fn new(palette: LuminousPalette, headline: impl Into<String>) -> Self {
        let headline = headline.into();
        let count = headline.split_whitespace().count();
        Self {
            palette,
            headline,
            role: LuminousTypeRole::HeroDisplay,
            state: Rc::new(RefCell::new(BlurState::new(count))),
        }
    }

    /// Overrides the typography role (default [`LuminousTypeRole::HeroDisplay`]).
    pub const fn role(mut self, role: LuminousTypeRole) -> Self {
        self.role = role;
        self
    }

    /// Returns a cloneable handle for replaying or inspecting the headline.
    pub fn handle(&self) -> BlurTextHandle {
        BlurTextHandle {
            state: Rc::clone(&self.state),
        }
    }

    /// Builds the retained [`View`].
    pub fn view(self) -> View {
        let palette = self.palette;
        let role = self.role;
        let words: Vec<String> = self
            .headline
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        let state = Rc::clone(&self.state);
        let mount_state = Rc::clone(&state);
        let driver_state = Rc::clone(&state);

        let word_views: Vec<View> = words
            .into_iter()
            .enumerate()
            .map(|(index, word)| {
                let word_state = Rc::clone(&state);
                node()
                    .style(word_span_style(0.0, WORD_START_BLUR, WORD_START_OFFSET_Y))
                    .on_mount(move |id| {
                        if let Ok(mut guard) = word_state.try_borrow_mut()
                            && let Some(track) = guard.tracks.get_mut(index)
                        {
                            track.node = Some(id);
                        }
                    })
                    .child(text(word, luminous_text_style(role, palette.text_primary)))
            })
            .collect();

        let container_style = Style {
            border_color: Color::from_rgba8(0, 0, 0, 0),
            layout: LayoutStyle {
                flex_direction: FlexDirection::Row,
                align_items: Alignment::Center,
                column_gap: Length::Points(9.0),
                flex_wrap: oxiview_style::FlexWrap::Wrap,
                ..LayoutStyle::default()
            },
            ..Style::default()
        };

        node()
            .style(container_style)
            .semantics(NodeSemantics::new(SemanticRole::Heading, &self.headline))
            .on_mount(move |id| {
                if let Ok(mut guard) = mount_state.try_borrow_mut() {
                    guard.root = Some(id);
                }
            })
            .children(word_views)
            .on_animation_frame(move |tree, _id, at| step_blur_headline(tree, at, &driver_state))
    }
}

fn step_blur_headline(
    tree: &mut UiTree,
    at: Duration,
    state: &Rc<RefCell<BlurState>>,
) -> Result<AnimationStatus, UiError> {
    let reduced = tree.reduced_motion();
    let easing = Easing::cubic_bezier(WORD_EASING_POINTS).unwrap_or(Easing::EaseOut);
    let spec = MotionSpec::Timed {
        duration: Duration::from_millis(WORD_DURATION_MS),
        easing,
    };

    let mut updates: Vec<(NodeId, Style)> = Vec::new();
    let mut any_active = false;
    {
        let mut guard = state.try_borrow_mut().map_err(|_| UiError::HandlerBusy)?;
        let origin = *guard.origin.get_or_insert(at);

        for track in &mut guard.tracks {
            if track.settled {
                continue;
            }
            if reduced {
                track.started = true;
                track.settled = true;
                if let Some(id) = track.node {
                    updates.push((id, word_span_style(1.0, 0.0, 0.0)));
                }
                continue;
            }
            let start_at = origin.saturating_add(Duration::from_millis(track.delay_ms));
            if at < start_at {
                any_active = true;
                if let Some(id) = track.node {
                    updates.push((
                        id,
                        word_span_style(0.0, WORD_START_BLUR, WORD_START_OFFSET_Y),
                    ));
                }
                continue;
            }
            if !track.started {
                track.started = true;
                if let Some(motion) = &mut track.motion {
                    let _ = motion.retarget(1.0, spec, start_at);
                }
            }
            let sample = track.motion.as_ref().map(|m| m.sample(at));
            let progress = sample.map_or(1.0, |s| s.value.clamp(0.0, 1.0));
            let active = sample.is_some_and(|s| s.active);
            any_active |= active;
            if !active {
                track.settled = true;
            }
            if let Some(id) = track.node {
                // A sub-quarter-point blur has effectively reached the sharp
                // word. Release the filter while the translation finishes.
                let sigma = WORD_START_BLUR * (1.0 - progress);
                let blur = if sigma < 0.25 { 0. } else { sigma };
                let dy = WORD_START_OFFSET_Y * (1.0 - progress);
                updates.push((id, word_span_style((progress / 0.95).min(1.), blur, dy)));
            }
        }
        guard.settled = !any_active;
    }

    for (id, style) in updates {
        if tree.contains(id) {
            tree.set_style(id, style)?;
        }
    }
    Ok(if any_active {
        AnimationStatus::Active
    } else {
        AnimationStatus::Settled
    })
}

fn word_span_style(opacity: f64, blur: f64, translate_y: f64) -> Style {
    Style {
        opacity: opacity.clamp(0.0, 1.0),
        blur: blur.max(0.0),
        transform: if translate_y.abs() < 1e-4 {
            Affine::IDENTITY
        } else {
            Affine::new([1.0, 0.0, 0.0, 1.0, 0.0, translate_y])
        },
        border_color: Color::from_rgba8(0, 0, 0, 0),
        ..Style::default()
    }
}
