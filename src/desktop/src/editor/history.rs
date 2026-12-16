//! The editor's undo and redo: each finished edit (a slider drag, a reset, Auto) is one
//! step, kept as the whole sidecar document it replaced, so a step also brings back XML
//! the panel has no slider for, such as an imported tone curve that Reset All removed.
use std::{iter, mem};

use maple_sidecar::{Merged, SidecarDocument};

/// Enough for a long session without keeping every document since the photo opened.
const STEPS: usize = 200;

pub struct History {
    undo: Vec<SidecarDocument>,
    redo: Vec<SidecarDocument>,
    committed: SidecarDocument,
}

impl History {
    pub fn new(document: &SidecarDocument) -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            committed: document.clone(),
        }
    }

    /// Ends an edit: the document it replaced becomes one undo step.
    pub fn commit(&mut self, document: &SidecarDocument) {
        if document.same_develop(&self.committed) {
            return;
        }
        self.undo
            .push(mem::replace(&mut self.committed, document.clone()));
        if self.undo.len() > STEPS {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Takes a document that came from outside the editor, such as a merged sidecar,
    /// as the current state without making it a step.
    pub fn adopt(&mut self, document: &SidecarDocument) {
        self.committed = document.clone();
    }

    /// Carries every step through a save that merged an outside change, so undoing an
    /// edit of this editor's never reverts that change (#5887). A step the merge
    /// rejects keeps its own lineage, which still never reverts it.
    pub fn rebase(&mut self, merged: &Merged) {
        let steps = self.undo.iter_mut().chain(self.redo.iter_mut());
        for step in steps.chain(iter::once(&mut self.committed)) {
            if let Ok(rebased) = merged.rebase(step) {
                *step = rebased;
            }
        }
    }

    /// The step before `current`, carrying `current`'s culling: a step restores the
    /// develop edit, never a rating or flag changed since.
    pub fn undo(&mut self, current: &SidecarDocument) -> Option<SidecarDocument> {
        self.commit(current);
        let previous = self.undo.pop()?;
        self.redo
            .push(mem::replace(&mut self.committed, previous.clone()));
        Some(with_culling(previous, current))
    }

    pub fn redo(&mut self, current: &SidecarDocument) -> Option<SidecarDocument> {
        if !current.same_develop(&self.committed) {
            return None;
        }
        let next = self.redo.pop()?;
        self.undo
            .push(mem::replace(&mut self.committed, next.clone()));
        Some(with_culling(next, current))
    }

    pub fn can_undo(&self, current: &SidecarDocument) -> bool {
        !self.undo.is_empty() || !current.same_develop(&self.committed)
    }

    pub fn can_redo(&self, current: &SidecarDocument) -> bool {
        !self.redo.is_empty() && current.same_develop(&self.committed)
    }
}

fn with_culling(mut step: SidecarDocument, current: &SidecarDocument) -> SidecarDocument {
    step.culling = current.culling.clone();
    step
}

#[cfg(test)]
#[path = "history_tests.rs"]
mod tests;
