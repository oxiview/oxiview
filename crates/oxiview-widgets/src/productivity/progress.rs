//! Determinate and indeterminate status bars on the native presentation clock.

mod sweep;

use super::ToastTone;
use crate::theme::ensure_theme;
use oxiview_base::{CornerRadii, Size};
use oxiview_core::{NodeSemantics, NumericSemantics, SemanticRole, UiError, View, node};
use oxiview_reactive::{ReactiveError, Signal, effect, untrack};
use oxiview_style::{
    Edges, LayoutPatch, LayoutStyle, Length, Overflow, Position, Style, StylePatch,
    motion::{Easing, MotionSpec},
};
use std::{cell::Cell, rc::Rc, time::Duration};

/// A passive window-thread progress indicator. The track is six logical points tall by default.
#[must_use]
pub struct Progress {
    fraction: Option<Signal<f64>>,
    tone: ToastTone,
    height: f64,
}

impl Progress {
    /// Displays a fraction in the inclusive unit interval. NaN displays as zero and
    /// infinities display at their respective endpoints. The source signal remains caller-owned.
    pub fn determinate(fraction: Signal<f64>) -> Self {
        Self {
            fraction: Some(fraction),
            ..Self::indeterminate()
        }
    }

    /// Sweeps a highlight while busy. Reduce Motion leaves the highlight at the center.
    pub fn indeterminate() -> Self {
        Self {
            fraction: None,
            tone: ToastTone::Info,
            height: 6.,
        }
    }

    /// Selects the semantic color of the filled bar.
    pub fn tone(mut self, tone: ToastTone) -> Self {
        self.tone = tone;
        self
    }

    /// Sets the track height in logical points. Invalid or nonpositive lengths retain its height.
    pub fn height(mut self, points: f64) -> Self {
        if points > 0. && (points as f32).is_finite() {
            self.height = points;
        }
        self
    }

    /// Builds a semantic progress bar that leaves input to the enclosing surface.
    pub fn view(self) -> View {
        let radius = CornerRadii::uniform(self.height / 2.);
        let root = node().theme_type("progress-track").style_patch(StylePatch {
            hit_test: Some(false),
            overflow: Some(Overflow::Clip),
            border_radii: Some(radius),
            layout: LayoutPatch {
                position: Some(Position::Relative),
                width: Some(Length::Percent(1.)),
                height: Some(Length::Points(self.height)),
                ..Default::default()
            },
            ..Default::default()
        });
        let fill = node()
            .theme_type(match self.tone {
                ToastTone::Info => "progress-info",
                ToastTone::Success => "progress-success",
                ToastTone::Warning => "progress-warning",
                ToastTone::Error => "progress-error",
            })
            .style_patch(StylePatch {
                hit_test: Some(false),
                border_radii: Some(radius),
                layout: LayoutPatch {
                    width: Some(Length::Percent(1.)),
                    height: Some(Length::Percent(1.)),
                    ..Default::default()
                },
                ..Default::default()
            });
        let view = if let Some(signal) = self.fraction {
            determinate(root, fill, signal)
        } else {
            sweep::attach(
                root.semantics(
                    NodeSemantics::new(SemanticRole::ProgressBar, "Progress").with_busy(true),
                ),
                fill,
            )
        };
        ensure_theme(view)
    }
}

fn unit(value: f64) -> f64 {
    if value.is_nan() {
        0.
    } else {
        value.clamp(0., 1.)
    }
}

fn determinate(root: View, fill: View, fraction: Signal<f64>) -> View {
    root.bind_semantics(move || {
        let value = unit(fraction.get()?);
        Ok(Some(
            NodeSemantics::new(SemanticRole::ProgressBar, "Progress")
                .with_numeric(NumericSemantics::new(value).range(0., 1.))
                .with_value(format!("{:.0}%", 100. * value)),
        ))
    })
    .child(node().style(bar_position(0.)).child(fill))
    .on_setup(move |tree, id| {
        let &[bar] = tree.children(id)? else {
            return Err(UiError::StaleNode);
        };
        let width = Rc::new(Cell::new(0.));
        let observed_width = Rc::clone(&width);
        tree.set_scroll_content_extent(id, Size::default())?;
        tree.add_scroll_listener(id, move |state, tree| {
            let w = state.viewport.width();
            observed_width.set(w);
            let current = untrack(|| fraction.get()).map_err(as_ui_error)?;
            tree.set_style(bar, bar_position(w * (unit(current) - 1.)))?;
            Ok(())
        })?;
        let sender = tree.scoped_command_sender(bar)?;
        effect(move || {
            let value = unit(fraction.get()?);
            let width = Rc::clone(&width);
            sender
                .update(bar, move |tree| {
                    let target = bar_position(width.get() * (value - 1.));
                    tree.transition_style(
                        bar,
                        target,
                        MotionSpec::Timed {
                            duration: Duration::from_millis(180),
                            easing: Easing::EaseOut,
                        },
                    )?;
                    Ok(())
                })
                .map_err(|e| ReactiveError::User(e.to_string()))
        })
        .map(|_| ())
        .map_err(as_ui_error)
    })
}

fn as_ui_error(error: ReactiveError) -> UiError {
    UiError::View(error.to_string())
}

fn bar_position(x: f64) -> Style {
    Style {
        hit_test: false,
        transform: oxiview_base::Affine::new([1., 0., 0., 1., x, 0.]),
        layout: LayoutStyle {
            position: Position::Absolute,
            inset: Edges::all(Length::Points(0.)),
            ..Default::default()
        },
        ..Default::default()
    }
}
