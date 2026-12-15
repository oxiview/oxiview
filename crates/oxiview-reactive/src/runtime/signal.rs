//! Provides typed, thread-local signals and derived values over the runtime’s generational storage.

use super::{
    Garbage, Key, ReactiveNodeId, SignalState, Value,
    effect::{create_effect, execute},
    runtime,
};
use crate::{EffectHandle, ReactiveError, Result, batch};
use std::{
    borrow::Cow, cell::RefCell, collections::BTreeSet, marker::PhantomData, panic::Location, rc::Rc,
};

/// A copyable, thread-local signal identity. Its scope owns the stored value.
///
/// ```compile_fail
/// fn require_send<T: Send>() {}
/// require_send::<oxiview_reactive::Signal<i32>>();
/// ```
pub struct Signal<T> {
    key: Key,
    thread: PhantomData<Rc<()>>,
    invariant: PhantomData<fn(T) -> T>,
}
impl<T> Copy for Signal<T> {}
impl<T> Clone for Signal<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> std::fmt::Debug for Signal<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Signal")
            .field("identity", &self.key)
            .finish()
    }
}
/// Creates a signal owned by the current scope.
///
/// # Errors
/// Returns an error if the current owner is disposed or the runtime is unavailable, borrowed,
/// or exhausted.
#[track_caller]
pub fn signal<T: 'static>(value: T) -> Result<Signal<T>> {
    create_signal(value, Location::caller())
}

fn create_signal<T: 'static>(value: T, location: &'static Location<'static>) -> Result<Signal<T>> {
    let value: Value = Rc::new(RefCell::new(Box::new(value)));
    let key = runtime(|state| {
        state.scopes.get(state.owner)?;
        let key = state.signals.insert(SignalState {
            owner: state.owner,
            value: Rc::clone(&value),
            subscribers: BTreeSet::new(),
            writes: 0,
        });
        if key.index >= state.meta.signal_locations.len() {
            state.meta.signal_locations.resize(key.index + 1, None);
        }
        if let Some(slot) = state.meta.signal_locations.get_mut(key.index) {
            *slot = Some(location);
        }
        state.scopes.get_mut(state.owner)?.signals.insert(key);
        Ok(key)
    })?;
    Ok(Signal {
        key,
        thread: PhantomData,
        invariant: PhantomData,
    })
}

impl<T> Signal<T> {
    /// Returns the opaque reactive graph node identity for this signal.
    pub fn id(&self) -> ReactiveNodeId {
        ReactiveNodeId::signal(self.key)
    }

    /// Assigns an optional diagnostic label for graph snapshots and trigger traces.
    ///
    /// # Errors
    /// Returns an error if the signal is disposed or the runtime is unavailable or already
    /// borrowed.
    pub fn set_label(&self, label: impl Into<Cow<'static, str>>) -> Result<()> {
        let label = label.into();
        runtime(|state| {
            state.signals.get(self.key)?;
            state.meta.signal_labels.insert(self.key, label);
            Ok(())
        })
    }
}
impl<T: 'static> Signal<T> {
    fn value(&self) -> Result<Value> {
        runtime(|state| Ok(Rc::clone(&state.signals.get(self.key)?.value)))
    }
    /// Reads and tracks this signal while the value is immutably borrowed.
    ///
    /// # Errors
    /// Returns an error for a stale or incompatible handle, a borrow conflict, or an
    /// unavailable runtime.
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> Result<R> {
        let value = self.value()?;
        let borrowed = value
            .try_borrow()
            .map_err(|_| ReactiveError::BorrowConflict)?;
        let typed = borrowed
            .downcast_ref::<T>()
            .ok_or(ReactiveError::TypeMismatch)?;
        runtime(|state| state.track(self.key))?;
        Ok(f(typed))
    }
    /// Clones and tracks the current value.
    ///
    /// # Errors
    /// Returns an error for a stale or incompatible handle, a borrow conflict, or an
    /// unavailable runtime.
    pub fn get(&self) -> Result<T>
    where
        T: Clone,
    {
        self.with(Clone::clone)
    }
    /// Replaces the value and notifies subscribers after releasing its borrow.
    ///
    /// # Errors
    /// Returns an error for a stale or incompatible handle, a borrow conflict, an unavailable
    /// runtime, or failure to settle dependent effects.
    pub fn set(&self, value: T) -> Result<()> {
        batch(|| {
            let cell = self.value()?;
            let old = {
                let mut borrowed = cell
                    .try_borrow_mut()
                    .map_err(|_| ReactiveError::BorrowConflict)?;
                if !borrowed.is::<T>() {
                    return Err(ReactiveError::TypeMismatch);
                }
                std::mem::replace(&mut *borrowed, Box::new(value))
            };
            runtime(|state| state.notify(self.key))?;
            drop(old);
            Ok(())
        })
    }
    /// Replaces a changed value, returning whether subscribers were notified.
    ///
    /// # Errors
    /// Returns an error for a stale or incompatible handle, a borrow conflict, an unavailable
    /// runtime, or failure to settle dependent effects.
    pub fn set_if_changed(&self, value: T) -> Result<bool>
    where
        T: PartialEq,
    {
        batch(|| {
            let cell = self.value()?;
            let old = {
                let mut borrowed = cell
                    .try_borrow_mut()
                    .map_err(|_| ReactiveError::BorrowConflict)?;
                let old = borrowed
                    .downcast_ref::<T>()
                    .ok_or(ReactiveError::TypeMismatch)?;
                if old == &value {
                    return Ok(false);
                }
                std::mem::replace(&mut *borrowed, Box::new(value))
            };
            runtime(|state| state.notify(self.key))?;
            drop(old);
            Ok(true)
        })
    }
    /// Mutates a value, batching nested writes and notifying after the borrow ends.
    ///
    /// # Errors
    /// Returns an error for a stale or incompatible handle, a borrow conflict, an unavailable
    /// runtime, or failure to settle dependent effects.
    pub fn update<R>(&self, f: impl FnOnce(&mut T) -> R) -> Result<R> {
        batch(|| {
            let cell = self.value()?;
            let result = {
                let mut borrowed = cell
                    .try_borrow_mut()
                    .map_err(|_| ReactiveError::BorrowConflict)?;
                let typed = borrowed
                    .downcast_mut::<T>()
                    .ok_or(ReactiveError::TypeMismatch)?;
                f(typed)
            };
            runtime(|state| state.notify(self.key))?;
            Ok(result)
        })
    }
    /// Releases this signal early without changing the ownership of other signals.
    ///
    /// # Errors
    /// Returns an error if the owning runtime is unavailable or already borrowed.
    pub fn dispose(&self) -> Result<()> {
        let garbage = runtime(|state| {
            state.signals.get(self.key)?;
            let mut garbage = Garbage::default();
            state.remove_signal(self.key, &mut garbage);
            Ok(garbage)
        })?;
        drop(garbage);
        Ok(())
    }
}

