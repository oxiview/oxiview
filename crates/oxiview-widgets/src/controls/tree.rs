//! Hierarchical selection with keyed visible rows and independently retained keyboard focus.

mod row;

use super::{Handle, ScrollArea, reactive_ui_error, ui_reactive_error};
use crate::IconName;
use oxiview_core::{NodeSemantics, SemanticRole, TextStyle, UiError, View, component, keyed_for};
use oxiview_reactive::{Signal, effect, signal};
use std::{collections::BTreeSet, rc::Rc};

/// An identifiable branch or leaf of a tree. Keys must be unique within a tree.
pub struct TreeNode<K> {
    key: K,
    label: String,
    icon: Option<IconName>,
    badge: Option<String>,
    disabled: bool,
    children: Vec<Self>,
}

impl<K> TreeNode<K> {
    /// Creates an enabled leaf.
    #[must_use]
    pub fn new(key: K, label: impl Into<String>) -> Self {
        Self {
            key,
            label: label.into(),
            icon: None,
            badge: None,
            disabled: false,
            children: Vec::new(),
        }
    }
    /// Adds a decorative icon before the label.
    #[must_use]
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }
    /// Adds a trailing badge.
    #[must_use]
    pub fn badge(mut self, badge: impl Into<String>) -> Self {
        self.badge = Some(badge.into());
        self
    }
    /// Sets the availability of this row.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    /// Appends children in display order.
    #[must_use]
    pub fn children(mut self, children: impl IntoIterator<Item = Self>) -> Self {
        self.children.extend(children);
        self
    }
    /// Appends one child.
    #[must_use]
    pub fn child(mut self, child: Self) -> Self {
        self.children.push(child);
        self
    }
}

/// A vertically scrolling, single-selection outline on the owning window thread.
#[must_use]
pub struct TreeView<K> {
    roots: Vec<TreeNode<K>>,
    selected: Signal<Option<K>>,
    expanded: Option<Signal<BTreeSet<K>>>,
    initial: BTreeSet<K>,
    activate: Option<Rc<dyn Fn(K)>>,
    height: f64,
    indent: f64,
    label: String,
}

struct Entry<K> {
    node: TreeNode<K>,
    parent: Option<usize>,
    depth: usize,
    branch: bool,
    handle: Handle,
}
struct Outline<K> {
    entries: Vec<Entry<K>>,
    selected: Signal<Option<K>>,
    expanded: Signal<BTreeSet<K>>,
    visible: Signal<Vec<usize>>,
    tab_stop: Signal<Option<usize>>,
    activate: Option<Rc<dyn Fn(K)>>,
    height: f64,
    indent: f64,
}

