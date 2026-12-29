//! Deterministic cryptographic text scramble and per-grapheme staggered blur morph lab
//! ([`TextScrambleLab`]) with Reduce Motion instant settlement and `0.0 FPS` idle discipline.

mod scramble;

use crate::LuminousLanguage;
use crate::controls::{ButtonVariant, LuminousButton};
use crate::palette::{LuminousPalette, LuminousTypeRole, luminous_text_style};
use oxiview_base::{Color, CornerRadii};
use oxiview_core::{
    AnimationStatus, NodeId, NodeSemantics, SemanticRole, UiError, UiTree, View, node, text,
};
use oxiview_style::{
    Alignment, Edges, FlexDirection, LayoutStyle, Length, Style,
    motion::{Easing, Motion, MotionSpec},
};
use scramble::{mode_caption, readout_box_style, scramble_frame};
use std::{cell::RefCell, rc::Rc, time::Duration};

const SCRAMBLE_DURATION_MS: u64 = 480;
const GRAPHEME_STAGGER_MS: u64 = 18;
const GRAPHEME_FADE_MS: u64 = 220;
const GRAPHEME_START_BLUR: f64 = 4.0;
const GRAPHEME_START_OFFSET_Y: f64 = 6.0;

fn preset_readouts(lang: LuminousLanguage) -> [&'static str; 4] {
    [
        lang.text("0x8F4A · Pipeline Ready", "0x8F4A · 渲染管线就绪"),
        lang.text("120.0 FPS · 0.00 Hitch", "120.0 FPS · 卡顿 0.00"),
        "OKLCH(0.72, 0.16, 238°)",
        lang.text("Vello Compute · 412 µs", "Vello 计算 · 412 µs"),
    ]
}

/// Text reveal transition mode for [`TextScrambleLab`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextTransitionMode {
    /// Deterministic left-to-right cryptographic glyph decode over `480 ms`.
    #[default]
    CryptographicScramble,
    /// Per-grapheme staggered `18 ms` blur-fade reveal (`blur 4pt -> 0pt`, `dy 6pt -> 0pt`).
    GraphemeBlurMorph,
}

struct ScrambleInner {
    lang: LuminousLanguage,
    palette: LuminousPalette,
    mode: TextTransitionMode,
    target_text: String,
    displayed_text: String,
    origin: Option<Duration>,
    last_tick: Duration,
    settled: bool,
    grapheme_motion: Option<Motion>,
    root_node: Option<NodeId>,
    readout_container_node: Option<NodeId>,
    readout_text_node: Option<NodeId>,
    mode_label_node: Option<NodeId>,
}

impl ScrambleInner {
    fn start_transition(&mut self, next_text: String, at: Duration, reduced: bool) {
        self.target_text = next_text;
        self.last_tick = at;
        if reduced {
            self.displayed_text = self.target_text.clone();
            self.origin = Some(at);
            self.settled = true;
            self.grapheme_motion = Motion::new(1.0).ok();
        } else {
            self.origin = Some(at);
            self.settled = false;
            let count = self.target_text.chars().count();
            let total_ms = (count as u64)
                .saturating_mul(GRAPHEME_STAGGER_MS)
                .saturating_add(GRAPHEME_FADE_MS);
            self.grapheme_motion = Motion::new(0.0).ok();
            if let Some(m) = &mut self.grapheme_motion {
                let _ = m.retarget(
                    1.0,
                    MotionSpec::Timed {
                        duration: Duration::from_millis(total_ms.max(GRAPHEME_FADE_MS)),
                        easing: Easing::EaseOut,
                    },
                    at,
                );
            }
            if self.mode == TextTransitionMode::CryptographicScramble {
                self.displayed_text = scramble_frame(&self.target_text, 0.0, 0);
            } else {
                self.displayed_text = self.target_text.clone();
            }
        }
    }
}

/// Handle controlling a mounted [`TextScrambleLab`].
#[derive(Clone)]
#[must_use]
pub struct TextScrambleHandle {
    inner: Rc<RefCell<ScrambleInner>>,
}