/// A lazily readable derived value whose updates settle before observing effects.
pub struct Memo<T> {
    value: Signal<Option<T>>,
    effect: EffectHandle,
}
impl<T> Copy for Memo<T> {}
impl<T> Clone for Memo<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> std::fmt::Debug for Memo<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Memo")
            .field("effect", &self.effect)
            .finish()
    }
}
/// Creates a cached derived computation with equality-based change suppression.
///
/// # Errors
/// Returns an error for an invalid scope or runtime or a failed initial computation.
#[track_caller]
pub fn memo<T: Clone + PartialEq + 'static>(
    mut compute: impl FnMut() -> Result<T> + 'static,
) -> Result<Memo<T>> {
    let location = Location::caller();
    let value = create_signal(None, location)?;
    let effect = match create_effect(
        move || {
            value.set_if_changed(Some(compute()?))?;
            Ok(())
        },
        Some(value.key),
        location,
    ) {
        Ok(effect) => effect,
        Err(error) => {
            let _ = value.dispose();
            return Err(error);
        }
    };
    Ok(Memo { value, effect })
}

impl<T> Memo<T> {
    /// Returns the opaque reactive graph node identity for this memo.
    pub fn id(&self) -> ReactiveNodeId {
        self.effect.id()
    }

    /// Assigns an optional diagnostic label for graph snapshots and trigger traces.
    ///
    /// # Errors
    /// Returns an error if the memo is disposed or the runtime is unavailable or already
    /// borrowed.
    pub fn set_label(&self, label: impl Into<Cow<'static, str>>) -> Result<()> {
        self.effect.set_label(label)
    }
}
impl<T: Clone + PartialEq + 'static> Memo<T> {
    /// Reads the current derived value, recomputing dirty dependencies on demand.
    ///
    /// # Errors
    /// Returns an error if the memo is disposed or uninitialized, its computation fails, or the
    /// runtime cannot be borrowed.
    pub fn get(&self) -> Result<T> {
        let (queued, running, failure) = runtime(|state| {
            let effect = state.effects.get(self.effect.key)?;
            Ok((effect.queued, effect.running, effect.failure.clone()))
        })?;
        if running {
            return Err(ReactiveError::Cycle);
        }
        if let Some(error) = failure {
            runtime(|state| state.track(self.value.key))?;
            return Err(error);
        }
        if queued && let Err(error) = execute(self.effect.key) {
            runtime(|state| state.track(self.value.key))?;
            return Err(error);
        }
        self.value.get()?.ok_or(ReactiveError::Uninitialized)
    }
}
