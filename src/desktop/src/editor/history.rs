//! The editor's undo and redo: each finished edit (a slider drag, a reset, Auto) is one
//! step, kept as the develop settings it replaced.
use std::mem;

use raw_core::types::adjustment::AdjustmentModel;

/// Enough for a long session without keeping every model since the photo opened.
const STEPS: usize = 200;

pub struct History {
    undo: Vec<AdjustmentModel>,
    redo: Vec<AdjustmentModel>,
    committed: AdjustmentModel,
}

impl History {
    pub fn new(model: &AdjustmentModel) -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            committed: model.clone(),
        }
    }

    /// Ends an edit: the settings it replaced become one undo step.
    pub fn commit(&mut self, model: &AdjustmentModel) {
        if *model == self.committed {
            return;
        }
        self.undo
            .push(mem::replace(&mut self.committed, model.clone()));
        if self.undo.len() > STEPS {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Takes settings that came from outside the editor, such as a merged sidecar, as
    /// the current state without making them a step.
    pub fn adopt(&mut self, model: &AdjustmentModel) {
        self.committed = model.clone();
    }

    pub fn undo(&mut self, current: &AdjustmentModel) -> Option<AdjustmentModel> {
        self.commit(current);
        let previous = self.undo.pop()?;
        self.redo
            .push(mem::replace(&mut self.committed, previous.clone()));
        Some(previous)
    }

    pub fn redo(&mut self, current: &AdjustmentModel) -> Option<AdjustmentModel> {
        if *current != self.committed {
            return None;
        }
        let next = self.redo.pop()?;
        self.undo
            .push(mem::replace(&mut self.committed, next.clone()));
        Some(next)
    }

    pub fn can_undo(&self, current: &AdjustmentModel) -> bool {
        !self.undo.is_empty() || *current != self.committed
    }

    pub fn can_redo(&self, current: &AdjustmentModel) -> bool {
        !self.redo.is_empty() && *current == self.committed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exposed(exposure: f32) -> AdjustmentModel {
        AdjustmentModel {
            exposure,
            ..AdjustmentModel::default()
        }
    }

    #[test]
    fn undo_and_redo_walk_the_committed_edits() {
        let mut history = History::new(&exposed(0.0));
        history.commit(&exposed(1.0));
        history.commit(&exposed(2.0));
        assert_eq!(history.undo(&exposed(2.0)), Some(exposed(1.0)));
        assert_eq!(history.undo(&exposed(1.0)), Some(exposed(0.0)));
        assert_eq!(history.undo(&exposed(0.0)), None);
        assert_eq!(history.redo(&exposed(0.0)), Some(exposed(1.0)));
        assert!(history.can_redo(&exposed(1.0)));
        history.commit(&exposed(5.0));
        assert!(!history.can_redo(&exposed(5.0)), "a new edit drops redo");
        assert_eq!(history.undo(&exposed(5.0)), Some(exposed(1.0)));
    }

    #[test]
    fn undo_during_an_edit_first_ends_it() {
        let mut history = History::new(&exposed(0.0));
        assert!(history.can_undo(&exposed(0.5)));
        assert_eq!(history.undo(&exposed(0.5)), Some(exposed(0.0)));
        assert_eq!(history.redo(&exposed(0.0)), Some(exposed(0.5)));
    }

    #[test]
    fn outside_changes_are_not_steps() {
        let mut history = History::new(&exposed(0.0));
        history.adopt(&exposed(3.0));
        assert!(!history.can_undo(&exposed(3.0)));
        history.commit(&exposed(3.0));
        assert_eq!(history.undo(&exposed(3.0)), None);
    }
}