impl TextScrambleHandle {
    /// Switches between [`TextTransitionMode::CryptographicScramble`] and
    /// [`TextTransitionMode::GraphemeBlurMorph`] and replays the current target readout.
    ///
    /// # Errors
    /// Returns a tree error if updating labels or waking the animation driver fails.
    pub fn set_mode(
        &self,
        tree: &mut UiTree,
        mode: TextTransitionMode,
        at: Duration,
    ) -> Result<(), UiError> {
        let reduced = tree.reduced_motion();
        let (root, mode_label, readout_node, displayed, lang) = {
            let mut guard = self
                .inner
                .try_borrow_mut()
                .map_err(|_| UiError::HandlerBusy)?;
            guard.mode = mode;
            let target = guard.target_text.clone();
            guard.start_transition(target, at, reduced);
            (
                guard.root_node,
                guard.mode_label_node,
                guard.readout_text_node,
                guard.displayed_text.clone(),
                guard.lang,
            )
        };
        if let Some(id) = mode_label
            && tree.contains(id)
        {
            tree.set_text(id, mode_caption(mode, lang))?;
        }
        if let Some(id) = readout_node
            && tree.contains(id)
        {
            tree.set_text(id, displayed)?;
        }
        if let Some(root_id) = root
            && tree.contains(root_id)
        {
            tree.wake_animation_driver(root_id)?;
        }
        Ok(())
    }

    /// Returns the active [`TextTransitionMode`].
    #[must_use]
    pub fn mode(&self) -> TextTransitionMode {
        self.inner.borrow().mode
    }

    /// Transitions the readout to preset `index` (`0..4`) at timestamp `at`.
    ///
    /// # Errors
    /// Returns a tree error if updating the readout or waking the animation driver fails.
    pub fn trigger_preset(
        &self,
        tree: &mut UiTree,
        index: usize,
        at: Duration,
    ) -> Result<(), UiError> {
        let lang = self
            .inner
            .try_borrow()
            .map_err(|_| UiError::HandlerBusy)?
            .lang;
        let presets = preset_readouts(lang);
        let preset = presets.get(index).copied().unwrap_or(presets[0]);
        self.set_text(tree, preset, at)
    }

    /// Transitions the readout to an arbitrary `target` string at timestamp `at`.
    ///
    /// # Errors
    /// Returns a tree error if updating the readout or waking the animation driver fails.
    pub fn set_text(
        &self,
        tree: &mut UiTree,
        target: impl Into<String>,
        at: Duration,
    ) -> Result<(), UiError> {
        let reduced = tree.reduced_motion();
        let (root, readout_node, container_node, displayed) = {
            let mut guard = self
                .inner
                .try_borrow_mut()
                .map_err(|_| UiError::HandlerBusy)?;
            guard.start_transition(target.into(), at, reduced);
            (
                guard.root_node,
                guard.readout_text_node,
                guard.readout_container_node,
                guard.displayed_text.clone(),
            )
        };
        if let Some(id) = readout_node
            && tree.contains(id)
        {
            tree.set_text(id, displayed)?;
        }
        if reduced
            && let Some(id) = container_node
            && tree.contains(id)
        {
            tree.set_style(
                id,
                readout_box_style(self.inner.borrow().palette, 1.0, 0.0, 0.0),
            )?;
        }
        if let Some(root_id) = root
            && tree.contains(root_id)
        {
            tree.wake_animation_driver(root_id)?;
        }
        Ok(())
    }

    /// Returns the final target readout string.
    #[must_use]
    pub fn target_text(&self) -> String {
        self.inner.borrow().target_text.clone()
    }

    /// Returns the currently displayed text (scrambled mid-flight or decoded once settled).
    #[must_use]
    pub fn displayed_text(&self) -> String {
        self.inner.borrow().displayed_text.clone()
    }

    /// Returns whether the active text transition has settled (`0.0 FPS`).
    #[must_use]
    pub fn is_settled(&self) -> bool {
        self.inner.borrow().settled
    }
}

/// Display readout comparing deterministic `480 ms` [`TextTransitionMode::CryptographicScramble`]
/// and staggered `18 ms` [`TextTransitionMode::GraphemeBlurMorph`] across 4 telemetry presets.
#[must_use]
pub struct TextScrambleLab {
    inner: Rc<RefCell<ScrambleInner>>,
}

impl TextScrambleLab {
    /// Creates a new [`TextScrambleLab`] resting on the first preset readout.
    pub fn new(palette: LuminousPalette) -> Self {
        let lang = LuminousLanguage::default();
        let initial = preset_readouts(lang)[0].to_owned();
        Self {
            inner: Rc::new(RefCell::new(ScrambleInner {
                lang,
                palette,
                mode: TextTransitionMode::CryptographicScramble,
                target_text: initial.clone(),
                displayed_text: initial,
                origin: None,
                last_tick: Duration::ZERO,
                settled: true,
                grapheme_motion: Motion::new(1.0).ok(),
                root_node: None,
                readout_container_node: None,
                readout_text_node: None,
                mode_label_node: None,
            })),
        }
    }

    /// Sets the language of the controls and built-in readouts.
    pub fn language(self, lang: LuminousLanguage) -> Self {
        {
            let mut state = self.inner.borrow_mut();
            if state.origin.is_none() && state.lang != lang {
                let initial = preset_readouts(lang)[0];
                initial.clone_into(&mut state.displayed_text);
                initial.clone_into(&mut state.target_text);
            }
            state.lang = lang;
        }
        self
    }

