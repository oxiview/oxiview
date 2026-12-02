//! Retained tab bars bind the active page to one application value on the window thread.

mod face;
mod layout;

use super::choice::{Axis, Navigation, bind_selection, focus_policy};
use super::indicator::{Indicator, SlotAxis};
use super::theme::ensure_theme;
use super::ui_reactive_error;
use crate::IconName;
use face::TabFace;
use oxiview_core::{NodeId, NodeSemantics, SemanticRole, TextStyle, UiError, UiTree, View};
use oxiview_reactive::{Signal, untrack};
use std::{cell::RefCell, rc::Rc};

// The native grid clamps positive explicit tracks at this count. Beyond it, distinct tabs overlap.
const MAX_TAB_TRACKS: usize = 10_000;

/// A page choice with an optional leading icon and trailing count.
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub struct TabItem<T> {
    /// Application value selected by activating the tab. Values should be unique.
    pub value: T,
    /// Visible title and accessible name.
    pub title: String,
    /// Decorative icon before the title.
    pub icon: Option<IconName>,
    /// Optional count rendered after the title and exposed as the accessible value.
    pub badge: Option<String>,
    /// Whether the item is unavailable for pointer and keyboard activation.
    pub disabled: bool,
}

impl<T> TabItem<T> {
    /// Creates an enabled tab with a text title.
    pub fn new(value: T, title: impl Into<String>) -> Self {
        Self {
            value,
            title: title.into(),
            icon: None,
            badge: None,
            disabled: false,
        }
    }

    /// Adds a leading navigation icon.
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Adds a trailing count badge.
    pub fn badge(mut self, text: impl Into<String>) -> Self {
        self.badge = Some(text.into());
        self
    }

    /// Sets this tab's input availability.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// Direction of the tab list and its arrow-key navigation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabOrientation {
    /// Tabs advance from left to right.
    #[default]
    Horizontal,
    /// Tabs advance from top to bottom.
    Vertical,
}

/// Selection treatment used by the tab bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabStyleVariant {
    /// An accent line along the bottom edge, or the leading edge of a vertical list.
    #[default]
    Underline,
    /// A rounded selection surface behind the active tab's contents.
    Pill,
}

/// Window-thread handle for a tab list with automatic activation during keyboard traversal.
#[derive(Clone)]
#[must_use]
pub struct Tabs<T> {
    value: Signal<T>,
    items: Rc<[TabItem<T>]>,
    orientation: TabOrientation,
    variant: TabStyleVariant,
    mounted: Rc<RefCell<Rc<[TabFace]>>>,
}

impl<T> Tabs<T> {
    /// Creates a horizontal underlined tab list bound to the active page value.
    pub fn new(value: Signal<T>, items: Vec<TabItem<T>>) -> Self {
        Self {
            value,
            items: items.into(),
            orientation: TabOrientation::default(),
            variant: TabStyleVariant::default(),
            mounted: Rc::default(),
        }
    }

    /// Sets the arrangement of the tabs and their navigation keys.
    pub fn orientation(mut self, orientation: TabOrientation) -> Self {
        self.orientation = orientation;
        self
    }

    /// Sets the treatment of the selected tab.
    pub fn variant(mut self, variant: TabStyleVariant) -> Self {
        self.variant = variant;
        self
    }

    /// Returns the item identity in the most recently mounted list, if available.
    pub fn node(&self, index: usize) -> Option<NodeId> {
        self.mounted.borrow().get(index)?.node()
    }
}

