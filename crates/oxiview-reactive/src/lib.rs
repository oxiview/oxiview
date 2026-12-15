//! Thread-local fine-grained signals, derived values, effects, and owning scopes.
//!
//! Handles are cheap copies, but their scope owns the resources. Reads and writes
//! reject stale handles and conflicting borrows. Derived computations settle before
//! observing effects; batches delay observers until their final input values exist.

mod executor;
mod runtime;

pub use executor::{
    BackgroundError, BackgroundPool, BackgroundTask, LocalExecutor, LocalTask, PollReport,
    spawn_background, spawn_local,
};

pub use runtime::{
    ComputationKind, ComputationSnapshot, EffectHandle, GraphSnapshot, Memo, Owner, ReactiveNodeId,
    RuntimeStats, Scope, ScopeSnapshot, Signal, SignalSnapshot, TriggerEvent, TriggerKind, batch,
    effect, flush, graph_snapshot, memo, runtime_stats, set_trigger_trace, signal,
    take_trigger_trace, untrack,
};

/// Maximum callbacks evaluated by one synchronous flush.
pub const EFFECT_BUDGET: usize = 4096;

/// Checked reactive lifetime, borrowing, and evaluation failures.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ReactiveError {
    /// A scope, signal, or effect has been disposed.
    #[error("reactive handle has been disposed")]
    Disposed,
    /// A scope owner belongs to a different thread-local runtime.
    #[error("scope owner belongs to a different reactive runtime")]
    ForeignRuntime,
    /// The thread's implicit root scope cannot be adopted.
    #[error("the reactive root scope cannot be adopted")]
    RootScope,
    /// Adoption would create a scope ownership cycle.
    #[error("scope adoption would create an ownership cycle")]
    ScopeCycle,
    /// A moved scope or descendant is currently executing a callback.
    #[error("an executing scope subtree cannot be adopted")]
    ActiveScope,
    /// A callback attempted to borrow a value incompatibly or reenter bookkeeping.
    #[error("reactive value is already borrowed")]
    BorrowConflict,
    /// A derived computation depends on itself.
    #[error("cyclic reactive computation")]
    Cycle,
    /// Callbacks did not settle within the bounded synchronous budget.
    #[error("reactive effect budget exceeded")]
    UpdateLimit,
    /// A derived value is unavailable before its computation succeeds.
    #[error("derived value has not been initialized")]
    Uninitialized,
    /// Runtime access occurred while thread-local storage was being destroyed.
    #[error("reactive runtime is unavailable")]
    RuntimeUnavailable,
    /// Identity or batching counters cannot advance safely.
    #[error("reactive identity or nesting counter exhausted")]
    Exhausted,
    /// The handle's stored value has an unexpected type.
    #[error("reactive value type mismatch")]
    TypeMismatch,
    /// No local executor is entered on this thread, or it has closed.
    #[error("no active local executor")]
    ExecutorUnavailable,
    /// An executor was polled recursively.
    #[error("local executor is already being polled")]
    ReentrantPoll,
    /// An executor poll budget must be positive.
    #[error("local executor poll budget must be positive")]
    InvalidBudget,
    /// A binding or application computation reported an error.
    #[error("reactive callback failed: {0}")]
    User(String),
}

/// A reactive operation result.
pub type Result<T> = std::result::Result<T, ReactiveError>;
