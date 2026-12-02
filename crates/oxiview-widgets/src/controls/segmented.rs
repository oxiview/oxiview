//! A retained, single-selection radio group with a floating thumb and roving focus.

use super::{choice::bind_selection, ui_reactive_error};
use crate::IconName;
use layout::TrackLayout;
use oxiview_core::{NodeId, TextStyle, UiError, UiTree, View};
use oxiview_reactive::{Signal, untrack};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use track::Track;

mod layout;
mod track;

/// A value and its presentation in a segmented control.
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub struct SegmentOption<T> {
    /// Application value selected by activation.
    pub value: T,
    /// Visible and accessible label.
    pub label: String,
    /// Decorative icon preceding the label.
    pub icon: Option<IconName>,
    /// Whether pointer and keyboard input skip this option.
    pub disabled: bool,
}

impl<T> SegmentOption<T> {
    /// Creates an enabled text option.
    pub fn new(value: T, label: impl Into<String>) -> Self {
        Self {
            value,
            label: label.into(),
            icon: None,
            disabled: false,
        }
    }

    /// Adds a decorative leading icon.
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Sets the individual option's availability.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// A segmented choice on the owning window thread. Mount a value-backed choice with
/// [`Self::selection_view`]. [`Segmented::default`] supplies the two-option index handle.
///
/// ```
/// use oxiview_reactive::signal;
/// use oxiview_widgets::{IconName, SegmentOption, Segmented};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let mode = signal("preview")?;
/// let control = Segmented::from_options(mode, vec![
///     SegmentOption::new("source", "Source"),
///     SegmentOption::new("preview", "Preview").icon(IconName::Eye),
///     SegmentOption::new("split", "Split").disabled(true),
/// ]);
/// let view = control.selection_view("Editor mode", Default::default())?;
/// # Ok(())
/// # }
/// ```
#[derive(Clone)]
pub struct Segmented<T = usize> {
    mounted: Rc<RefCell<Option<Track>>>,
    source: Source<T>,
}

#[derive(Clone)]
enum Source<T> {
    Index(Rc<Cell<usize>>),
    Value(Signal<T>, Rc<[SegmentOption<T>]>),
}

impl Default for Segmented<usize> {
    fn default() -> Self {
        Self {
            mounted: Rc::default(),
            source: Source::Index(Rc::default()),
        }
    }
}

impl<T> Segmented<T> {
    /// Creates a two-option choice bound to the application's value.
    #[must_use]
    pub fn new(
        value: Signal<T>,
        first_value: T,
        first_label: impl Into<String>,
        second_value: T,
        second_label: impl Into<String>,
    ) -> Self {
        Self::from_options(
            value,
            vec![
                SegmentOption::new(first_value, first_label),
                SegmentOption::new(second_value, second_label),
            ],
        )
    }

    /// Binds two or more ordered options to a value. The first matching option is selected.
    /// An unmatched value leaves the thumb hidden and the first enabled option in tab order.
    #[must_use]
    pub fn from_options(value: Signal<T>, options: Vec<SegmentOption<T>>) -> Self {
        Self {
            mounted: Rc::default(),
            source: Source::Value(value, options.into()),
        }
    }

    /// Returns an option in declaration order from the most recently mounted group.
    #[must_use]
    pub fn node(&self, index: usize) -> Option<NodeId> {
        self.mounted.borrow().as_ref()?.node(index)
    }

    fn remember(&self, view: View, track: &Track) -> View {
        let mounted = self.mounted.clone();
        let track = track.clone();
        view.on_mount(move |_| *mounted.borrow_mut() = Some(track))
    }

    /// Binds the returned group view's availability while preserving per-option disabled states.
    #[must_use = "mount the returned view to install the control"]
    pub fn bind_enabled(&self, view: View, enabled: Signal<bool>) -> View {
        view.bind_disabled(move || enabled.get().map(|value| !value))
    }

