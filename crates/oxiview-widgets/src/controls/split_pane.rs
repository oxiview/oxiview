//! Two retained panes sharing a draggable, keyboard-adjustable boundary.

mod input;
mod layout;

use super::theme::ensure_theme;
use layout::Layout;
use oxiview_core::{View, component};
use oxiview_reactive::Signal;

const MIN_PANE: f64 = 80.0;
const DEFAULT_RATIO: f64 = 0.5;
const KEY_STEP: f64 = 0.05;

/// The direction in which the first pane grows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplitAxis {
    /// The first pane is on the left of a vertical divider.
    Horizontal,
    /// The first pane is above a horizontal divider.
    Vertical,
}

/// A window-thread split view whose first pane occupies a fraction of the full extent.
///
/// The divider overlaps the boundary so the two panes use the entire container.
/// Resizing the container preserves the requested ratio in the signal. The layout
/// and accessible percentage reflect the space available after enforcing both minima.
#[must_use]
pub struct SplitPane {
    axis: SplitAxis,
    ratio: Signal<f64>,
    first: View,
    second: View,
    min_first: f64,
    min_second: f64,
    default_ratio: f64,
    step: f64,
    disabled: bool,
    label: String,
}

impl SplitPane {
    /// Places `first` to the left of `second`. A ratio of 0.5 requests equal widths.
    pub fn horizontal(ratio: Signal<f64>, first: View, second: View) -> Self {
        Self::new(SplitAxis::Horizontal, ratio, first, second)
    }

    /// Places `first` above `second`. A ratio of 0.5 requests equal heights.
    pub fn vertical(ratio: Signal<f64>, first: View, second: View) -> Self {
        Self::new(SplitAxis::Vertical, ratio, first, second)
    }

    fn new(axis: SplitAxis, ratio: Signal<f64>, first: View, second: View) -> Self {
        Self {
            axis,
            ratio,
            first,
            second,
            min_first: MIN_PANE,
            min_second: MIN_PANE,
            default_ratio: DEFAULT_RATIO,
            step: KEY_STEP,
            disabled: false,
            label: String::from("Resize panes"),
        }
    }

    /// Sets the first pane's minimum extent in logical points (default 80).
    /// When both minima cannot fit, each pane receives a share proportional to its minimum.
    pub fn min_first(mut self, points: f64) -> Self {
        self.min_first = minimum(points);
        self
    }

    /// Sets the second pane's minimum extent in logical points (default 80).
    pub fn min_second(mut self, points: f64) -> Self {
        self.min_second = minimum(points);
        self
    }

    /// Sets the fraction restored on double-click, subject to the pane minima.
    /// The default is 0.5.
    pub fn default_ratio(mut self, ratio: f64) -> Self {
        self.default_ratio = unit_ratio(ratio);
        self
    }

    /// Sets the fraction moved by an arrow key (default 0.05). Shift+arrow and
    /// Page Up/Down move by 0.10. Home and End select the current legal limits.
    pub fn step(mut self, ratio_step: f64) -> Self {
        self.step = if ratio_step.is_finite() && ratio_step > 0.0 {
            ratio_step.min(1.0)
        } else {
            KEY_STEP
        };
        self
    }

    /// Disables divider input and keyboard focus. Both panes remain interactive.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Sets the accessible name of the divider.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// Builds the retained panes and focusable divider for mounting in a UI tree.
    pub fn view(self) -> View {
        component(move || {
            let layout = Layout::new(self.axis, self.min_first, self.min_second);
            let handle = input::handle(layout.clone(), &self)?;
            let view = layout.view(self.ratio, self.first, self.second, handle, self.disabled);
            Ok(ensure_theme(view))
        })
    }
}

fn unit_ratio(ratio: f64) -> f64 {
    if ratio.is_finite() {
        ratio.clamp(0.0, 1.0)
    } else {
        DEFAULT_RATIO
    }
}

fn minimum(points: f64) -> f64 {
    if points.is_finite() {
        points.max(0.0)
    } else {
        MIN_PANE
    }
}
