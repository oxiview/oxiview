//! Schedules effects and settles writes on the reactive runtime thread.

use super::{
    Callback, EffectState, Garbage, Key, MAX_EFFECT_DEPTH, ReactiveNodeId, TriggerKind, runtime,
    scope::ContextGuard,
};
use crate::{EFFECT_BUDGET, ReactiveError, Result};
use std::{
    borrow::Cow, cell::RefCell, collections::BTreeSet, marker::PhantomData, panic::Location, rc::Rc,
};

/// A non-owning effect identity; dropping this handle does not stop the effect.
#[derive(Clone, Copy, Debug)]
pub struct EffectHandle {
    pub(super) key: Key,
    thread: PhantomData<Rc<()>>,
}
impl EffectHandle {
    /// Returns the opaque reactive graph node identity for this effect.
    pub fn id(&self) -> ReactiveNodeId {
        ReactiveNodeId::computation(self.key)
    }

    /// Assigns an optional diagnostic label for graph snapshots and trigger traces.
    ///
    /// # Errors
    /// Returns an error if the effect is disposed or the runtime is unavailable or already
    /// borrowed.
    pub fn set_label(&self, label: impl Into<Cow<'static, str>>) -> Result<()> {
        let label = label.into();
        runtime(|state| {
            state.effects.get(self.key)?;
            state.meta.effect_labels.insert(self.key, label);
            Ok(())
        })
    }

