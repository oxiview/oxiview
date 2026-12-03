//! Bounded document history shared by editor controls and application commands.
use super::GraphDocument;
use oxiview_reactive::{ReactiveError, Signal, batch, signal};
use std::{cell::RefCell, collections::VecDeque, rc::Rc};

#[derive(Default, Debug)]
struct Stacks {
    undo: VecDeque<GraphDocument>,
    redo: Vec<GraphDocument>,
}
/// Shared undo/redo controller. Each committed document is one editing gesture.
#[derive(Clone, Debug)]
pub struct GraphHistory {
    doc: Signal<GraphDocument>,
    undo: Signal<bool>,
    redo: Signal<bool>,
    stacks: Rc<RefCell<Stacks>>,
}
impl GraphHistory {
    /// Starts a history in the current reactive scope.
    /// # Errors
    /// Returns an error if reactive state cannot be allocated.
    pub fn new(initial: GraphDocument) -> Result<Self, ReactiveError> {
        Self::from_signal(signal(initial)?)
    }
    /// Attaches a fresh history to an application-owned document signal.
    /// # Errors
    /// Returns an error if reactive state cannot be allocated.
    pub fn from_signal(doc: Signal<GraphDocument>) -> Result<Self, ReactiveError> {
        Ok(Self {
            doc,
            undo: signal(false)?,
            redo: signal(false)?,
            stacks: Default::default(),
        })
    }
    /// Observable current document.
    pub fn document(&self) -> Signal<GraphDocument> {
        self.doc
    }
    /// Observable undo availability.
    pub fn can_undo(&self) -> Signal<bool> {
        self.undo
    }
    /// Observable redo availability.
    pub fn can_redo(&self) -> Signal<bool> {
        self.redo
    }
    /// Records a changed document and discards the redo branch.
    pub fn commit(&self, next: GraphDocument) {
        let _ = self.edit(
            |_, current| (current != &next).then_some(next),
            |s, current| {
                if s.undo.len() == 64 {
                    s.undo.pop_front();
                }
                s.undo.push_back(current);
                s.redo.clear();
            },
        );
    }
    /// Restores the most recent previous document.
    pub fn undo(&self) -> bool {
        self.edit(
            |s, _| s.undo.back().cloned(),
            |s, current| {
                s.undo.pop_back();
                s.redo.push(current);
            },
        )
    }
    /// Reapplies a previously undone edit.
    pub fn redo(&self) -> bool {
        self.edit(
            |s, _| s.redo.last().cloned(),
            |s, current| {
                s.redo.pop();
                s.undo.push_back(current);
            },
        )
    }
    fn edit(
        &self,
        candidate: impl FnOnce(&Stacks, &GraphDocument) -> Option<GraphDocument>,
        record: impl FnOnce(&mut Stacks, GraphDocument),
    ) -> bool {
        batch(|| {
            let mut stacks = self
                .stacks
                .try_borrow_mut()
                .map_err(|_| ReactiveError::BorrowConflict)?;
            let current = self.doc.get()?;
            let Some(next) = candidate(&stacks, &current) else {
                return Ok(false);
            };
            self.doc.set(next)?;
            record(&mut stacks, current);
            let availability = (!stacks.undo.is_empty(), !stacks.redo.is_empty());
            drop(stacks);
            self.undo.set_if_changed(availability.0)?;
            self.redo.set_if_changed(availability.1)?;
            Ok(true)
        })
        .unwrap_or(false)
    }
}
