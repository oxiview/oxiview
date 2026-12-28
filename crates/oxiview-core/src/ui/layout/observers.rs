//! Window-thread notifications after base and overlay geometry have both been committed.

use crate::ui::{NodeId, UiError, UiTree, View};
use oxiview_base::Rect;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

type Listener = dyn FnMut(&mut UiTree, NodeId, Rect) -> Result<(), UiError>;

pub(in crate::ui) struct LayoutObserver {
    id: NodeId,
    previous: Cell<Option<Rect>>,
    callback: RefCell<Box<Listener>>,
}

impl View {
    /// Invokes a window-thread callback after initial visible layout and whenever
    /// this node's logical window border box changes, before scrolling and composition.
    /// Hidden nodes resume notifications on their first visible layout.
    ///
    /// Use the supplied bounds to update dependent content or child geometry.
    /// Do not recursively invoke layout or paint. Layout feedback must converge
    /// within the bounded layout passes or layout returns [`UiError::BudgetExceeded`].
    pub fn on_layout_change(
        self,
        callback: impl FnMut(&mut UiTree, NodeId, Rect) -> Result<(), UiError> + 'static,
    ) -> Self {
        self.on_setup(move |tree, id| {
            tree.spatial
                .layout_observers
                .entry(id.slot)
                .or_default()
                .push(Rc::new(LayoutObserver {
                    id,
                    previous: Cell::new(None),
                    callback: RefCell::new(Box::new(callback)),
                }));
            Ok(())
        })
    }
}

impl UiTree {
    pub(super) fn notify_layout_observers(&mut self) -> Result<(), UiError> {
        let mut changed = Vec::new();
        for observers in self.spatial.layout_observers.values() {
            for observer in observers {
                let id = observer.id;
                if self.suppressed(id)? {
                    observer.previous.set(None);
                    continue;
                }
                let bounds = self.layout_bounds(id)?;
                if observer.previous.get() != Some(bounds) {
                    changed.push((Rc::clone(observer), bounds));
                }
            }
        }
        for (observer, bounds) in changed {
            let id = observer.id;
            if !self.contains(id) || self.suppressed(id)? {
                continue;
            }
            let mut callback = observer
                .callback
                .try_borrow_mut()
                .map_err(|_| UiError::HandlerBusy)?;
            observer.previous.set(Some(bounds));
            if let Err(error) = callback(self, id, bounds) {
                observer.previous.set(None);
                self.spatial.layout_dirty = true;
                return Err(error);
            }
        }
        Ok(())
    }
}
