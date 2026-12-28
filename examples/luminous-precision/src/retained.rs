//! Preserve the user's location across a palette rebuild and gate playback by viewport.

use oxiview::input::SemanticRole;
use oxiview::{NodeId, Point, ReactiveError, Signal, UiError, UiTree, View, signal};
use std::{cell::Cell, rc::Rc};

#[derive(Clone)]
pub(crate) struct Playback {
    node: Rc<Cell<Option<NodeId>>>,
    pub enabled: Signal<bool>,
}

impl Playback {
    pub(crate) fn new() -> Result<Self, ReactiveError> {
        Ok(Self {
            node: Rc::new(Cell::new(None)),
            enabled: signal(false)?,
        })
    }

    pub(crate) fn track(&self, view: View) -> View {
        let node = Rc::clone(&self.node);
        view.on_mount(move |id| node.set(Some(id)))
    }

    pub(crate) fn update(
        &self,
        tree: &UiTree,
        playing: bool,
        bottom: f64,
    ) -> Result<(), ReactiveError> {
        let visible = playing
            && self
                .node
                .get()
                .and_then(|id| tree.bounds(id).ok())
                .is_some_and(|rect| rect.edges()[3] > 56. && rect.origin().y() < bottom);
        self.enabled.set_if_changed(visible)?;
        Ok(())
    }
}

#[derive(Default)]
pub(crate) struct Location {
    scroll: Option<(String, Point)>,
    focus: Option<(Vec<usize>, SemanticRole)>,
}

impl Location {
    pub(crate) fn capture(tree: &UiTree, slot: NodeId) -> Result<Self, UiError> {
        let Some(&root) = tree.children(slot)?.first() else {
            return Ok(Self::default());
        };
        let mut location = Self::default();
        // Only remember the outer viewport. Each local demo owns its nested scrolling.
        for id in std::iter::once(root).chain(tree.children(root)?.iter().copied()) {
            if let Some(info) = tree.semantics(id)?
                && info.role == SemanticRole::ScrollArea
                && let Some(&viewport) = tree.children(id)?.first()
            {
                location.scroll = Some((info.label.clone(), tree.scroll_offset(viewport)?));
                break;
            }
        }
        if let Some(mut id) = tree.focused_node()
            && let Some(info) = tree.semantics(id)?
        {
            let mut path = Vec::new();
            while id != root {
                let Some(parent) = tree.parent(id)? else {
                    return Ok(location);
                };
                let Some(index) = tree.children(parent)?.iter().position(|&child| child == id)
                else {
                    return Ok(location);
                };
                path.push(index);
                id = parent;
            }
            path.reverse();
            location.focus = Some((path, info.role.clone()));
        }
        Ok(location)
    }

    pub(crate) fn restore(self, view: View) -> View {
        if self.focus.is_none() && self.scroll.is_none() {
            return view;
        }
        let mut saved = Some(self);
        view.on_layout_change(move |tree, root, _| {
            let Some(location) = saved.take() else {
                return Ok(());
            };
            if let Some((name, offset)) = location.scroll {
                let mut target = None;
                for id in std::iter::once(root).chain(tree.children(root)?.iter().copied()) {
                    if tree
                        .semantics(id)?
                        .is_some_and(|s| s.role == SemanticRole::ScrollArea && s.label == name)
                    {
                        target = tree.children(id)?.first().copied();
                        break;
                    }
                }
                let Some(viewport) = target else {
                    return Ok(());
                };
                tree.set_scroll_offset(viewport, offset)?;
            }
            if let Some((path, role)) = location.focus {
                let mut target = root;
                for index in path {
                    let Some(&next) = tree.children(target)?.get(index) else {
                        return Ok(());
                    };
                    target = next;
                }
                if tree.semantics(target)?.is_some_and(|s| s.role == role) {
                    tree.focus(target)?;
                }
            }
            Ok(())
        })
    }
}
