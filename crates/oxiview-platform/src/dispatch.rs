//! Main-thread event-loop dispatch and its cross-thread sender. Pending operations are
//! detached from the queue before invocation so callbacks can enqueue more work.

use crate::{Error, EventLoopContext};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

type Operation = Box<dyn FnOnce(&mut dyn EventLoopContext) + Send>;

struct Pending {
    open: bool,
    operations: VecDeque<Operation>,
}

/// Submits operations to a platform's main thread from any thread.
#[derive(Clone)]
pub struct EventLoopDispatcher {
    pending: Arc<Mutex<Pending>>,
    notify: Arc<dyn Fn() + Send + Sync>,
}

impl EventLoopDispatcher {
    /// Whether the loop can still accept operations.
    pub fn is_open(&self) -> bool {
        self.pending.lock().unwrap_or_else(|e| e.into_inner()).open
    }

    /// Enqueues an operation and wakes the main event loop. Success means the
    /// operation was queued. Explicit event-loop exit can cancel pending work.
    pub fn dispatch(
        &self,
        operation: impl FnOnce(&mut dyn EventLoopContext) + Send + 'static,
    ) -> Result<(), Error> {
        self.try_dispatch(operation).map_err(|(error, _)| error)
    }

    /// Enqueues an operation, returning ownership of it if submission fails.
    pub fn try_dispatch<F>(&self, operation: F) -> Result<(), (Error, F)>
    where
        F: FnOnce(&mut dyn EventLoopContext) + Send + 'static,
    {
        {
            let Ok(mut pending) = self.pending.lock() else {
                return Err((poisoned(), operation));
            };
            if !pending.open {
                return Err((
                    Error::OperationFailed("event loop exiting".into()),
                    operation,
                ));
            }
            pending.operations.push_back(Box::new(operation));
        }
        (self.notify)();
        Ok(())
    }
}

/// Dispatch queue owned by a platform's main event loop.
pub struct EventLoopQueue(EventLoopDispatcher);

impl EventLoopQueue {
    /// Creates an open queue. The callback wakes the main event loop.
    pub fn new(notify: impl Fn() + Send + Sync + 'static) -> Self {
        Self(EventLoopDispatcher {
            pending: Arc::new(Mutex::new(Pending {
                open: true,
                operations: VecDeque::new(),
            })),
            notify: Arc::new(notify),
        })
    }

    /// Returns a transferable dispatch handle.
    pub fn dispatcher(&self) -> EventLoopDispatcher {
        self.0.clone()
    }

    /// Whether the loop can still accept operations.
    pub fn is_open(&self) -> bool {
        self.0.is_open()
    }

    /// Takes the operations currently queued, in submission order.
    pub fn take_pending(&self) -> VecDeque<Operation> {
        std::mem::take(
            &mut self
                .0
                .pending
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .operations,
        )
    }

    /// Stops accepting work if no newly submitted operations are waiting.
    /// Call only after servicing the current batch and finding all windows closed.
    pub fn close_if_idle(&self) -> bool {
        let mut pending = self.0.pending.lock().unwrap_or_else(|e| e.into_inner());
        if !pending.operations.is_empty() {
            return false;
        }
        pending.open = false;
        true
    }

    /// Stops accepting work and discards operations that are still queued.
    pub fn close(&self) {
        let operations = {
            let mut pending = self.0.pending.lock().unwrap_or_else(|e| e.into_inner());
            pending.open = false;
            std::mem::take(&mut pending.operations)
        };
        drop(operations);
    }
}

impl Drop for EventLoopQueue {
    fn drop(&mut self) {
        self.close();
    }
}

fn poisoned() -> Error {
    Error::OperationFailed("event loop dispatch queue poisoned".into())
}