    /// Updates availability of the entire group.
    ///
    /// # Errors
    /// Returns a tree error if the mounted group cannot update its input state.
    pub fn set_enabled(&self, tree: &mut UiTree, enabled: bool) -> Result<(), UiError> {
        let mounted = self.mounted.borrow().clone();
        if let Some(track) = mounted {
            track.set_enabled(tree, enabled)?;
        }
        Ok(())
    }
}

impl<T: Clone + PartialEq + 'static> Segmented<T> {
    /// Builds the value-backed choice constructed by [`Self::new`] or [`Self::from_options`].
    ///
    /// # Errors
    /// Returns an error for an unbound handle, fewer than two options, an unreadable
    /// selection signal, or an invalid keymap.
    pub fn selection_view(&self, name: &str, typography: TextStyle) -> Result<View, UiError> {
        let Source::Value(value, options) = &self.source else {
            return Err(UiError::View(
                "segmented choice has no value binding".into(),
            ));
        };
        let value = *value;
        let index_of = {
            let options = options.clone();
            move |value: &T| options.iter().position(|option| &option.value == value)
        };
        let selected = untrack(|| value.with(&index_of)).map_err(ui_reactive_error)?;
        let choose = {
            let options = options.clone();
            Rc::new(move |index: usize| {
                if let Some(option) = options.get(index) {
                    let _ = value.set_if_changed(option.value.clone());
                }
            })
        };
        let track = Track::new(
            options.iter().map(|option| option.disabled),
            TrackLayout::Options(options.len()),
        );
        let view = track.view(name, options, typography, selected, choose)?;
        let view = self.remember(view, &track);
        Ok(bind_selection(view, value, move |tree, value| {
            track.select(tree, index_of(&value))
        }))
    }

    /// Selects an option by index and transfers focus when the group owns it.
    /// A value-backed choice also updates its signal. Out-of-range indices are ignored.
    ///
    /// # Errors
    /// Returns an error if the value binding, mounted nodes or focus cannot be updated.
    pub fn set_selected(&self, tree: &mut UiTree, index: usize) -> Result<(), UiError> {
        let index = match &self.source {
            Source::Index(initial) if index < 2 => {
                initial.set(index);
                Some(index)
            }
            Source::Index(_) => return Ok(()),
            Source::Value(value, options) => {
                let Some(option) = options.get(index) else {
                    return Ok(());
                };
                value
                    .set_if_changed(option.value.clone())
                    .map_err(ui_reactive_error)?;
                options.iter().position(|item| item.value == option.value)
            }
        };
        let mounted = self.mounted.borrow().clone();
        if let Some(track) = mounted {
            track.select(tree, index)?;
        }
        Ok(())
    }
}

impl Segmented<usize> {
    /// Builds a two-option choice whose callback receives the activated index.
    ///
    /// # Errors
    /// Returns an error if the handle is value-backed or keymap setup fails.
    pub fn view(
        &self,
        name: &str,
        options: [&str; 2],
        typography: TextStyle,
        callback: impl Fn(usize) + 'static,
    ) -> Result<View, UiError> {
        let initial = self.index_selection()?;
        let options = options.map(|label| SegmentOption::new((), label));
        let track = Track::new([false; 2], TrackLayout::IndexPair);
        let view = track.view(name, &options, typography, initial, Rc::new(callback))?;
        Ok(self.remember(view, &track))
    }

    /// Builds a two-way reactive index choice. The initial index is clamped to the last option.
    ///
    /// # Errors
    /// Returns an error if the handle is value-backed, the signal cannot be read or keymap setup fails.
    pub fn bound_view(
        &self,
        name: &str,
        options: [&str; 2],
        typography: TextStyle,
        selected: Signal<usize>,
    ) -> Result<View, UiError> {
        self.index_selection()?;
        let initial = untrack(|| selected.get())
            .map_err(ui_reactive_error)?
            .min(1);
        let options = options.map(|label| SegmentOption::new((), label));
        let choose = Rc::new(move |index| {
            let _ = selected.set_if_changed(index);
        });
        let track = Track::new([false; 2], TrackLayout::IndexPair);
        let view = track.view(name, &options, typography, Some(initial), choose)?;
        let view = self.remember(view, &track);
        Ok(bind_selection(view, selected, move |tree, index| {
            if index < track.len() {
                track.select(tree, Some(index))
            } else {
                Ok(())
            }
        }))
    }

    fn index_selection(&self) -> Result<Option<usize>, UiError> {
        let Source::Index(initial) = &self.source else {
            return Err(UiError::View(
                "mount a value-backed segmented choice with selection_view".into(),
            ));
        };
        let selected = self.mounted.borrow().as_ref().and_then(Track::selected);
        Ok(Some(selected.unwrap_or_else(|| initial.get())))
    }
}