impl<K: Clone + Ord + 'static> TreeView<K> {
    /// Creates an initially collapsed outline.
    pub fn new(roots: Vec<TreeNode<K>>, selected: Signal<Option<K>>) -> Self {
        Self {
            roots,
            selected,
            expanded: None,
            initial: BTreeSet::new(),
            activate: None,
            height: 28.,
            indent: 16.,
            label: "Tree".into(),
        }
    }
    /// Shares expansion with the caller. This takes precedence over initial expansion.
    pub fn expanded(mut self, expanded: Signal<BTreeSet<K>>) -> Self {
        self.expanded = Some(expanded);
        self
    }
    /// Supplies initially open branch keys for internally owned expansion.
    pub fn default_expanded(mut self, keys: impl IntoIterator<Item = K>) -> Self {
        self.initial = keys.into_iter().collect();
        self
    }
    /// Calls the callback when a row is activated by keyboard or pointer.
    pub fn on_activate(mut self, callback: impl Fn(K) + 'static) -> Self {
        self.activate = Some(Rc::new(callback));
        self
    }
    /// Sets each row's height in logical points.
    pub fn row_height(mut self, height: f64) -> Self {
        if height.is_finite() && height > 0. {
            self.height = height;
        }
        self
    }
    /// Sets the indentation per hierarchy level in logical points.
    pub fn indent(mut self, indent: f64) -> Self {
        if indent.is_finite() && indent >= 0. {
            self.indent = indent;
        }
        self
    }
    /// Sets the accessible name of the tree.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }
    /// Builds the viewport and its visible rows. Duplicate node keys fail at mount.
    #[must_use = "mount the returned view"]
    pub fn view(self, style: TextStyle) -> View {
        component(move || {
            let expanded = match self.expanded {
                Some(signal) => signal,
                None => signal(self.initial).map_err(ui_reactive_error)?,
            };
            let entries = flatten(self.roots)?;
            let visible = signal(Vec::new()).map_err(ui_reactive_error)?;
            let outline = Rc::new(Outline {
                entries,
                visible,
                tab_stop: signal(None).map_err(ui_reactive_error)?,
                expanded,
                selected: self.selected,
                activate: self.activate,
                height: self.height,
                indent: self.indent,
            });
            let rows = outline.clone();
            let items = keyed_for(
                visible,
                |i| *i,
                move |i| row::view(&rows, i.get().map_err(ui_reactive_error)?, style.clone()),
            );
            let view = ScrollArea::default()
                .vertical(&self.label, items)?
                .semantics(NodeSemantics::new(SemanticRole::Tree, self.label));
            let focus = outline.clone();
            Ok(view.on_binding(move |_, _| {
                effect(move || {
                    let key = focus.selected.get()?;
                    let current = oxiview_reactive::untrack(|| focus.tab_stop.get())?;
                    let stop = visible.with(|indices| {
                        let mut enabled = indices
                            .iter()
                            .copied()
                            .filter(|&i| !focus.entries[i].node.disabled);
                        current
                            .filter(|i| enabled.clone().any(|j| j == *i))
                            .or_else(|| {
                                enabled
                                    .clone()
                                    .find(|&i| Some(&focus.entries[i].node.key) == key.as_ref())
                                    .or_else(|| enabled.next())
                            })
                    })?;
                    focus.tab_stop.set_if_changed(stop)?;
                    Ok(())
                })
                .map_err(ui_reactive_error)?;
                effect(move || {
                    let indices = expanded.with(|open| outline.visible_rows(open))?;
                    visible.set_if_changed(indices)?;
                    Ok(())
                })
                .map(|_| ())
                .map_err(ui_reactive_error)
            }))
        })
    }
}

fn flatten<K: Clone + Ord>(roots: Vec<TreeNode<K>>) -> Result<Vec<Entry<K>>, UiError> {
    let mut pending: Vec<_> = roots
        .into_iter()
        .rev()
        .map(|node| (node, None, 0))
        .collect();
    let mut entries = Vec::new();
    let mut seen = BTreeSet::new();
    while let Some((mut node, parent, depth)) = pending.pop() {
        if !seen.insert(node.key.clone()) {
            return Err(UiError::DuplicateKey);
        }
        let branch = !node.children.is_empty();
        let id = entries.len();
        pending.extend(
            node.children
                .drain(..)
                .rev()
                .map(|child| (child, Some(id), depth + 1)),
        );
        entries.push(Entry {
            node,
            parent,
            depth,
            branch,
            handle: Handle::default(),
        });
    }
    Ok(entries)
}

impl<K: Clone + Ord + 'static> Outline<K> {
    fn visible_rows(&self, open: &BTreeSet<K>) -> Vec<usize> {
        let mut visible = Vec::new();
        let mut hidden_below = None;
        for (index, entry) in self.entries.iter().enumerate() {
            if hidden_below.is_some_and(|depth| entry.depth > depth) {
                continue;
            }
            visible.push(index);
            hidden_below = (entry.branch && !open.contains(&entry.node.key)).then_some(entry.depth);
        }
        visible
    }
    fn toggle(&self, i: usize) {
        let key = &self.entries[i].node.key;
        let _ = self.expanded.update(|open| {
            if !open.remove(key) {
                open.insert(key.clone());
            }
        });
    }
    fn activate(&self, i: usize) {
        let key = &self.entries[i].node.key;
        let _ = self.selected.set_if_changed(Some(key.clone()));
        if let Some(callback) = &self.activate {
            callback(key.clone());
        }
    }
}
