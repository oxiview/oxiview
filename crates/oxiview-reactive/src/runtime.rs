//! Owns the thread-local dependency graph and effect queue. The runtime drops user values after releasing its mutable borrow.

mod effect;
mod introspect;
mod scope;
mod signal;

pub use effect::{EffectHandle, batch, effect, flush, untrack};
use introspect::TriggerTrace;
pub use introspect::{
    ComputationKind, ComputationSnapshot, GraphSnapshot, ReactiveNodeId, ScopeSnapshot,
    SignalSnapshot, TriggerEvent, TriggerKind, graph_snapshot, set_trigger_trace,
    take_trigger_trace,
};
pub use scope::{Owner, Scope};
pub(super) use scope::{current_owner, hold_resource, release_resource};
pub use signal::{Memo, Signal, memo, signal};

use crate::{ReactiveError, Result};
use std::{
    any::Any,
    borrow::Cow,
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, VecDeque},
    panic::Location,
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};

const MAX_EFFECT_DEPTH: usize = 64;
static NEXT_RUNTIME: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Key {
    index: usize,
    generation: u64,
}
impl Key {
    pub(super) const INVALID: Self = Self {
        index: usize::MAX,
        generation: 0,
    };
}

struct Slot<T> {
    generation: u64,
    value: Option<T>,
}
pub(super) struct Arena<T> {
    slots: Vec<Slot<T>>,
    free: Vec<usize>,
}
impl<T> Default for Arena<T> {
    fn default() -> Self {
        Self {
            slots: Vec::new(),
            free: Vec::new(),
        }
    }
}
impl<T> Arena<T> {
    pub(super) fn insert(&mut self, value: T) -> Key {
        while let Some(index) = self.free.pop() {
            if let Some(slot) = self.slots.get_mut(index)
                && slot.value.is_none()
            {
                slot.value = Some(value);
                return Key {
                    index,
                    generation: slot.generation,
                };
            }
        }
        let index = self.slots.len();
        self.slots.push(Slot {
            generation: 1,
            value: Some(value),
        });
        Key {
            index,
            generation: 1,
        }
    }
    pub(super) fn get(&self, key: Key) -> Result<&T> {
        self.slots
            .get(key.index)
            .filter(|slot| slot.generation == key.generation)
            .and_then(|slot| slot.value.as_ref())
            .ok_or(ReactiveError::Disposed)
    }
    pub(super) fn get_mut(&mut self, key: Key) -> Result<&mut T> {
        self.slots
            .get_mut(key.index)
            .filter(|slot| slot.generation == key.generation)
            .and_then(|slot| slot.value.as_mut())
            .ok_or(ReactiveError::Disposed)
    }
    pub(super) fn remove(&mut self, key: Key) -> Option<T> {
        let slot = self.slots.get_mut(key.index)?;
        if slot.generation != key.generation {
            return None;
        }
        let value = slot.value.take()?;
        if let Some(next) = slot.generation.checked_add(1) {
            slot.generation = next;
            self.free.push(key.index);
        }
        Some(value)
    }
    pub(super) fn keys(&self) -> impl Iterator<Item = Key> + '_ {
        self.slots.iter().enumerate().filter_map(|(index, slot)| {
            slot.value.as_ref().map(|_| Key {
                index,
                generation: slot.generation,
            })
        })
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = (Key, &T)> + '_ {
        self.slots.iter().enumerate().filter_map(|(index, slot)| {
            slot.value.as_ref().map(|value| {
                (
                    Key {
                        index,
                        generation: slot.generation,
                    },
                    value,
                )
            })
        })
    }

    pub(super) fn len(&self) -> usize {
        self.slots
            .iter()
            .filter(|slot| slot.value.is_some())
            .count()
    }
}
struct ScopeState {
    parent: Option<Key>,
    children: BTreeSet<Key>,
    signals: BTreeSet<Key>,
    effects: BTreeSet<Key>,
    resources: BTreeSet<Key>,
}
impl ScopeState {
    fn new(parent: Option<Key>) -> Self {
        Self {
            parent,
            children: BTreeSet::new(),
            signals: BTreeSet::new(),
            effects: BTreeSet::new(),
            resources: BTreeSet::new(),
        }
    }
}
struct ResourceState {
    owner: Key,
    value: Box<dyn Any>,
}
type Value = Rc<RefCell<Box<dyn Any>>>;
type Callback = Rc<RefCell<Box<dyn FnMut() -> Result<()>>>>;
struct SignalState {
    owner: Key,
    value: Value,
    subscribers: BTreeSet<Key>,
    writes: u64,
}
struct EffectState {
    owner: Key,
    callback: Callback,
    dependencies: BTreeSet<Key>,
    derived: bool,
    output: Option<Key>,
    queued: bool,
    running: bool,
    failure: Option<ReactiveError>,
    runs: u64,
}
#[derive(Default)]
struct Garbage {
    signals: Vec<SignalState>,
    effects: Vec<EffectState>,
    resources: Vec<Box<dyn Any>>,
}
#[derive(Default)]
struct IntrospectMeta {
    signal_locations: Vec<Option<&'static Location<'static>>>,
    effect_locations: Vec<Option<&'static Location<'static>>>,
    signal_labels: BTreeMap<Key, Cow<'static, str>>,
    effect_labels: BTreeMap<Key, Cow<'static, str>>,
    memo_outputs: BTreeSet<Key>,
}
struct Runtime {
    id: u64,
    active_owners: Vec<Key>,
    scopes: Arena<ScopeState>,
    signals: Arena<SignalState>,
    effects: Arena<EffectState>,
    resources: Arena<ResourceState>,
    owner: Key,
    current_effect: Option<Key>,
    tracking: bool,
    batch_depth: usize,
    processing: bool,
    effect_depth: usize,
    evaluations: usize,
    queue: VecDeque<Key>,
    trigger_trace: Option<Box<TriggerTrace>>,
    meta: Box<IntrospectMeta>,
}
impl Runtime {
    fn new() -> Self {
        let mut scopes = Arena::default();
        let root = scopes.insert(ScopeState::new(None));
        let id = NEXT_RUNTIME
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |next| {
                next.checked_add(1)
            })
            .unwrap_or(0);
        Self {
            id,
            active_owners: Vec::new(),
            scopes,
            signals: Arena::default(),
            effects: Arena::default(),
            resources: Arena::default(),
            owner: root,
            current_effect: None,
            tracking: true,
            batch_depth: 0,
            processing: false,
            effect_depth: 0,
            evaluations: 0,
            queue: VecDeque::new(),
            trigger_trace: None,
            meta: Box::default(),
        }
    }
    fn validate_adoption(&self, moving: Owner, new_parent: Owner) -> Result<Option<Key>> {
        moving.check_runtime(self)?;
        new_parent.check_runtime(self)?;
        let old_parent = self
            .scopes
            .get(moving.key)?
            .parent
            .ok_or(ReactiveError::RootScope)?;
        self.scopes.get(new_parent.key)?;
        self.scopes.get(old_parent)?;
        if new_parent.key == old_parent {
            return Ok(None);
        }
        if self.scope_contains(moving.key, new_parent.key)? {
            return Err(ReactiveError::ScopeCycle);
        }
        for active in &self.active_owners {
            // A disposed context remains entered until its closure returns.
            if self.scopes.get(*active).is_ok() && self.scope_contains(moving.key, *active)? {
                return Err(ReactiveError::ActiveScope);
            }
        }
        Ok(Some(old_parent))
    }
    fn scope_contains(&self, ancestor: Key, descendant: Key) -> Result<bool> {
        let mut current = Some(descendant);
        for _ in 0..=self.scopes.slots.len() {
            let Some(key) = current else {
                return Ok(false);
            };
            if key == ancestor {
                return Ok(true);
            }
            current = self.scopes.get(key)?.parent;
        }
        Err(ReactiveError::ScopeCycle)
    }
    fn schedule(&mut self, key: Key) {
        let mut pending = vec![key];
        while let Some(key) = pending.pop() {
            let output = match self.effects.get_mut(key) {
                Ok(effect) if !effect.queued => {
                    effect.queued = true;
                    effect.failure = None;
                    self.queue.push_back(key);
                    effect.output
                }
                _ => continue,
            };
            if let Some(output) = output
                && let Ok(signal) = self.signals.get(output)
            {
                for dependent in signal.subscribers.iter().rev() {
                    if self
                        .effects
                        .get(*dependent)
                        .is_ok_and(|effect| effect.derived)
                    {
                        pending.push(*dependent);
                    }
                }
            }
        }
    }
    fn schedule_traced(&mut self, key: Key, causes: &[ReactiveNodeId]) {
        let mut pending = vec![key];
        let mut visited = BTreeSet::new();
        while let Some(key) = pending.pop() {
            if !visited.insert(key) {
                continue;
            }
            let output = match self.effects.get_mut(key) {
                Ok(effect) => {
                    if let Some(trace) = &mut self.trigger_trace {
                        trace.add_pending_causes(key, causes);
                    }
                    if !effect.queued {
                        effect.queued = true;
                        effect.failure = None;
                        self.queue.push_back(key);
                    }
                    effect.output
                }
                Err(_) => continue,
            };
            if let Some(output) = output
                && let Ok(signal) = self.signals.get(output)
            {
                for dependent in signal.subscribers.iter().rev() {
                    if self
                        .effects
                        .get(*dependent)
                        .is_ok_and(|effect| effect.derived)
                    {
                        pending.push(*dependent);
                    }
                }
            }
        }
    }
    #[cold]
    #[inline(never)]
    fn notify_traced(&mut self, key: Key, subscribers: &[Key]) {
        let Some(trace) = &mut self.trigger_trace else {
            return;
        };
        let memo_output = self.meta.memo_outputs.contains(&key);
        let propagated = if !memo_output {
            let signal_id = ReactiveNodeId::signal(key);
            let label = self.meta.signal_labels.get(&key).cloned();
            let causes = trace.current_causes();
            trace.record(TriggerKind::SignalWrite, signal_id, label, causes);
            vec![signal_id]
        } else {
            trace.current_causes()
        };
        for &effect in subscribers {
            self.schedule_traced(effect, &propagated);
        }
    }
    fn notify(&mut self, key: Key) -> Result<()> {
        let subscribers = {
            let signal = self.signals.get_mut(key)?;
            signal.writes = signal.writes.saturating_add(1);
            signal.subscribers.iter().copied().collect::<Vec<_>>()
        };
        if self.trigger_trace.is_none() {
            for effect in subscribers {
                self.schedule(effect);
            }
        } else {
            self.notify_traced(key, &subscribers);
        }
        Ok(())
    }
    fn track(&mut self, key: Key) -> Result<()> {
        if self.tracking
            && let Some(effect) = self.current_effect
        {
            self.effects.get_mut(effect)?.dependencies.insert(key);
            self.signals.get_mut(key)?.subscribers.insert(effect);
        }
        Ok(())
    }
    fn remove_effect(&mut self, key: Key, garbage: &mut Garbage) {
        if let Some(effect) = self.effects.remove(key) {
            for dep in &effect.dependencies {
                if let Ok(signal) = self.signals.get_mut(*dep) {
                    signal.subscribers.remove(&key);
                }
            }
            if let Ok(scope) = self.scopes.get_mut(effect.owner) {
                scope.effects.remove(&key);
            }
            self.queue.retain(|queued| *queued != key);
            if !self.meta.effect_labels.is_empty() {
                self.meta.effect_labels.remove(&key);
            }
            if let Some(slot) = self.meta.effect_locations.get_mut(key.index) {
                *slot = None;
            }
            if let Some(trace) = &mut self.trigger_trace {
                trace.remove_effect(key);
            }
            garbage.effects.push(effect);
        }
    }
    fn remove_signal(&mut self, key: Key, garbage: &mut Garbage) {
        if let Some(signal) = self.signals.remove(key) {
            for effect in &signal.subscribers {
                if let Ok(effect) = self.effects.get_mut(*effect) {
                    effect.dependencies.remove(&key);
                }
            }
            if let Ok(scope) = self.scopes.get_mut(signal.owner) {
                scope.signals.remove(&key);
            }
            if !self.meta.signal_labels.is_empty() {
                self.meta.signal_labels.remove(&key);
            }
            if !self.meta.memo_outputs.is_empty() {
                self.meta.memo_outputs.remove(&key);
            }
            if let Some(slot) = self.meta.signal_locations.get_mut(key.index) {
                *slot = None;
            }
            garbage.signals.push(signal);
        }
    }
    fn dispose_scope(&mut self, key: Key) -> Garbage {
        let mut garbage = Garbage::default();
        let mut stack = vec![(key, false)];
        while let Some((key, visited)) = stack.pop() {
            if !visited {
                if let Ok(scope) = self.scopes.get(key) {
                    stack.push((key, true));
                    stack.extend(
                        scope
                            .children
                            .iter()
                            .rev()
                            .copied()
                            .map(|child| (child, false)),
                    );
                }
            } else if let Some(scope) = self.scopes.remove(key) {
                for effect in scope.effects {
                    self.remove_effect(effect, &mut garbage);
                }
                for signal in scope.signals {
                    self.remove_signal(signal, &mut garbage);
                }
                for resource in scope.resources {
                    if let Some(resource) = self.resources.remove(resource) {
                        garbage.resources.push(resource.value);
                    }
                }
                if let Some(parent) = scope.parent
                    && let Ok(parent) = self.scopes.get_mut(parent)
                {
                    parent.children.remove(&key);
                }
            }
        }
        garbage
    }
    fn clear_queue(&mut self, reason: &ReactiveError) {
        for key in self.queue.drain(..) {
            if let Ok(effect) = self.effects.get_mut(key) {
                effect.queued = false;
                if effect.derived {
                    effect.failure = Some(reason.clone());
                }
            }
        }
        if let Some(trace) = &mut self.trigger_trace {
            trace.clear_pending();
        }
    }
}
thread_local! { static RUNTIME: RefCell<Runtime> = RefCell::new(Runtime::new()); }
fn runtime<R>(f: impl FnOnce(&mut Runtime) -> Result<R>) -> Result<R> {
    RUNTIME
        .try_with(|cell| {
            let mut state = cell
                .try_borrow_mut()
                .map_err(|_| ReactiveError::BorrowConflict)?;
            if state.id == 0 {
                return Err(ReactiveError::Exhausted);
            }
            f(&mut state)
        })
        .map_err(|_| ReactiveError::RuntimeUnavailable)?
}

/// Current live resource counts for deterministic lifecycle diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RuntimeStats {
    /// Live scopes, including the thread root.
    pub scopes: usize,
    /// Live signal storage slots.
    pub signals: usize,
    /// Live effects and derived computations.
    pub effects: usize,
    /// Scope-owned auxiliary resources, including local-task cancellation guards.
    pub resources: usize,
    /// Pending effect evaluations.
    pub pending: usize,
}
/// Inspects live runtime resource counts without creating subscriptions.
///
/// # Errors
/// Returns an error if the owning runtime is unavailable or already borrowed.
pub fn runtime_stats() -> Result<RuntimeStats> {
    runtime(|state| {
        Ok(RuntimeStats {
            scopes: state.scopes.len(),
            signals: state.signals.len(),
            effects: state.effects.len(),
            resources: state.resources.len(),
            pending: state.queue.len(),
        })
    })
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