    /// Returns a cloneable handle for triggering presets, toggling modes, and inspecting text.
    pub fn handle(&self) -> TextScrambleHandle {
        TextScrambleHandle {
            inner: Rc::clone(&self.inner),
        }
    }

    /// Builds the retained [`View`].
    pub fn view(self) -> View {
        let (palette, initial_text, mode, lang) = {
            let guard = self.inner.borrow();
            (
                guard.palette,
                guard.displayed_text.clone(),
                guard.mode,
                guard.lang,
            )
        };

        let container_ref = Rc::clone(&self.inner);
        let text_ref = Rc::clone(&self.inner);
        let mode_label_ref = Rc::clone(&self.inner);
        let root_ref = Rc::clone(&self.inner);
        let driver_ref = Rc::clone(&self.inner);

        let readout_box = node()
            .style(readout_box_style(palette, 1.0, 0.0, 0.0))
            .on_mount(move |id| {
                if let Ok(mut guard) = container_ref.try_borrow_mut() {
                    guard.readout_container_node = Some(id);
                }
            })
            .child(
                text(
                    initial_text,
                    luminous_text_style(LuminousTypeRole::OdometerDigit, palette.text_primary),
                )
                .on_mount(move |id| {
                    if let Ok(mut guard) = text_ref.try_borrow_mut() {
                        guard.readout_text_node = Some(id);
                    }
                }),
            );

        let header = node()
            .style(Style {
                border_color: Color::from_rgba8(0, 0, 0, 0),
                layout: LayoutStyle {
                    flex_direction: FlexDirection::Row,
                    align_items: Alignment::Center,
                    column_gap: Length::Points(12.0),
                    ..LayoutStyle::default()
                },
                ..Style::default()
            })
            .child(
                text(
                    mode_caption(mode, lang),
                    luminous_text_style(LuminousTypeRole::MonoMeta, palette.cyan),
                )
                .on_mount(move |id| {
                    if let Ok(mut guard) = mode_label_ref.try_borrow_mut() {
                        guard.mode_label_node = Some(id);
                    }
                }),
            )
            .child(build_mode_toggle(palette, Rc::clone(&self.inner)));

        let presets_row = build_preset_buttons(palette, Rc::clone(&self.inner));

        node()
            .style(Style {
                background: palette.plate,
                border_color: palette.border_hairline,
                border_radii: CornerRadii::uniform(14.0),
                layout: LayoutStyle {
                    flex_direction: FlexDirection::Column,
                    row_gap: Length::Points(12.0),
                    border_width: Edges::all(1.0),
                    padding: Edges::all(Length::Points(18.0)),
                    ..LayoutStyle::default()
                },
                ..Style::default()
            })
            .semantics(NodeSemantics::new(
                SemanticRole::Region,
                lang.text("Text Scramble Lab", "文字解码实验室"),
            ))
            .on_mount(move |id| {
                if let Ok(mut guard) = root_ref.try_borrow_mut() {
                    guard.root_node = Some(id);
                }
            })
            .child(header)
            .child(readout_box)
            .child(presets_row)
            .on_animation_frame(crate::controls::scroll_area::visible_frames(
                move |tree, _id, at| step_scramble_driver(tree, at, &driver_ref),
            ))
    }
}

fn build_mode_toggle(palette: LuminousPalette, inner: Rc<RefCell<ScrambleInner>>) -> View {
    let lang = inner.borrow().lang;
    let handle = TextScrambleHandle { inner };
    LuminousButton::new(palette, lang.text("Toggle Mode", "切换模式"))
        .variant(ButtonVariant::Ghost)
        .on_activate(move |tree, at| {
            let mode = match handle.mode() {
                TextTransitionMode::CryptographicScramble => TextTransitionMode::GraphemeBlurMorph,
                TextTransitionMode::GraphemeBlurMorph => TextTransitionMode::CryptographicScramble,
            };
            handle.set_mode(tree, mode, at)
        })
        .view()
}