    /// Stops this effect and releases its subscriptions and callback.
    ///
    /// # Errors
    /// Returns an error if the owning runtime is unavailable or already borrowed.
    pub fn dispose(&self) -> Result<()> {
        let garbage = runtime(|state| {
            let mut garbage = Garbage::default();
            state.remove_effect(self.key, &mut garbage);
            Ok(garbage)
        })?;
        drop(garbage);
        Ok(())
    }
}
/// Creates a scope-owned observing effect and runs it after the current batch.
///
/// # Errors
/// Returns an error if the current owner is disposed, the runtime is unavailable or borrowed,
/// or initial evaluation fails.
#[track_caller]
pub fn effect(f: impl FnMut() -> Result<()> + 'static) -> Result<EffectHandle> {
    create_effect(f, None, Location::caller())
}
pub(super) fn create_effect(
    f: impl FnMut() -> Result<()> + 'static,
    output: Option<Key>,
    location: &'static Location<'static>,
) -> Result<EffectHandle> {
    let callback: Callback = Rc::new(RefCell::new(Box::new(f)));
    let key = runtime(|state| {
        state.scopes.get(state.owner)?;
        let key = state.effects.insert(EffectState {
            owner: state.owner,
            callback: Rc::clone(&callback),
            dependencies: BTreeSet::new(),
            derived: output.is_some(),
            output,
            queued: false,
            running: false,
            failure: None,
            runs: 0,
        });
        if key.index >= state.meta.effect_locations.len() {
            state.meta.effect_locations.resize(key.index + 1, None);
        }
        if let Some(slot) = state.meta.effect_locations.get_mut(key.index) {
            *slot = Some(location);
        }
        if let Some(output_key) = output {
            state.meta.memo_outputs.insert(output_key);
        }
        state.scopes.get_mut(state.owner)?.effects.insert(key);
        state.schedule(key);
        Ok(key)
    })?;
    let handle = EffectHandle {
        key,
        thread: PhantomData,
    };
    if let Err(error) = flush() {
        let _ = handle.dispose();
        return Err(error);
    }
    Ok(handle)
}
struct BatchGuard {
    active: bool,
}
impl BatchGuard {
    fn enter() -> Result<Self> {
        runtime(|state| {
            state.batch_depth = state
                .batch_depth
                .checked_add(1)
                .ok_or(ReactiveError::Exhausted)?;
            Ok(())
        })?;
        Ok(Self { active: true })
    }
    fn finish(mut self) -> Result<()> {
        runtime(|state| {
            state.batch_depth = state.batch_depth.saturating_sub(1);
            Ok(())
        })?;
        self.active = false;
        flush()
    }
}
impl Drop for BatchGuard {
    fn drop(&mut self) {
        if self.active {
            let _ = runtime(|state| {
                state.batch_depth = state.batch_depth.saturating_sub(1);
                Ok(())
            });
        }
    }
}
/// Groups writes so observers see the final values and run at most once if settled.
///
/// # Errors
/// Returns an error if batching cannot start, the closure fails, or queued effects fail to
/// settle.
pub fn batch<R>(f: impl FnOnce() -> Result<R>) -> Result<R> {
    let guard = BatchGuard::enter()?;
    let result = f();
    let settled = guard.finish();
    match result {
        Ok(value) => {
            settled?;
            Ok(value)
        }
        Err(error) => Err(error),
    }
}
/// Reads without subscribing the currently executing effect.
///
/// # Errors
/// Returns an error if the runtime is unavailable or borrowed, or the closure fails.
pub fn untrack<R>(f: impl FnOnce() -> Result<R>) -> Result<R> {
    let guard = runtime(|state| {
        let guard = ContextGuard {
            entered_owner: false,
            owner: state.owner,
            effect: state.current_effect,
            tracking: state.tracking,
        };
        state.tracking = false;
        Ok(guard)
    })?;
    let result = f();
    drop(guard);
    result
}
struct ProcessingGuard;
impl Drop for ProcessingGuard {
    fn drop(&mut self) {
        let _ = runtime(|state| {
            state.processing = false;
            Ok(())
        });
    }
}
struct EffectGuard {
    _context: ContextGuard,
    key: Key,
    pushed_trace_causes: bool,
}
impl Drop for EffectGuard {
    fn drop(&mut self) {
        let _ = runtime(|state| {
            state.effect_depth = state.effect_depth.saturating_sub(1);
            if self.pushed_trace_causes
                && let Some(trace) = &mut state.trigger_trace
            {
                trace.pop_active_causes();
            }
            if let Ok(effect) = state.effects.get_mut(self.key) {
                effect.running = false;
            }
            Ok(())
        });
    }
}
pub(super) fn execute(key: Key) -> Result<()> {
    let (callback, guard) = runtime(|state| {
        let effect = state.effects.get(key)?;
        if effect.running {
            return Err(ReactiveError::Cycle);
        }
        if !state.processing && state.effect_depth == 0 {
            state.evaluations = 0;
        }
        if state.effect_depth >= MAX_EFFECT_DEPTH || state.evaluations >= EFFECT_BUDGET {
            let effect = state.effects.get_mut(key)?;
            effect.queued = false;
            effect.failure = Some(ReactiveError::UpdateLimit);
            state.queue.retain(|queued| *queued != key);
            return Err(ReactiveError::UpdateLimit);
        }
        let effect = state.effects.get(key)?;
        let owner = effect.owner;
        let callback = Rc::clone(&effect.callback);
        let deps = effect.dependencies.clone();
        state.scopes.get(owner)?;
        for dep in deps {
            if let Ok(signal) = state.signals.get_mut(dep) {
                signal.subscribers.remove(&key);
            }
        }
        let derived = {
            let effect = state.effects.get_mut(key)?;
            effect.dependencies.clear();
            effect.running = true;
            effect.queued = false;
            effect.runs = effect.runs.saturating_add(1);
            effect.derived
        };
        let pushed_trace_causes = if state.trigger_trace.is_none() {
            false
        } else {
            record_effect_run(state, key, derived)
        };
        state.queue.retain(|queued| *queued != key);
        let context = ContextGuard {
            entered_owner: true,
            owner: state.owner,
            effect: state.current_effect,
            tracking: state.tracking,
        };
        state.active_owners.push(owner);
        state.owner = owner;
        state.current_effect = Some(key);
        state.tracking = true;
        state.effect_depth += 1;
        state.evaluations += 1;
        Ok((
            callback,
            EffectGuard {
                _context: context,
                key,
                pushed_trace_causes,
            },
        ))
    })?;
    let result = callback
        .try_borrow_mut()
        .map_err(|_| ReactiveError::BorrowConflict)?
        .as_mut()();
    drop(guard);
    runtime(|state| {
        if let Ok(effect) = state.effects.get_mut(key) {
            effect.failure = result.as_ref().err().cloned();
        }
        Ok(())
    })?;
    result
}
/// Settles pending derived values and effects without polling or timers.
///
/// # Errors
/// Returns an error if the runtime is unavailable or borrowed, an effect fails or cycles, or
/// evaluation exhausts the synchronous budget.
pub fn flush() -> Result<()> {
    let should_run = runtime(|state| {
        if state.processing || state.batch_depth > 0 || state.effect_depth > 0 {
            return Ok(false);
        }
        state.processing = true;
        state.evaluations = 0;
        Ok(true)
    })?;
    if !should_run {
        return Ok(());
    }
    let _span = tracing::debug_span!("reactive.flush").entered();
    let _guard = ProcessingGuard;
    for _ in 0..EFFECT_BUDGET {
        let next = runtime(|state| {
            state.queue.retain(|key| state.effects.get(*key).is_ok());
            let position = state
                .queue
                .iter()
                .position(|key| state.effects.get(*key).is_ok_and(|effect| effect.derived));
            Ok(if let Some(position) = position {
                state.queue.remove(position)
            } else {
                state.queue.pop_front()
            })
        })?;
        let Some(key) = next else {
            return Ok(());
        };
        if let Err(error) = execute(key) {
            runtime(|state| {
                state.clear_queue(&error);
                Ok(())
            })?;
            return Err(error);
        }
    }
    let pending = runtime(|state| {
        let pending = !state.queue.is_empty();
        state.clear_queue(&ReactiveError::UpdateLimit);
        Ok(pending)
    })?;
    if pending {
        Err(ReactiveError::UpdateLimit)
    } else {
        Ok(())
    }
}

#[cold]
#[inline(never)]
fn record_effect_run(state: &mut super::Runtime, key: Key, derived: bool) -> bool {
    let Some(trace) = &mut state.trigger_trace else {
        return false;
    };
    let causes = trace.take_pending_causes(key);
    let kind = if derived {
        TriggerKind::MemoRun
    } else {
        TriggerKind::EffectRun
    };
    let label = state.meta.effect_labels.get(&key).cloned();
    trace.record(
        kind,
        ReactiveNodeId::computation(key),
        label,
        causes.clone(),
    );
    trace.push_active_causes(causes);
    true
}
