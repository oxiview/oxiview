//! Read-only reactive graph snapshots and runtime-toggled trigger traces.
//!
//! Introspection queries run on the thread owning the reactive runtime and return plain
//! data (`Send + Sync`) snapshots safe to send to an off-thread developer Inspector.

use super::{Key, Runtime, runtime};
use crate::Result;
use std::{
    borrow::Cow,
    collections::{BTreeMap, VecDeque},
    fmt,
    panic::Location,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum NodeKind {
    Scope,
    Signal,
    Computation,
}

/// Opaque, stable identifier for a live reactive scope, signal, or computation.
///
/// Identifiers never collide across scopes, signals, and computations within a runtime
/// and change generation when a disposed slot is reused. Plain data (`Send + Sync`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ReactiveNodeId {
    kind: NodeKind,
    index: usize,
    generation: u64,
}

/// Read-only point-in-time snapshot of the current thread's reactive dependency graph.
///
/// Plain data (`Send + Sync`) safe to transfer across threads for developer inspection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphSnapshot {
    /// Live owning scopes, including the thread root scope.
    pub scopes: Vec<ScopeSnapshot>,
    /// Live user-created signals.
    pub signals: Vec<SignalSnapshot>,
    /// Live effects and derived memos.
    pub computations: Vec<ComputationSnapshot>,
}

/// Snapshot of a live reactive scope and its ownership parent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScopeSnapshot {
    /// Stable scope identifier.
    pub id: ReactiveNodeId,
    /// Owning parent scope, or `None` for the thread's implicit root scope.
    pub parent: Option<ReactiveNodeId>,
}

/// Snapshot of a live reactive signal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignalSnapshot {
    /// Stable signal identifier.
    pub id: ReactiveNodeId,
    /// Owning scope identifier.
    pub owner: ReactiveNodeId,
    /// Optional diagnostic label assigned via [`super::Signal::set_label`].
    pub label: Option<Cow<'static, str>>,
    /// Source location where [`super::signal`] was called.
    pub location: &'static Location<'static>,
    /// Computations currently subscribed to this signal.
    pub subscribers: Vec<ReactiveNodeId>,
    /// Total number of committed writes to this signal.
    pub writes: u64,
}

/// Kind of reactive computation represented in a [`GraphSnapshot`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ComputationKind {
    /// Observing side effect created with [`super::effect`].
    Effect,
    /// Cached derived computation created with [`super::memo`].
    Memo,
}

/// Snapshot of a live reactive effect or memo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComputationSnapshot {
    /// Stable computation identifier.
    pub id: ReactiveNodeId,
    /// Owning scope identifier.
    pub owner: ReactiveNodeId,
    /// Whether this computation is an observing effect or a derived memo.
    pub kind: ComputationKind,
    /// Optional diagnostic label assigned via [`super::EffectHandle::set_label`] or
    /// [`super::Memo::set_label`].
    pub label: Option<Cow<'static, str>>,
    /// Source location where [`super::effect`] or [`super::memo`] was called.
    pub location: &'static Location<'static>,
    /// Signals and memos currently tracked by this computation.
    pub dependencies: Vec<ReactiveNodeId>,
    /// Total number of times this computation has executed.
    pub runs: u64,
    /// Whether the computation's most recent execution failed.
    pub failed: bool,
}

/// Kind of reactive activity recorded in a [`TriggerEvent`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TriggerKind {
    /// A user signal value was written and notified subscribers.
    SignalWrite,
    /// A derived memo computation executed.
    MemoRun,
    /// An observing effect executed.
    EffectRun,
}

/// A single recorded write or computation run in the runtime trigger trace.
///
/// Plain data (`Send + Sync`) safe to transfer across threads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriggerEvent {
    /// Monotonic event sequence number within the current trigger trace session.
    pub sequence: u64,
    /// Whether this event represents a signal write, memo run, or effect run.
    pub kind: TriggerKind,
    /// Signal or computation that was written or executed.
    pub target: ReactiveNodeId,
    /// Optional diagnostic label of `target` at the time of the event.
    pub label: Option<Cow<'static, str>>,
    /// Signals that caused this write or computation run.
    pub causes: Vec<ReactiveNodeId>,
}

