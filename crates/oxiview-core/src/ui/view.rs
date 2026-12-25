//! Declarative views and transactional mounting on the owning window thread.

use super::{
    NodeId, NodeMeasure, NodeSemantics, UiCommandSender, UiCommands, UiError, UiPointerEvent,
    UiTree,
    commands::Command,
    focus::FocusScope,
    pointer::NodeHandler,
    theme::{ThemeRole, ViewStyles, merge_patch},
};
use oxiview_reactive::{Owner, ReactiveError, Scope, Signal, batch, effect, signal};
use oxiview_scene::Primitive;
use oxiview_style::{Display, StateVariant, Style, StylePatch};
use oxiview_text::TextSystem;
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    hash::Hash,
    rc::Rc,
};

type Factory = Box<dyn FnOnce() -> Result<View, UiError>>;
pub(super) type Binding = Box<dyn FnOnce(NodeId, UiCommandSender) -> Result<(), UiError>>;
pub(super) type Setup = Box<dyn FnOnce(&mut UiTree, NodeId, Owner) -> Result<(), UiError>>;

/// An ephemeral construction description consumed once when mounted.
/// The framework retains only the resulting UI nodes, scopes, and bindings.
#[must_use]
pub struct View {
    factory: Option<Factory>,
    pub(super) native_view: Option<oxiview_base::NativeViewHandle>,
    style: Option<Style>,
    theme: Option<Box<ViewStyles>>,
    children: Vec<View>,
    handler: Option<Box<NodeHandler>>,
    content: Option<Vec<Primitive>>,
    measure: Option<Box<dyn NodeMeasure>>,
    semantics: Option<NodeSemantics>,
    interaction_group: Option<bool>,
    pub(super) overlay: Option<super::OverlayOptions>,
    pub(super) dismiss_handler: Option<Box<super::overlay::DismissHandler>>,
    pub(super) text_system: Option<Rc<RefCell<TextSystem>>>,
    pub(super) bindings: Vec<Binding>,
    pub(super) setup: Vec<Setup>,
    mounted: Vec<Box<dyn FnOnce(NodeId)>>,
}
/// Starts an ordinary retained node builder.
pub fn node() -> View {
    View {
        factory: None,
        native_view: None,
        style: None,
        theme: None,
        children: Vec::new(),
        handler: None,
        content: None,
        measure: None,
        semantics: None,
        interaction_group: None,
        overlay: None,
        dismiss_handler: None,
        text_system: None,
        bindings: Vec::new(),
        setup: Vec::new(),
        mounted: Vec::new(),
    }
}
/// Defers a function component until mount; it executes once for that mount.
pub fn component(factory: impl FnOnce() -> Result<View, UiError> + 'static) -> View {
    View {
        factory: Some(Box::new(factory)),
        ..node()
    }
}
impl View {
    /// Sets complete initial local style, including values equal to their defaults.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }
    /// Selects a single widget type for this node's theme rules.
    pub fn theme_type(mut self, widget: impl Into<String>) -> Self {
        self.theme.get_or_insert_with(Box::default).role = Some(ThemeRole {
            widget: Rc::from(widget.into()),
            base: None,
        });
        self
    }
    /// Selects a variant role with compatibility for the application's base role rules.
    ///
    /// For each property, the application's variant then base rules take precedence over
    /// the fallback theme's variant rules. Local declarations take precedence over all
    /// theme rules. Both role names are validated at mount.
    pub fn theme_variant(mut self, base: impl Into<String>, variant: impl Into<String>) -> Self {
        self.theme.get_or_insert_with(Box::default).role = Some(ThemeRole {
            widget: Rc::from(variant.into()),
            base: Some(Rc::from(base.into())),
        });
        self
    }
    /// Adds sparse local properties above theme rules and complete local values.
    pub fn style_patch(mut self, patch: StylePatch) -> Self {
        let styles = self.theme.get_or_insert_with(Box::default);
        merge_patch(&mut styles.base, Some(Box::new(patch)));
        self
    }
    /// Adds local properties for one interaction state, above the local base.
    pub fn style_variant(mut self, state: StateVariant, patch: StylePatch) -> Self {
        let styles = self.theme.get_or_insert_with(Box::default);
        merge_patch(&mut styles.variants[state as usize], Some(Box::new(patch)));
        self
    }
    /// Appends an ordered child description.
    pub fn child(mut self, child: View) -> Self {
        self.children.push(child);
        self
    }
    /// Appends ordered children.
    pub fn children(mut self, children: impl IntoIterator<Item = View>) -> Self {
        self.children.extend(children);
        self
    }
    /// Installs a node-owned pointer handler.
    pub fn on_pointer(
        mut self,
        handler: impl FnMut(&UiPointerEvent, &UiTree, &mut UiCommands) + 'static,
    ) -> Self {
        self.handler = Some(Box::new(handler));
        self
    }
    /// Sets node-local custom Scene primitives.
    pub fn content(mut self, content: Vec<Primitive>) -> Self {
        self.content = Some(content);
        self
    }
    /// Installs intrinsic measurement without a layout-engine dependency.
    pub fn measure(mut self, measure: impl NodeMeasure + 'static) -> Self {
        self.measure = Some(Box::new(measure));
        self
    }
    /// Reserves owned semantic metadata.
    pub fn semantics(mut self, semantics: NodeSemantics) -> Self {
        self.semantics = Some(semantics);
        self
    }
    /// Makes this node the source of `group_hovered` for its descendants.
    /// A nested interaction group supplies the state for its own descendants.
    pub fn interaction_group(mut self, marked: bool) -> Self {
        self.interaction_group = Some(marked);
        self
    }
    /// Overrides the `TextSystem` used by this view and its descendants during mount.
    pub fn text_system(mut self, system: Rc<RefCell<TextSystem>>) -> Self {
        self.text_system = Some(system);
        self
    }
    /// Installs a typed attachment when this description is mounted.
    pub fn attachment<T: 'static>(mut self, value: T) -> Self {
        self.setup.push(Box::new(move |tree, id, _| {
            tree.set_attachment(id, value).map(|_| ())
        }));
        self
    }
    /// Installs a gradient alpha mask on this node when mounted.
    pub fn alpha_mask(mut self, mask: oxiview_style::BackgroundGradient) -> Self {
        self.setup.push(Box::new(move |tree, id, _| {
            tree.set_alpha_mask(id, Some(mask)).map(|_| ())
        }));
        self
    }
    /// Mounts a zero-copy Scene subtree reference targeting `target` under `transform`.
    pub fn subtree_reference(mut self, target: NodeId, transform: oxiview_base::Affine) -> Self {
        self.setup.push(Box::new(move |tree, id, _| {
            tree.set_subtree_reference(id, Some((target, transform)))
                .map(|_| ())
        }));
        self
    }
    /// Installs an on-demand per-frame animation driver on this node when mounted.
    pub fn on_animation_frame(
        mut self,
        driver: impl FnMut(
            &mut UiTree,
            NodeId,
            std::time::Duration,
        ) -> Result<super::AnimationStatus, UiError>
        + 'static,
    ) -> Self {
        self.setup.push(Box::new(move |tree, id, _| {
            tree.set_animation_driver(id, driver)
        }));
        self
    }
    /// Runs once after this node and its children exist, before mount returns.
    ///
    /// Use this to update the tree from the mounted description. A failure removes
    /// the new subtree and is returned from [`UiTree::mount`].
    pub fn on_setup(
        mut self,
        callback: impl FnOnce(&mut UiTree, NodeId) -> Result<(), UiError> + 'static,
    ) -> Self {
        self.setup
            .push(Box::new(move |tree, id, _| callback(tree, id)));
        self
    }
    /// Installs a reactive binding that receives the mounted identity and its scoped sender.
    pub fn on_binding(
        mut self,
        binding: impl FnOnce(NodeId, UiCommandSender) -> Result<(), UiError> + 'static,
    ) -> Self {
        self.bindings.push(Box::new(binding));
        self
    }
    /// Receives the real identity after node construction; the callback runs once.
    pub fn on_mount(mut self, callback: impl FnOnce(NodeId) + 'static) -> Self {
        self.mounted.push(Box::new(callback));
        self
    }
    /// Binds complete typed style to the signals read by this computation.
    pub fn bind_style(
        mut self,
        mut compute: impl FnMut() -> Result<Style, ReactiveError> + 'static,
    ) -> Self {
        self.bindings.push(Box::new(move |id, sender| {
            effect(move || sender.set_style(id, compute()?).map_err(as_reactive)).map_err(as_ui)?;
            Ok(())
        }));
        self
    }
    /// Binds custom painting content without reconstructing the retained node.
    pub fn bind_content(
        mut self,
        mut compute: impl FnMut() -> Result<Vec<Primitive>, ReactiveError> + 'static,
    ) -> Self {
        self.bindings.push(Box::new(move |id, sender| {
            effect(move || sender.set_content(id, compute()?).map_err(as_reactive))
                .map_err(as_ui)?;
            Ok(())
        }));
        self
    }
    fn merge_component(mut inner: View, mut outer: View) -> View {
        if outer.style.is_some() {
            inner.style = outer.style.take();
        }
        if let Some(outer) = outer.theme.take() {
            if let Some(inner) = &mut inner.theme {
                inner.overlay(*outer);
            } else {
                inner.theme = Some(outer);
            }
        }
        if outer.handler.is_some() {
            inner.handler = outer.handler.take();
        }
        if outer.content.is_some() {
            inner.content = outer.content.take();
        }
        if outer.measure.is_some() {
            inner.measure = outer.measure.take();
        }
        if outer.semantics.is_some() {
            inner.semantics = outer.semantics.take();
        }
        inner.native_view = outer.native_view.or(inner.native_view);
        inner.interaction_group = outer.interaction_group.or(inner.interaction_group);
        if outer.overlay.is_some() {
            inner.overlay = outer.overlay.take();
        }
        if outer.dismiss_handler.is_some() {
            inner.dismiss_handler = outer.dismiss_handler.take();
        }
        if outer.text_system.is_some() {
            inner.text_system = outer.text_system.take();
        }
        inner.children.append(&mut outer.children);
        inner.bindings.append(&mut outer.bindings);
        inner.setup.append(&mut outer.setup);
        inner.mounted.append(&mut outer.mounted);
        inner
    }
}

