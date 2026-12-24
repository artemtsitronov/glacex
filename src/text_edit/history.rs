use std::collections::VecDeque;
use std::time::{Duration, Instant};

const STEP_LIMIT: usize = 200;
const GROUP_PAUSE: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EditKind {
    Typing,
    DeletingBackward,
    DeletingForward,
    Separate,
}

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

impl Step {
    fn absorb(&mut self, next: &Step, kind: EditKind) -> bool {
        match kind {
            EditKind::Typing => {
                let starts_word = self.inserted.ends_with(char::is_whitespace)
                    && !next.inserted.starts_with(char::is_whitespace);
                if starts_word || next.position != self.position + self.inserted.len() {
                    return false;
                }
                self.inserted.push_str(&next.inserted);
            }
            EditKind::DeletingBackward => {
                if next.position + next.removed.len() != self.position {
                    return false;
                }
                self.removed.insert_str(0, &next.removed);
                self.position = next.position;
            }
            EditKind::DeletingForward => {
                if next.position != self.position {
                    return false;
                }
                self.removed.push_str(&next.removed);
            }
            EditKind::Separate => return false,
        }
        self.after = next.after;
        true
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Group {
    kind: EditKind,
    edited_at: Option<Instant>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct History {
    undo: VecDeque<Step>,
    redo: Vec<Step>,
    group: Option<Group>,
    now: Option<Instant>,
}

impl History {
    pub(super) fn set_time(&mut self, now: Instant) {
        self.now = Some(now);
    }

    pub(super) fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.group = None;
    }

    pub(super) fn take_group(&mut self) -> Option<Group> {
        self.group.take()
    }

    pub(super) fn resume_group(&mut self, group: Option<Group>) {
        self.group = group;
    }

    pub(super) fn record(&mut self, step: Step, kind: EditKind, group: Option<Group>) {
        self.redo.clear();
        let continues = group.is_some_and(|group| {
            let paused = match (group.edited_at, self.now) {
                (Some(edited_at), Some(now)) => {
                    now.saturating_duration_since(edited_at) >= GROUP_PAUSE
                }
                _ => false,
            };
            group.kind == kind && !paused
        });
        let absorbed = continues
            && self
                .undo
                .back_mut()
                .is_some_and(|last| last.absorb(&step, kind));
        if !absorbed {
            self.undo.push_back(step);
            if self.undo.len() > STEP_LIMIT {
                self.undo.pop_front();
            }
        }
        self.group = Some(Group {
            kind,
            edited_at: self.now,
        });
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
