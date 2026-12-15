//! Controls scope ownership and disposal on the reactive runtime thread.

use super::{Key, ReactiveNodeId, ResourceState, Runtime, ScopeState, runtime};
use crate::{ReactiveError, Result};
use std::{any::Any, marker::PhantomData, rc::Rc};

/// A non-owning scope context that cannot cross threads.
#[derive(Clone, Copy, Debug)]
pub struct Owner {
    pub(super) runtime: u64,
    pub(super) key: Key,
    pub(super) thread: PhantomData<Rc<()>>,
}
/// An owning scope. Dropping it disposes descendants, effects, and signals.
#[derive(Debug)]
pub struct Scope {
    owner: Owner,
}
impl Scope {
    /// Creates a child of the currently entered scope.
    ///
    /// # Errors
    /// Returns an error if the active owner was disposed, the runtime is unavailable or
    /// borrowed, or runtime identities are exhausted.
    pub fn new() -> Result<Self> {
        let (runtime_id, key) = runtime(|state| {
            state.scopes.get(state.owner)?;
            let key = state.scopes.insert(ScopeState::new(Some(state.owner)));
            state.scopes.get_mut(state.owner)?.children.insert(key);
            Ok((state.id, key))
        })?;
        Ok(Self {
            owner: Owner {
                runtime: runtime_id,
                key,
                thread: PhantomData,
            },
        })
    }
    /// Returns the opaque reactive graph node identity for this scope.
    pub fn id(&self) -> ReactiveNodeId {
        self.owner.id()
    }
    /// Returns a copyable context without extending this scope's lifetime.
    pub fn owner(&self) -> Owner {
        self.owner
    }
    /// Runs construction under this scope's ownership.
    ///
    /// # Errors
    /// Returns an error for a disposed or foreign owner, an unavailable or borrowed runtime, or
    /// a failure from the closure.
    pub fn run<R>(&self, f: impl FnOnce() -> Result<R>) -> Result<R> {
        self.owner.run(f)
    }
    /// Checks whether this scope can change its lifetime parent without mutation.
    ///
    /// # Errors
    /// Returns an error for a disposed, foreign, root, or active scope, a cycle, or an
    /// unavailable or borrowed runtime.
    pub fn can_adopt(&self, new_parent: Owner) -> Result<()> {
        self.owner.can_adopt(new_parent)
    }
    /// Changes this scope's lifetime parent without recreating its resources.
    ///
    /// # Errors
    /// Returns an error for a disposed, foreign, root, or active scope, a cycle, or an
    /// unavailable or borrowed runtime.
    pub fn adopt(&self, new_parent: Owner) -> Result<()> {
        self.owner.adopt(new_parent)
    }
    /// Disposes this scope and descendants; repeated calls succeed.
    ///
    /// # Errors
    /// Returns an error if the runtime is unavailable, already borrowed, or foreign to this
    /// owner.
    pub fn dispose(&self) -> Result<()> {
        let _span = tracing::debug_span!("reactive.scope_dispose").entered();
        let garbage = runtime(|state| {
            self.owner.check_runtime(state)?;
            Ok(state.dispose_scope(self.owner.key))
        })?;
        drop(garbage);
        Ok(())
    }
}
impl Drop for Scope {
    fn drop(&mut self) {
        let _ = self.dispose();
    }
}
pub(super) struct ContextGuard {
    pub(super) entered_owner: bool,
    pub(super) owner: Key,
    pub(super) effect: Option<Key>,
    pub(super) tracking: bool,
}
impl Drop for ContextGuard {
    fn drop(&mut self) {
        let _ = runtime(|state| {
            if self.entered_owner {
                state.active_owners.pop();
            }
            state.owner = self.owner;
            state.current_effect = self.effect;
            state.tracking = self.tracking;
            Ok(())
        });
    }
}
impl Owner {
    /// Returns the opaque reactive graph node identity for this scope owner.
    pub fn id(self) -> ReactiveNodeId {
        ReactiveNodeId::scope(self.key)
    }
    pub(super) fn check_runtime(self, state: &Runtime) -> Result<()> {
        if self.runtime != state.id {
            Err(ReactiveError::ForeignRuntime)
        } else {
            Ok(())
        }
    }
    /// Checks adoption without changing scope ownership or executing callbacks.
    ///
    /// # Errors
    /// Returns an error for a disposed, foreign, root, or active scope, a cycle, or an
    /// unavailable or borrowed runtime.
    pub fn can_adopt(self, new_parent: Owner) -> Result<()> {
        runtime(|state| state.validate_adoption(self, new_parent).map(|_| ()))
    }
    /// Changes this scope's lifetime parent atomically, keeping identities and resources.
    ///
    /// Disposed and foreign owners, cycles, the implicit thread root, and moved
    /// subtrees containing an active callback context are rejected. The target
    /// parent may be active. Re-adopting the current parent is a successful no-op.
    /// External signal dependencies retain their original ownership.
    ///
    /// # Errors
    /// Returns an error for a disposed, foreign, root, or active scope, a cycle, or an
    /// unavailable or borrowed runtime.
    pub fn adopt(self, new_parent: Owner) -> Result<()> {
        runtime(|state| {
            let Some(old_parent) = state.validate_adoption(self, new_parent)? else {
                return Ok(());
            };
            let [old_slot, new_slot, moved_slot] = state
                .scopes
                .slots
                .get_disjoint_mut([old_parent.index, new_parent.key.index, self.key.index])
                .map_err(|_| ReactiveError::ScopeCycle)?;
            let (Some(old), Some(new), Some(moved)) = (
                old_slot.value.as_mut(),
                new_slot.value.as_mut(),
                moved_slot.value.as_mut(),
            ) else {
                return Err(ReactiveError::Disposed);
            };
            old.children.remove(&self.key);
            new.children.insert(self.key);
            moved.parent = Some(new_parent.key);
            Ok(())
        })
    }
    /// Runs construction in this context, rejecting disposed owners.
    ///
    /// # Errors
    /// Returns an error for a disposed or foreign owner, an unavailable or borrowed runtime, or
    /// a failure from the closure.
    pub fn run<R>(&self, f: impl FnOnce() -> Result<R>) -> Result<R> {
        let guard = runtime(|state| {
            self.check_runtime(state)?;
            state.scopes.get(self.key)?;
            let guard = ContextGuard {
                entered_owner: true,
                owner: state.owner,
                effect: state.current_effect,
                tracking: state.tracking,
            };
            state.active_owners.push(self.key);
            state.owner = self.key;
            Ok(guard)
        })?;
        let result = f();
        drop(guard);
        result
    }
}

pub(crate) fn current_owner() -> Result<Owner> {
    runtime(|state| {
        state.scopes.get(state.owner)?;
        Ok(Owner {
            runtime: state.id,
            key: state.owner,
            thread: PhantomData,
        })
    })
}
pub(crate) fn hold_resource(owner: Owner, value: Box<dyn Any>) -> Result<Key> {
    let mut value = Some(value);
    runtime(|state| {
        owner.check_runtime(state)?;
        state.scopes.get(owner.key)?;
        let value = value.take().ok_or(ReactiveError::Disposed)?;
        let key = state.resources.insert(ResourceState {
            owner: owner.key,
            value,
        });
        state.scopes.get_mut(owner.key)?.resources.insert(key);
        Ok(key)
    })
}
pub(crate) fn release_resource(key: Key) -> Result<()> {
    let value = runtime(|state| {
        let Some(resource) = state.resources.remove(key) else {
            return Ok(None);
        };
        if let Ok(scope) = state.scopes.get_mut(resource.owner) {
            scope.resources.remove(&key);
        }
        Ok(Some(resource.value))
    })?;
    drop(value);
    Ok(())
}