impl UiTree {
    /// Consumes a Builder or function component under the parent, applying its
    /// initial bindings before returning. Dynamic handlers use deferred commands.
    pub fn mount(&mut self, parent: NodeId, view: View) -> Result<NodeId, UiError> {
        let root = self.mount_owned(parent, view)?;
        self.complete_mounts(&[root])?;
        Ok(root)
    }

    /// Mounts views under their respective parents and returns their root
    /// identities in input order. Applies initial bindings and layout after
    /// constructing the roots. A failed mount removes roots added by this call.
    pub fn mount_many(
        &mut self,
        views: impl IntoIterator<Item = (NodeId, View)>,
    ) -> Result<Vec<NodeId>, UiError> {
        let mut roots = Vec::new();
        for (parent, view) in views {
            match self.mount_owned(parent, view) {
                Ok(root) => roots.push(root),
                Err(error) => {
                    self.rollback_mounts(&roots)?;
                    return Err(error);
                }
            }
        }
        if !roots.is_empty() {
            self.complete_mounts(&roots)?;
        }
        Ok(roots)
    }

    fn mount_owned(&mut self, parent: NodeId, view: View) -> Result<NodeId, UiError> {
        let owner = self.lifetime_owner(parent)?;
        in_owner(owner, || self.mount_view(parent, view))
    }