impl<T: Clone + PartialEq + 'static> Tabs<T> {
    /// Builds a tab list with one tab stop. Its label names the list to accessibility clients.
    /// An unmatched value leaves the indicator hidden and the first enabled tab reachable.
    ///
    /// # Errors
    /// Returns a view error if the list exceeds the native grid's 10,000 tracks or its
    /// keyboard bindings are invalid. A disposed application signal returns a reactive error.
    pub fn view(&self, name: &str, typography: TextStyle) -> Result<View, UiError> {
        if self.items.len() > MAX_TAB_TRACKS {
            return Err(UiError::View(format!(
                "tab list exceeds the native grid limit of {MAX_TAB_TRACKS} tracks"
            )));
        }
        let current = untrack(|| self.value.get()).map_err(ui_reactive_error)?;
        let selected = self.items.iter().position(|item| item.value == current);
        let stop = tab_stop(&self.items, selected);
        let axis = self.orientation;
        let faces: Rc<[TabFace]> = self.items.iter().map(|_| TabFace::default()).collect();
        let navigation = Navigation::new(
            axis.keys(),
            self.items
                .iter()
                .zip(faces.iter())
                .map(|(item, tab)| (tab.face.clone(), item.disabled)),
        )?;
        let indicator = Indicator::default();
        let mut bar = layout::bar(axis, self.variant, self.items.len())
            .semantics(NodeSemantics::new(SemanticRole::TabList, name))
            .child(indicator.view(
                axis.slots(),
                selected,
                layout::indicator(axis, self.variant),
            ));
        let choose = self.activation();
        for (index, (item, face)) in self.items.iter().zip(faces.iter()).enumerate() {
            let body = layout::tab(axis, self.variant, index, focus_policy(Some(index) == stop))?;
            let tab = face.contents(body, item, typography.clone(), Some(index) == selected);
            bar = bar.child(navigation.item(tab, index, &item.title, choose.clone()));
        }
        let mounted = self.mounted.clone();
        let mounted_faces = faces.clone();
        let bar = bar.on_mount(move |_| *mounted.borrow_mut() = mounted_faces);
        let items = self.items.clone();
        let list = MountedTabs {
            faces,
            indicator,
            axis,
        };
        let active = std::cell::Cell::new((selected, stop));
        Ok(ensure_theme(bind_selection(
            bar,
            self.value,
            move |tree, value| {
                let next = items.iter().position(|item| item.value == value);
                let (previous, old_stop) = active.get();
                if next != previous {
                    let new_stop = tab_stop(&items, next);
                    list.select(tree, previous, next, old_stop, new_stop)?;
                    active.set((next, new_stop));
                }
                Ok(())
            },
        )))
    }

    fn activation(&self) -> Rc<dyn Fn(usize)> {
        let value = self.value;
        let items = self.items.clone();
        Rc::new(move |index| {
            if let Some(item) = items.get(index) {
                let _ = value.set_if_changed(item.value.clone());
            }
        })
    }
}

impl TabOrientation {
    fn keys(self) -> Axis {
        match self {
            Self::Horizontal => Axis::Horizontal,
            Self::Vertical => Axis::Vertical,
        }
    }

    fn slots(self) -> SlotAxis {
        match self {
            Self::Horizontal => SlotAxis::Horizontal,
            Self::Vertical => SlotAxis::Vertical,
        }
    }
}

struct MountedTabs {
    faces: Rc<[TabFace]>,
    indicator: Indicator,
    axis: TabOrientation,
}

impl MountedTabs {
    fn select(
        &self,
        tree: &mut UiTree,
        previous: Option<usize>,
        next: Option<usize>,
        old_stop: Option<usize>,
        stop: Option<usize>,
    ) -> Result<(), UiError> {
        let node = |index| self.faces.get(index).and_then(TabFace::node);
        let transfer = tree
            .focused_node()
            .is_some_and(|id| self.faces.iter().any(|face| face.node() == Some(id)));
        self.indicator.move_to(
            tree,
            previous.and_then(node),
            next.and_then(|index| Some((index, node(index)?))),
            self.axis.slots(),
        )?;
        for (index, face) in self.faces.iter().enumerate() {
            let index = Some(index);
            if [previous, next, old_stop, stop].contains(&index) {
                face.select(tree, index == next, index == stop)?;
            }
        }
        if transfer && let Some(id) = stop.and_then(node) {
            tree.focus(id)?;
        }
        Ok(())
    }
}

fn tab_stop<T>(items: &[TabItem<T>], selected: Option<usize>) -> Option<usize> {
    selected
        .filter(|&index| items.get(index).is_some_and(|item| !item.disabled))
        .or_else(|| items.iter().position(|item| !item.disabled))
}
