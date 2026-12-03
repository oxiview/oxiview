//! A focusable numeric range with a retained track and captured thumb.

mod hover;
mod input;
mod range;

use crate::theme::ensure_theme;
use oxiview_core::{FocusPolicy, NodeSemantics, SemanticRole, View, component, node};
use oxiview_reactive::Signal;
use oxiview_style::{
    Edges, LayoutPatch, LayoutStyle, Length, Position, Style, StylePatch, TransformOrigin,
};
use range::Scale;
use std::ops::RangeInclusive;

const THUMB_RADIUS: f64 = 8.;
const TRACK_HEIGHT: f64 = 4.;

/// A continuous or stepped horizontal slider bound to an application value on the window thread.
#[must_use]
pub struct Slider {
    value: Signal<f64>,
    scale: Scale,
    disabled: bool,
    label: String,
}

impl Slider {
    /// Creates a continuous slider. Values outside the range display at the nearest endpoint.
    /// Reversed finite bounds are ordered. A non-finite bound collapses to the finite bound,
    /// or zero when both are non-finite.
    pub fn new(value: Signal<f64>, range: RangeInclusive<f64>) -> Self {
        Self {
            value,
            scale: Scale::new(range),
            disabled: false,
            label: "Value".into(),
        }
    }

    /// Snaps input to multiples of a positive finite step measured from the minimum.
    /// Both endpoints remain reachable. Other step values select continuous input.
    pub fn step(mut self, step: f64) -> Self {
        self.scale.step = (step.is_finite() && step > 0.).then_some(step);
        self
    }

    /// Sets whether pointer, keyboard and accessibility actions are disabled.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Sets the accessible name of the numeric value.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// Builds the retained track and keyboard focus target.
    pub fn view(self) -> View {
        component(move || {
            let Self {
                value,
                scale,
                disabled,
                label,
            } = self;
            let root = node()
                .theme_type("slider")
                .style_patch(StylePatch {
                    layout: LayoutPatch {
                        position: Some(Position::Relative),
                        width: Some(Length::Percent(1.)),
                        min_width: Some(Length::Points(2. * THUMB_RADIUS)),
                        height: Some(Length::Points(32.)),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .focusable(FocusPolicy::Tab)
                .interaction_group(true)
                .disabled(disabled)
                .bind_semantics(move || {
                    let numeric = scale.numeric(value.get()?);
                    Ok(Some(
                        NodeSemantics::new(SemanticRole::Slider, &label)
                            .with_value(numeric.value.to_string())
                            .with_numeric(numeric),
                    ))
                })
                .child(track(value, scale));
            Ok(ensure_theme(input::bind(root, value, scale)?))
        })
    }
}

fn track(value: Signal<f64>, scale: Scale) -> View {
    use Length::{Auto, Percent, Points};
    let fill = node().theme_type("slider-fill").style_patch(StylePatch {
        hit_test: Some(false),
        layout: LayoutPatch {
            width: Some(Percent(1.)),
            height: Some(Percent(1.)),
            ..Default::default()
        },
        ..Default::default()
    });
    let knob = node().theme_type("slider-thumb").style_patch(StylePatch {
        hit_test: Some(false),
        layout: LayoutPatch {
            width: Some(Percent(1.)),
            height: Some(Percent(1.)),
            ..Default::default()
        },
        ..Default::default()
    });
    let thumb = node().style_patch(StylePatch {
        hit_test: Some(false),
        transform_origin: Some(TransformOrigin::CENTER),
        layout: LayoutPatch {
            position: Some(Position::Absolute),
            width: Some(Points(2. * THUMB_RADIUS)),
            height: Some(Points(2. * THUMB_RADIUS)),
            inset: Some(Edges {
                top: Points(TRACK_HEIGHT / 2. - THUMB_RADIUS),
                right: Points(-THUMB_RADIUS),
                ..Edges::all(Auto)
            }),
            ..Default::default()
        },
        ..Default::default()
    });
    let thumb = thumb.child(knob).on_setup(hover::bind);
    let indicator = node()
        .bind_style(move || {
            Ok(Style {
                hit_test: false,
                layout: LayoutStyle {
                    // The thumb's right inset tracks the filled portion at every value.
                    position: Position::Relative,
                    width: Percent(scale.fraction(scale.snap(value.get()?))),
                    height: Percent(1.),
                    ..Default::default()
                },
                ..Default::default()
            })
        })
        .child(fill)
        .child(thumb);
    node()
        .theme_type("slider-track")
        .style_patch(StylePatch {
            hit_test: Some(false),
            layout: LayoutPatch {
                position: Some(Position::Absolute),
                height: Some(Points(TRACK_HEIGHT)),
                inset: Some(Edges {
                    top: Percent(0.5),
                    bottom: Auto,
                    left: Points(THUMB_RADIUS),
                    right: Points(THUMB_RADIUS),
                }),
                margin: Some(Edges {
                    top: Points(-TRACK_HEIGHT / 2.),
                    ..Edges::all(Points(0.))
                }),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(indicator)
}