    fn complete_mounts(&mut self, roots: &[NodeId]) -> Result<(), UiError> {
        let result = self
            .flush_updates(self.spatial.viewport, |_, _, _| {})
            .and_then(|applied| {
                for outcome in applied
                    .reports
                    .into_iter()
                    .flat_map(|report| report.outcomes)
                {
                    if let (Some(id), Err(error)) = (outcome.node, outcome.result)
                        && (roots.contains(&id)
                            || self
                                .ancestors(id)
                                .flatten()
                                .any(|node| roots.contains(&node.id)))
                    {
                        return Err(error);
                    }
                }
                Ok(())
            });
        if result.is_err() {
            self.rollback_mounts(roots)?;
        }
        result
    }

    fn rollback_mounts(&mut self, roots: &[NodeId]) -> Result<(), UiError> {
        for &root in roots.iter().rev() {
            if self.contains(root) {
                self.remove_raw(root)?;
            }
        }
        Ok(())
    }
    pub(super) fn mount_view(&mut self, parent: NodeId, view: View) -> Result<NodeId, UiError> {
        self.mount_inner(parent, view, 0)
    }
    fn mount_inner(
        &mut self,
        parent: NodeId,
        mut view: View,
        component_depth: usize,
    ) -> Result<NodeId, UiError> {
        if component_depth >= super::MAX_DEPTH {
            return Err(UiError::DepthLimit);
        }
        let scope = Scope::new().map_err(as_ui)?;
        let owner = scope.owner();
        if let Some(factory) = view.factory.take() {
            let inner = in_owner(owner, factory)?;
            let inner = View::merge_component(inner, view);
            let root = in_owner(owner, || {
                self.mount_inner(parent, inner, component_depth + 1)
            })?;
            self.node_mut(root)?.scopes.push(scope);
            return Ok(root);
        }
        let complete = if view.theme.is_some() {
            view.style.clone()
        } else {
            None
        };
        let root = self.append_scoped(parent, view.style.take().unwrap_or_default(), scope)?;
        let previous_text_system = view
            .text_system
            .take()
            .map(|system| self.visual.mounting_text_system.replace(system));
        let result = in_owner(owner, || {
            if let Some(handle) = view.native_view {
                self.mount_native_view(root, handle)?;
            }
            if let Some(marked) = view.interaction_group {
                self.change_interaction_group(root, marked)?;
            }
            if let Some(styles) = view.theme.take() {
                self.install_node_styles(root, *styles, complete)?;
            }
            if let Some(handler) = view.handler.take() {
                self.node(root)?;
                self.interaction
                    .handlers
                    .insert(root.slot, Rc::new(RefCell::new(handler)));
            }
            if let Some(content) = view.content.take() {
                self.set_content(root, content)?;
            }
            if let Some(measure) = view.measure.take() {
                self.node(root)?;
                self.arena.measures.insert(root.slot, measure);
            }
            if let Some(semantics) = view.semantics.take() {
                self.set_semantics(root, Some(semantics))?;
            }
            for child in view.children {
                self.mount_inner(root, child, component_depth)?;
            }
            for setup in view.setup {
                setup(self, root, owner)?;
            }
            if let Some(dismiss) = view.dismiss_handler.take() {
                self.node(root)?;
                self.spatial
                    .overlays
                    .dismiss_handlers
                    .insert(root.slot, Rc::new(RefCell::new(dismiss)));
            }
            if let Some(config) = view.overlay.take() {
                let mut handler = |_: &UiPointerEvent, _: &UiTree, _: &mut UiCommands| {};
                let mut work = super::commands::Work::default();
                self.set_overlay_inner(root, Some(config), &mut handler, &mut work)?;
            }
            for binding in view.bindings {
                binding(root, self.commands.mailbox.scoped(owner))?;
            }
            for mounted in view.mounted {
                mounted(root);
            }
            Ok(())
        });
        if let Some(previous) = previous_text_system {
            self.visual.mounting_text_system = previous;
        }
        if let Err(error) = result {
            self.remove_raw(root)?;
            return Err(error);
        }
        Ok(root)
    }
}