impl ReactiveNodeId {
    pub(super) const fn scope(key: Key) -> Self {
        Self {
            kind: NodeKind::Scope,
            index: key.index,
            generation: key.generation,
        }
    }

    pub(super) const fn signal(key: Key) -> Self {
        Self {
            kind: NodeKind::Signal,
            index: key.index,
            generation: key.generation,
        }
    }

    pub(super) const fn computation(key: Key) -> Self {
        Self {
            kind: NodeKind::Computation,
            index: key.index,
            generation: key.generation,
        }
    }
}

impl fmt::Display for ReactiveNodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let prefix = match self.kind {
            NodeKind::Scope => "scope",
            NodeKind::Signal => "signal",
            NodeKind::Computation => "computation",
        };
        write!(f, "{prefix}#{}g{}", self.index, self.generation)
    }
}

/// Captures a read-only snapshot of the current thread's reactive graph without creating
/// subscriptions.
///
/// Must be called on the thread owning the reactive runtime. The returned [`GraphSnapshot`]
/// is plain data (`Send + Sync`) and may be sent to another thread.
///
/// # Errors
/// Returns an error if the owning runtime is unavailable, exhausted, or already borrowed.
pub fn graph_snapshot() -> Result<GraphSnapshot> {
    runtime(|state| Ok(build_graph_snapshot(state)))
}

/// Enables or disables the current thread's bounded reactive trigger trace.
///
/// Passing `Some(capacity)` with `capacity > 0` enables tracing with a ring buffer holding
/// at most `capacity` recent [`TriggerEvent`]s, evicting the oldest event when full.
/// Passing `None` or `Some(0)` disables tracing and clears buffered events.
///
/// # Errors
/// Returns an error if the owning runtime is unavailable, exhausted, or already borrowed.
pub fn set_trigger_trace(capacity: Option<usize>) -> Result<()> {
    runtime(|state| {
        match capacity.filter(|cap| *cap > 0) {
            Some(cap) => match &mut state.trigger_trace {
                Some(trace) => trace.set_capacity(cap),
                None => state.trigger_trace = Some(Box::new(TriggerTrace::new(cap))),
            },
            None => state.trigger_trace = None,
        }
        Ok(())
    })
}

/// Drains and returns all buffered [`TriggerEvent`]s in chronological order.
///
/// Leaves tracing enabled or disabled in its current state. Returns an empty vector when
/// tracing is disabled or no events occurred since the last drain.
///
/// # Errors
/// Returns an error if the owning runtime is unavailable, exhausted, or already borrowed.
pub fn take_trigger_trace() -> Result<Vec<TriggerEvent>> {
    runtime(|state| {
        Ok(state
            .trigger_trace
            .as_deref_mut()
            .map_or_else(Vec::new, TriggerTrace::drain_events))
    })
}

pub(super) struct TriggerTrace {
    capacity: usize,
    next_sequence: u64,
    events: VecDeque<TriggerEvent>,
    pending_causes: BTreeMap<Key, Vec<ReactiveNodeId>>,
    active_causes: Vec<Vec<ReactiveNodeId>>,
}

impl TriggerTrace {
    fn new(capacity: usize) -> Self {
        Self {
            capacity,
            next_sequence: 0,
            events: VecDeque::with_capacity(capacity.min(1024)),
            pending_causes: BTreeMap::new(),
            active_causes: Vec::new(),
        }
    }

    fn set_capacity(&mut self, capacity: usize) {
        self.capacity = capacity;
        while self.events.len() > capacity {
            self.events.pop_front();
        }
    }

    pub(super) fn current_causes(&self) -> Vec<ReactiveNodeId> {
        self.active_causes.last().cloned().unwrap_or_default()
    }

