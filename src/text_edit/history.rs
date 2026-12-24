use std::collections::VecDeque;

const STEP_LIMIT: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Ends {
    pub(super) anchor: usize,
    pub(super) caret: usize,
}

#[derive(Clone, Debug)]
pub(super) struct Step {
    pub(super) position: usize,
    pub(super) removed: String,
    pub(super) inserted: String,
    pub(super) before: Ends,
    pub(super) after: Ends,
}

#[derive(Clone, Debug, Default)]
pub(super) struct History {
    undo: VecDeque<Step>,
    redo: Vec<Step>,
}

impl History {
    pub(super) fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }

    pub(super) fn record(&mut self, step: Step) {
        self.redo.clear();
        self.undo.push_back(step);
        if self.undo.len() > STEP_LIMIT {
            self.undo.pop_front();
        }
    }

    pub(super) fn undo(&mut self) -> Option<Step> {
        let step = self.undo.pop_back()?;
        self.redo.push(step.clone());
        Some(step)
    }

    pub(super) fn redo(&mut self) -> Option<Step> {
        let step = self.redo.pop()?;
        self.undo.push_back(step.clone());
        Some(step)
    }
}