/// Creates a real container whose conditional child is mounted only while true.
/// The hidden branch and its scope are destroyed; the container identity persists.
pub fn show(
    condition: Signal<bool>,
    factory: impl Fn() -> Result<View, UiError> + 'static,
) -> View {
    let mut style = Style::default();
    style.layout.display = Display::Block;
    style.hit_test = false;
    let factory = Rc::new(factory);
    let mut view = node().style(style);
    view.setup.push(Box::new(move |tree, container, owner| {
        let sender = tree.commands.mailbox.scoped(owner);
        let mounted = Rc::new(RefCell::new(None::<NodeId>));
        effect(move || {
            let visible = condition.get()?;
            let mounted = Rc::clone(&mounted);
            let factory = Rc::clone(&factory);
            sender
                .mutate(
                    container,
                    Box::new(move |tree, handler, work| {
                        let current = *mounted
                            .try_borrow()
                            .map_err(|_| UiError::CommandBufferBusy)?;
                        if visible {
                            if current.is_none_or(|id| !tree.contains(id)) {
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
                                *mounted
                                    .try_borrow_mut()
                                    .map_err(|_| UiError::CommandBufferBusy)? = Some(child);
                            }
                            tree.apply(Command::Visible(container, true), handler, work)?;
                        } else {
                            tree.apply(Command::Visible(container, false), handler, work)?;
                            if let Some(child) = current
                                && tree.contains(child)
                            {
                                tree.apply(Command::Remove(child), handler, work)?;
                            }
                            *mounted
                                .try_borrow_mut()
                                .map_err(|_| UiError::CommandBufferBusy)? = None;
                        }
                        Ok(())
                    }),
                )
                .map_err(as_reactive)
        })
        .map_err(as_ui)?;
        Ok(())
    }));
    view
}