    pub(super) fn record(
        &mut self,
        kind: TriggerKind,
        target: ReactiveNodeId,
        label: Option<Cow<'static, str>>,
        causes: Vec<ReactiveNodeId>,
    ) {
        let sequence = self.next_sequence;
        self.next_sequence = self.next_sequence.saturating_add(1);
        if self.events.len() >= self.capacity {
            self.events.pop_front();
        }
        self.events.push_back(TriggerEvent {
            sequence,
            kind,
            target,
            label,
            causes,
        });
    }

    pub(super) fn add_pending_causes(&mut self, effect: Key, causes: &[ReactiveNodeId]) {
        if causes.is_empty() {
            return;
        }
        let entry = self.pending_causes.entry(effect).or_default();
        for cause in causes {
            if !entry.contains(cause) {
                entry.push(*cause);
            }
        }
    }

    pub(super) fn take_pending_causes(&mut self, effect: Key) -> Vec<ReactiveNodeId> {
        self.pending_causes.remove(&effect).unwrap_or_default()
    }

    pub(super) fn push_active_causes(&mut self, causes: Vec<ReactiveNodeId>) {
        self.active_causes.push(causes);
    }

    pub(super) fn pop_active_causes(&mut self) {
        self.active_causes.pop();
    }

    pub(super) fn remove_effect(&mut self, effect: Key) {
        self.pending_causes.remove(&effect);
    }

    pub(super) fn clear_pending(&mut self) {
        self.pending_causes.clear();
    }

    fn drain_events(&mut self) -> Vec<TriggerEvent> {
        self.events.drain(..).collect()
    }
}

fn build_graph_snapshot(state: &Runtime) -> GraphSnapshot {
    let scopes = state
        .scopes
        .iter()
        .map(|(key, scope)| ScopeSnapshot {
            id: ReactiveNodeId::scope(key),
            parent: scope.parent.map(ReactiveNodeId::scope),
        })
        .collect();

    let memo_outputs: BTreeMap<Key, Key> = state
        .effects
        .iter()
        .filter_map(|(key, effect)| effect.output.map(|output| (output, key)))
        .collect();

    let fallback_location = Location::caller();

    let signals = state
        .signals
        .iter()
        .filter(|(key, _)| !state.meta.memo_outputs.contains(key))
        .map(|(key, signal)| SignalSnapshot {
            id: ReactiveNodeId::signal(key),
            owner: ReactiveNodeId::scope(signal.owner),
            label: state.meta.signal_labels.get(&key).cloned(),
            location: state
                .meta
                .signal_locations
                .get(key.index)
                .copied()
                .flatten()
                .unwrap_or(fallback_location),
            subscribers: signal
                .subscribers
                .iter()
                .copied()
                .map(ReactiveNodeId::computation)
                .collect(),
            writes: signal.writes,
        })
        .collect();

    let computations = state
        .effects
        .iter()
        .map(|(key, effect)| ComputationSnapshot {
            id: ReactiveNodeId::computation(key),
            owner: ReactiveNodeId::scope(effect.owner),
            kind: if effect.derived {
                ComputationKind::Memo
            } else {
                ComputationKind::Effect
            },
            label: state.meta.effect_labels.get(&key).cloned(),
            location: state
                .meta
                .effect_locations
                .get(key.index)
                .copied()
                .flatten()
                .unwrap_or(fallback_location),
            dependencies: effect
                .dependencies
                .iter()
                .copied()
                .map(|dep| resolve_dependency_id(&memo_outputs, dep))
                .collect(),
            runs: effect.runs,
            failed: effect.failure.is_some(),
        })
        .collect();

    GraphSnapshot {
        scopes,
        signals,
        computations,
    }
}

fn resolve_dependency_id(memo_outputs: &BTreeMap<Key, Key>, signal_key: Key) -> ReactiveNodeId {
    if let Some(&memo_key) = memo_outputs.get(&signal_key) {
        return ReactiveNodeId::computation(memo_key);
    }
    ReactiveNodeId::signal(signal_key)
}

#[cfg(test)]
#[path = "introspect_tests.rs"]
mod tests;
