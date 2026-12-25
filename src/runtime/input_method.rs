use crate::geometry::Rect;
use crate::id::Id;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CompositionTarget {
    pub(crate) field: Id,
    pub(crate) finished_compositions: u64,
    pub(crate) area: Rect,
}

impl CompositionTarget {
    fn continues(&self, other: &CompositionTarget) -> bool {
        (self.field, self.finished_compositions) == (other.field, other.finished_compositions)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum InputMethodStep {
    TurnOff,
    TurnOn,
    Place(Rect),
}

#[derive(Default)]
pub(crate) struct InputMethod {
    applied: Option<(CompositionTarget, f32)>,
}

impl InputMethod {
    pub(crate) fn steps_to(
        &mut self,
        target: Option<CompositionTarget>,
        scale_factor: f32,
    ) -> Vec<InputMethodStep> {
        let next = target.map(|target| (target, scale_factor));
        let previous = std::mem::replace(&mut self.applied, next);
        if previous == next {
            return Vec::new();
        }
        let mut steps = Vec::new();
        let continues = previous
            .zip(target)
            .is_some_and(|((previous, _), target)| previous.continues(&target));
        if previous.is_some() && !continues {
            steps.push(InputMethodStep::TurnOff);
        }
        if let Some(target) = target {
            if !continues {
                steps.push(InputMethodStep::TurnOn);
            }
            steps.push(InputMethodStep::Place(target.area));
        }
        steps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moved_area_or_scale_only_moves_the_candidate_window() {
        use InputMethodStep::*;
        let target = |field: &'static str, finished_compositions, left| CompositionTarget {
            field: Id::new(field),
            finished_compositions,
            area: Rect::new(left, 0.0, 2.0, 20.0),
        };
        let place = |left| Place(Rect::new(left, 0.0, 2.0, 20.0));
        let mut input_method = InputMethod::default();
        for (target, scale_factor, expected) in [
            (None, 1.0, vec![]),
            (Some(target("a", 0, 1.0)), 1.0, vec![TurnOn, place(1.0)]),
            (Some(target("a", 0, 1.0)), 1.0, vec![]),
            (Some(target("a", 0, 5.0)), 1.0, vec![place(5.0)]),
            (Some(target("a", 0, 5.0)), 2.0, vec![place(5.0)]),
            (
                Some(target("a", 1, 5.0)),
                2.0,
                vec![TurnOff, TurnOn, place(5.0)],
            ),
            (
                Some(target("b", 1, 5.0)),
                2.0,
                vec![TurnOff, TurnOn, place(5.0)],
            ),
            (None, 2.0, vec![TurnOff]),
            (None, 1.0, vec![]),
        ] {
            assert_eq!(input_method.steps_to(target, scale_factor), expected);
        }
    }
}