struct Entry<T> {
    root: NodeId,
    item: Signal<T>,
}

/// Creates a real container with keyed children. Retained keys keep their node
/// identities and item signals; changed item data updates bindings without
/// rerunning their function components. Duplicate keys reject the update.
pub fn keyed_for<T, K>(
    items: Signal<Vec<T>>,
    key: impl Fn(&T) -> K + 'static,
    render: impl Fn(Signal<T>) -> Result<View, UiError> + 'static,
) -> View
where
    T: Clone + 'static,
    K: Clone + Eq + Hash + 'static,
{
    let mut style = Style::default();
    style.layout.display = Display::Block;
    style.hit_test = false;
    let mut view = node().style(style);
    let key = Rc::new(key);
    let render = Rc::new(render);
    view.setup.push(Box::new(move |tree, container, owner| {
        let entries = Rc::new(RefCell::new(HashMap::<K, Entry<T>>::new()));
        let sender = tree.commands.mailbox.scoped(owner);
        effect(move || {
            let values = items.get()?;
            let entries = Rc::clone(&entries);
            let key = Rc::clone(&key);
            let render = Rc::clone(&render);
            sender
                .mutate(
                    container,
                    Box::new(move |tree, handler, work| {
                        let (keys, desired) = keyed_values(values, &*key)?;
                        let mut entries = entries
                            .try_borrow_mut()
                            .map_err(|_| UiError::CommandBufferBusy)?;
                        let removed_roots: HashSet<_> = entries
                            .iter()
                            .filter(|(key, _)| !keys.contains(*key))
                            .map(|(_, entry)| entry.root)
                            .filter(|&id| tree.parent(id) == Ok(Some(container)))
                            .collect();
                        let removed: Vec<_> = tree
                            .children(container)?
                            .iter()
                            .copied()
                            .filter(|id| removed_roots.contains(id))
                            .collect();
                        let scope = FocusScope::Subtrees(&removed_roots);
                        let recovery = tree.plan_focus_loss(scope)?;
                        let mut created = Vec::new();
                        for (key, value) in &desired {
                            if entries
                                .get(key)
                                .is_some_and(|entry| tree.contains(entry.root))
                            {
                                continue;
                            }
                            let new_entry =
                                mount_keyed_entry(tree, container, owner, value, &*render);
                            match new_entry {
                                Ok(entry) => created.push((key.clone(), entry)),
                                Err(error) => {
                                    for (_, entry) in created {
                                        tree.remove_raw(entry.root)?;
                                    }
                                    return Err(error);
                                }
                            }
                        }
                        // Once mounted, new rows must remain discoverable even if a
                        // later lifecycle callback or item binding rejects this update.
                        entries.extend(created);
                        tree.apply_focus_loss(scope, recovery)?;
                        for child in removed {
                            tree.apply(Command::Remove(child), handler, work)?;
                        }
                        entries.retain(|key, _| keys.contains(key));
                        for (index, (key, _)) in desired.iter().enumerate() {
                            let entry = entries.get(key).ok_or(UiError::StaleNode)?;
                            if tree.children(container)?.get(index) != Some(&entry.root) {
                                tree.apply(
                                    Command::Reparent(entry.root, container, index),
                                    handler,
                                    work,
                                )?;
                            }
                        }
                        batch(|| {
                            for (key, value) in desired {
                                let entry = entries.get(&key).ok_or(ReactiveError::Disposed)?;
                                entry.item.set(value)?;
                            }
                            Ok(())
                        })
                        .map_err(as_ui)
                    }),
                )
                .map_err(as_reactive)
        })
        .map_err(as_ui)?;
        Ok(())
    }));
    view
}