fn build_preset_buttons(palette: LuminousPalette, inner: Rc<RefCell<ScrambleInner>>) -> View {
    let lang = inner.borrow().lang;
    let buttons: Vec<View> = preset_readouts(lang)
        .iter()
        .enumerate()
        .map(|(idx, _)| {
            let handle = TextScrambleHandle {
                inner: Rc::clone(&inner),
            };
            LuminousButton::new(
                palette,
                [
                    lang.text("Pipeline", "渲染管线"),
                    lang.text("120Hz Zero-Drop", "120Hz 零丢帧"),
                    lang.text("OKLCH Gamut", "OKLCH 色域"),
                    "Vello 412µs",
                ][idx],
            )
            .variant(ButtonVariant::Secondary)
            .on_activate(move |tree, at| handle.trigger_preset(tree, idx, at))
            .view()
        })
        .collect();

    node()
        .style(Style {
            border_color: Color::from_rgba8(0, 0, 0, 0),
            layout: LayoutStyle {
                flex_direction: FlexDirection::Row,
                align_items: Alignment::Center,
                column_gap: Length::Points(8.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .children(buttons)
}

struct ScrambleFrame {
    caption: &'static str,
    displayed: String,
    container_style: Style,
    readout_node: Option<NodeId>,
    container_node: Option<NodeId>,
    mode_label_node: Option<NodeId>,
    active: bool,
}

fn step_scramble_driver(
    tree: &mut UiTree,
    at: Duration,
    inner: &Rc<RefCell<ScrambleInner>>,
) -> Result<AnimationStatus, UiError> {
    let reduced = tree.reduced_motion();
    let frame = {
        let mut guard = inner.try_borrow_mut().map_err(|_| UiError::HandlerBusy)?;
        evaluate_scramble_frame(&mut guard, at, reduced)
    };

    if let Some(id) = frame.readout_node
        && tree.contains(id)
    {
        tree.set_text(id, frame.displayed)?;
    }
    if let Some(id) = frame.container_node
        && tree.contains(id)
    {
        tree.set_style(id, frame.container_style)?;
    }
    if let Some(id) = frame.mode_label_node
        && tree.contains(id)
    {
        tree.set_text(id, frame.caption)?;
    }
    Ok(if frame.active {
        AnimationStatus::Active
    } else {
        AnimationStatus::Settled
    })
}

fn evaluate_scramble_frame(
    guard: &mut ScrambleInner,
    at: Duration,
    reduced: bool,
) -> ScrambleFrame {
    guard.last_tick = at;
    if reduced || guard.settled {
        guard.displayed_text = guard.target_text.clone();
        guard.settled = true;
        return ScrambleFrame {
            caption: mode_caption(guard.mode, guard.lang),
            displayed: guard.displayed_text.clone(),
            container_style: readout_box_style(guard.palette, 1.0, 0.0, 0.0),
            readout_node: guard.readout_text_node,
            container_node: guard.readout_container_node,
            mode_label_node: guard.mode_label_node,
            active: false,
        };
    }

    let origin = *guard.origin.get_or_insert(at);
    let elapsed = at.saturating_sub(origin);
    match guard.mode {
        TextTransitionMode::CryptographicScramble => {
            let progress =
                (elapsed.as_secs_f64() / (SCRAMBLE_DURATION_MS as f64 / 1000.0)).clamp(0.0, 1.0);
            let bucket = elapsed.as_millis() / 32;
            let text_val = if progress >= 1.0 {
                guard.settled = true;
                guard.target_text.clone()
            } else {
                scramble_frame(&guard.target_text, progress, bucket as u64)
            };
            guard.displayed_text = text_val.clone();
            ScrambleFrame {
                caption: mode_caption(guard.mode, guard.lang),
                displayed: text_val,
                container_style: readout_box_style(guard.palette, 1.0, 0.0, 0.0),
                readout_node: guard.readout_text_node,
                container_node: guard.readout_container_node,
                mode_label_node: guard.mode_label_node,
                active: !guard.settled,
            }
        }
        TextTransitionMode::GraphemeBlurMorph => {
            let sample = guard.grapheme_motion.as_ref().map(|m| m.sample(at));
            let p = sample.map_or(1.0, |s| s.value.clamp(0.0, 1.0));
            let active = sample.is_some_and(|s| s.active);
            guard.settled = !active;
            let total_chars = guard.target_text.chars().count();
            let revealed = if !active {
                total_chars
            } else {
                ((elapsed.as_millis() as usize) / (GRAPHEME_STAGGER_MS as usize)).min(total_chars)
            };
            let text_val: String = guard.target_text.chars().take(revealed).collect();
            guard.displayed_text = text_val.clone();
            let blur = GRAPHEME_START_BLUR * (1.0 - p);
            let dy = GRAPHEME_START_OFFSET_Y * (1.0 - p);
            ScrambleFrame {
                caption: mode_caption(guard.mode, guard.lang),
                displayed: text_val,
                container_style: readout_box_style(guard.palette, 0.35 + 0.65 * p, blur, dy),
                readout_node: guard.readout_text_node,
                container_node: guard.readout_container_node,
                mode_label_node: guard.mode_label_node,
                active,
            }
        }
    }
}