type KeyedValues<T, K> = (HashSet<K>, Vec<(K, T)>);

fn keyed_values<T, K: Clone + Eq + Hash>(
    values: Vec<T>,
    key: &impl Fn(&T) -> K,
) -> Result<KeyedValues<T, K>, UiError> {
    let mut keys = HashSet::new();
    let mut desired = Vec::new();
    for value in values {
        let item_key = key(&value);
        if !keys.insert(item_key.clone()) {
            return Err(UiError::DuplicateKey);
        }
        desired.push((item_key, value));
    }
    Ok((keys, desired))
}

fn mount_keyed_entry<T: Clone + 'static>(
    tree: &mut UiTree,
    container: NodeId,
    owner: Owner,
    value: &T,
    render: &impl Fn(Signal<T>) -> Result<View, UiError>,
) -> Result<Entry<T>, UiError> {
    owner
        .run(|| {
            let scope = Scope::new()?;
            let item_owner = scope.owner();
            let item = item_owner.run(|| signal(value.clone()))?;
            let root = item_owner.run(|| {
                let view = render(item).map_err(as_reactive)?;
                tree.mount_view(container, view).map_err(as_reactive)
            })?;
            tree.node_mut(root).map_err(as_reactive)?.scopes.push(scope);
            Ok(Entry { root, item })
        })
        .map_err(as_ui)
}

/// Alias for keyed list construction, convenient inside `view!` expressions.
pub fn for_each<T, K>(
    items: Signal<Vec<T>>,
    key: impl Fn(&T) -> K + 'static,
    render: impl Fn(Signal<T>) -> Result<View, UiError> + 'static,
) -> View
where
    T: Clone + 'static,
    K: Clone + Eq + Hash + 'static,
{
    keyed_for(items, key, render)
}

pub(super) fn as_ui(error: ReactiveError) -> UiError {
    UiError::Reactive(error.to_string())
}
fn in_owner<T>(owner: Owner, action: impl FnOnce() -> Result<T, UiError>) -> Result<T, UiError> {
    owner.run(|| Ok(action())).map_err(as_ui)?
}
pub(super) fn as_reactive(error: UiError) -> ReactiveError {
    ReactiveError::User(error.to_string())
}
