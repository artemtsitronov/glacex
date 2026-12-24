use crate::geometry::{Constraints, Point, Rect, Size};
use crate::id::Id;
use std::ops::Range;

use crate::layout::{
    Align, Edges, FlexItem, Justify, LayoutProps, Length, align, break_lines, distribute, justify,
};
use crate::theme::Metrics;
use crate::widget::placement::{constraints_inside, measure_child, rect_in_slot, size_around};
use crate::widget::{LayoutContext, Widget};

pub(crate) struct Flex {
    pub(crate) axis: Axis,
    pub(crate) gap: f32,
    pub(crate) align: Align,
    pub(crate) justify: Justify,
    pub(crate) wrap: bool,
}

impl Flex {
    pub(crate) fn new(axis: Axis) -> Flex {
        Flex {
            axis,
            gap: Metrics::default().space_2,
            align: Align::default(),
            justify: Justify::default(),
            wrap: false,
        }
    }

    fn spacing(&self) -> f32 {
        self.gap.max(0.0)
    }

    fn lines(&self, sizes: &[Size], available_main: f32) -> Vec<Range<usize>> {
        if !self.wrap || available_main.is_infinite() {
            return std::iter::once(0..sizes.len()).collect();
        }
        let mains: Vec<f32> = sizes.iter().map(|size| self.axis.main(*size)).collect();
        break_lines(&mains, available_main, self.spacing())
    }

    fn line_main(&self, sizes: &[Size]) -> f32 {
        let gaps = sizes.len().saturating_sub(1) as f32 * self.spacing();
        sizes.iter().map(|size| self.axis.main(*size)).sum::<f32>() + gaps
    }

    fn line_cross(&self, sizes: &[Size]) -> f32 {
        sizes
            .iter()
            .map(|size| self.axis.cross(*size))
            .fold(0.0, f32::max)
    }
}

#[derive(Clone, Copy)]
struct ChildSlot {
    slot: usize,
    item: Option<usize>,
}

#[derive(Default)]
pub(crate) struct ChildSlots {
    slots: Vec<ChildSlot>,
    next_slot: usize,
}

impl ChildSlots {
    pub(crate) fn push_child(&mut self) {
        self.slots.push(ChildSlot {
            slot: self.next_slot,
            item: None,
        });
        self.next_slot += 1;
    }

    pub(crate) fn push_list(&mut self, count: usize) {
        let slot = self.next_slot;
        self.slots.extend((0..count).map(|item| ChildSlot {
            slot,
            item: Some(item),
        }));
        self.next_slot += 1;
    }

    pub(crate) fn child_id(&self, id: Id, index: usize) -> Id {
        match self.slots.get(index) {
            Some(ChildSlot {
                slot,
                item: Some(item),
            }) => id.child(*slot).child(*item),
            Some(ChildSlot { slot, item: None }) => id.child(*slot),
            None => id.child(index),
        }
    }
}

pub(crate) fn measure_flex(
    flex: &Flex,
    padding: Edges,
    children: &[Box<dyn Widget>],
    context: &mut LayoutContext,
    constraints: Constraints,
) -> Size {
    let content = constraints_inside(constraints, padding);
    let child_constraints =
        Constraints::loose(flex.axis.size(f32::INFINITY, flex.axis.cross(content.max)));
    let sizes: Vec<Size> = present(children)
        .into_iter()
        .map(|child| measure_child(child, context, child_constraints))
        .collect();

    let lines = flex.lines(&sizes, flex.axis.main(content.max));
    let main = lines
        .iter()
        .map(|line| flex.line_main(&sizes[line.clone()]))
        .fold(0.0, f32::max);
    let line_gaps = lines.len().saturating_sub(1) as f32 * flex.spacing();
    let cross = lines
        .iter()
        .map(|line| flex.line_cross(&sizes[line.clone()]))
        .sum::<f32>()
        + line_gaps;

    constraints.constrain(size_around(flex.axis.size(main, cross), padding))
}

pub(crate) fn arrange_flex(
    flex: &Flex,
    padding: Edges,
    children: &[Box<dyn Widget>],
    context: &mut LayoutContext,
    rect: Rect,
) -> Vec<Rect> {
    let content = rect.inset(padding);
    let child_constraints = Constraints::loose(content.size);
    let present = present(children);
    let outer: Vec<Size> = present
        .iter()
        .map(|child| measure_child(*child, context, child_constraints))
        .collect();

    let main_available = flex.axis.main(content.size);
    let lines = flex.lines(&outer, main_available);
    let single_line = lines.len() == 1 && !flex.wrap;

    let mut rects = Vec::with_capacity(present.len());
    let mut line_offset = 0.0;
    for line in lines {
        let line_children = &present[line.clone()];
        let line_sizes = &outer[line];
        let cross_available = if single_line {
            flex.axis.cross(content.size)
        } else {
            flex.line_cross(line_sizes)
        };

        let items: Vec<FlexItem> = line_children
            .iter()
            .zip(line_sizes)
            .map(|(child, size)| FlexItem {
                size: flex.axis.main(*size),
                flex: flex.axis.share(&child.layout_props()),
            })
            .collect();
        let mains = distribute(&items, main_available, flex.spacing());
        let offsets = justify(&mains, main_available, flex.spacing(), flex.justify);

        for ((child, size), (&main, &offset)) in line_children
            .iter()
            .zip(line_sizes)
            .zip(mains.iter().zip(&offsets))
        {
            let (cross_offset, cross) = align(flex.axis.cross(*size), cross_available, flex.align);
            let position = flex.axis.point(offset, line_offset + cross_offset);
            let slot = Rect {
                origin: Point {
                    x: content.origin.x + position.x,
                    y: content.origin.y + position.y,
                },
                size: flex.axis.size(main, cross),
            };
            rects.push(rect_in_slot(*child, slot));
        }
        line_offset += cross_available + flex.spacing();
    }
    let mut present_rects = rects.into_iter();
    children
        .iter()
        .map(|child| {
            if child.is_absent() {
                Rect {
                    origin: content.origin,
                    size: Size::default(),
                }
            } else {
                present_rects.next().unwrap_or_default()
            }
        })
        .collect()
}

fn present(children: &[Box<dyn Widget>]) -> Vec<&dyn Widget> {
    let mut present = Vec::with_capacity(children.len());
    present.extend(
        children
            .iter()
            .map(|child| child.as_ref())
            .filter(|child| !child.is_absent()),
    );
    present
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Axis {
    Horizontal,
    Vertical,
}

impl Axis {
    pub(crate) fn main(self, size: Size) -> f32 {
        match self {
            Axis::Horizontal => size.width,
            Axis::Vertical => size.height,
        }
    }

    pub(crate) fn cross(self, size: Size) -> f32 {
        match self {
            Axis::Horizontal => size.height,
            Axis::Vertical => size.width,
        }
    }

    pub(crate) fn along(self, point: Point) -> f32 {
        match self {
            Axis::Horizontal => point.x,
            Axis::Vertical => point.y,
        }
    }

    pub(crate) fn size(self, main: f32, cross: f32) -> Size {
        match self {
            Axis::Horizontal => Size {
                width: main,
                height: cross,
            },
            Axis::Vertical => Size {
                width: cross,
                height: main,
            },
        }
    }

    pub(crate) fn point(self, main: f32, cross: f32) -> Point {
        match self {
            Axis::Horizontal => Point { x: main, y: cross },
            Axis::Vertical => Point { x: cross, y: main },
        }
    }

    fn main_length(self, layout: &LayoutProps) -> Length {
        match self {
            Axis::Horizontal => layout.width,
            Axis::Vertical => layout.height,
        }
    }

    fn share(self, layout: &LayoutProps) -> f32 {
        if layout.flex > 0.0 {
            layout.flex
        } else if self.main_length(layout) == Length::Fill {
            1.0
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Theme;
    use crate::test_util::Fixed;
    use crate::test_util::{FakeText, fixed, rect};

    struct Spec {
        flex: Flex,
        padding: Edges,
    }

    fn column(gap: f32, align: Align, padding: Edges) -> Spec {
        Spec {
            flex: Flex {
                axis: Axis::Vertical,
                gap,
                align,
                justify: Justify::Start,
                wrap: false,
            },
            padding,
        }
    }

    fn arrange(spec: &Spec, children: Vec<Box<dyn Widget>>, rect: Rect) -> Vec<Rect> {
        arrange_flex(
            &spec.flex,
            spec.padding,
            &children,
            &mut LayoutContext::new(&mut FakeText::new(), Theme::default()),
            rect,
        )
    }

    fn measure(spec: &Spec, children: Vec<Box<dyn Widget>>, constraints: Constraints) -> Size {
        measure_flex(
            &spec.flex,
            spec.padding,
            &children,
            &mut LayoutContext::new(&mut FakeText::new(), Theme::default()),
            constraints,
        )
    }

    fn edges(top: f32, right: f32, bottom: f32, left: f32) -> Edges {
        Edges {
            top,
            right,
            bottom,
            left,
        }
    }

    #[test]
    fn padding_grows_the_container_and_insets_the_children() {
        let spec = column(0.0, Align::Start, edges(1.0, 2.0, 3.0, 4.0));
        let size = measure(
            &spec,
            vec![Box::new(fixed(40.0, 20.0))],
            Constraints::loose(Size {
                width: 500.0,
                height: 500.0,
            }),
        );
        assert_eq!(
            size,
            Size {
                width: 46.0,
                height: 24.0
            }
        );

        let rects = arrange(
            &spec,
            vec![Box::new(fixed(40.0, 20.0))],
            rect(0.0, 0.0, 100.0, 100.0),
        );
        assert_eq!(rects, vec![rect(4.0, 1.0, 40.0, 20.0)]);
    }

    #[test]
    fn a_child_margin_takes_space_and_sits_outside_its_rect() {
        let spec = column(10.0, Align::Start, Edges::default());
        let rects = arrange(
            &spec,
            vec![
                Box::new(fixed(40.0, 20.0).margin(5)),
                Box::new(fixed(40.0, 20.0)),
            ],
            rect(0.0, 0.0, 100.0, 200.0),
        );
        assert_eq!(
            rects,
            vec![rect(5.0, 5.0, 40.0, 20.0), rect(0.0, 40.0, 40.0, 20.0)]
        );
    }

    #[test]
    fn fill_on_the_main_axis_shares_the_leftover_like_flex_one() {
        let spec = column(10.0, Align::Start, Edges::default());
        let rects = arrange(
            &spec,
            vec![
                Box::new(fixed(30.0, 20.0)),
                Box::new(fixed(30.0, 5.0).height(Length::FILL)),
                Box::new(fixed(30.0, 0.0).flex(3.0)),
            ],
            rect(0.0, 0.0, 100.0, 200.0),
        );
        assert_eq!(
            rects,
            vec![
                rect(0.0, 0.0, 30.0, 20.0),
                rect(0.0, 30.0, 30.0, 40.0),
                rect(0.0, 80.0, 30.0, 120.0),
            ]
        );
    }

    #[test]
    fn fill_on_the_cross_axis_stretches() {
        let spec = column(0.0, Align::Center, Edges::default());
        let rects = arrange(
            &spec,
            vec![Box::new(fixed(30.0, 20.0).width(Length::FILL))],
            rect(0.0, 0.0, 100.0, 200.0),
        );
        assert_eq!(rects, vec![rect(0.0, 0.0, 100.0, 20.0)]);
    }

    #[test]
    fn a_hidden_child_keeps_its_space_and_its_gap() {
        let spec = column(10.0, Align::Start, Edges::default());
        let rects = arrange(
            &spec,
            vec![
                Box::new(fixed(30.0, 20.0).visible(false)),
                Box::new(fixed(30.0, 20.0)),
            ],
            rect(0.0, 0.0, 100.0, 200.0),
        );
        assert_eq!(
            rects,
            vec![rect(0.0, 0.0, 30.0, 20.0), rect(0.0, 30.0, 30.0, 20.0)]
        );
    }

    #[test]
    fn a_negative_gap_behaves_as_no_gap() {
        let children = || -> Vec<Box<dyn Widget>> {
            vec![Box::new(fixed(30.0, 20.0)), Box::new(fixed(30.0, 20.0))]
        };
        let negative = column(-15.0, Align::Start, Edges::default());
        let none = column(0.0, Align::Start, Edges::default());
        let area = rect(0.0, 0.0, 100.0, 200.0);
        assert_eq!(
            arrange(&negative, children(), area),
            arrange(&none, children(), area)
        );
        let constraints = Constraints::loose(Size {
            width: 100.0,
            height: 200.0,
        });
        assert_eq!(
            measure(&negative, children(), constraints),
            measure(&none, children(), constraints)
        );
    }

    fn row(gap: f32, wrap: bool) -> Spec {
        Spec {
            flex: Flex {
                axis: Axis::Horizontal,
                gap,
                align: Align::Start,
                justify: Justify::Start,
                wrap,
            },
            padding: Edges::default(),
        }
    }

    fn three_children() -> Vec<Box<dyn Widget>> {
        vec![
            Box::new(fixed(40.0, 20.0)),
            Box::new(fixed(40.0, 30.0)),
            Box::new(fixed(40.0, 20.0)),
        ]
    }

    #[test]
    fn a_wrapped_row_lays_out_each_line_like_a_row_and_stacks_the_lines() {
        let rects = arrange(
            &row(10.0, true),
            three_children(),
            rect(0.0, 0.0, 100.0, 200.0),
        );
        assert_eq!(
            rects,
            vec![
                rect(0.0, 0.0, 40.0, 20.0),
                rect(50.0, 0.0, 40.0, 30.0),
                rect(0.0, 40.0, 40.0, 20.0),
            ]
        );
    }

    #[test]
    fn a_wrapped_rows_cross_size_is_the_sum_of_its_lines() {
        let constraints = Constraints::loose(Size {
            width: 100.0,
            height: 200.0,
        });
        assert_eq!(
            measure(&row(10.0, true), three_children(), constraints),
            Size {
                width: 90.0,
                height: 60.0,
            }
        );
    }

    #[test]
    fn a_row_without_wrap_keeps_every_child_on_one_line() {
        let rects = arrange(
            &row(10.0, false),
            three_children(),
            rect(0.0, 0.0, 100.0, 200.0),
        );
        assert_eq!(
            rects,
            vec![
                rect(0.0, 0.0, 40.0, 20.0),
                rect(50.0, 0.0, 40.0, 30.0),
                rect(100.0, 0.0, 40.0, 20.0),
            ]
        );
    }

    fn with_absent_children() -> Vec<Box<dyn Widget>> {
        vec![
            Box::new(fixed(30.0, 20.0)),
            Box::new(None::<Fixed>),
            Box::new(()),
            Box::new(fixed(30.0, 20.0)),
        ]
    }

    #[test]
    fn an_absent_child_takes_no_space_and_adds_no_gap() {
        let rects = arrange(
            &row(10.0, false),
            with_absent_children(),
            rect(0.0, 0.0, 200.0, 100.0),
        );
        assert_eq!(
            rects,
            vec![
                rect(0.0, 0.0, 30.0, 20.0),
                rect(0.0, 0.0, 0.0, 0.0),
                rect(0.0, 0.0, 0.0, 0.0),
                rect(40.0, 0.0, 30.0, 20.0),
            ]
        );
        let constraints = Constraints::loose(Size {
            width: 200.0,
            height: 100.0,
        });
        assert_eq!(
            measure(&row(10.0, false), with_absent_children(), constraints),
            Size {
                width: 70.0,
                height: 20.0,
            }
        );
    }

    #[test]
    fn an_absent_child_does_not_push_its_siblings_onto_a_new_line() {
        let rects = arrange(
            &row(10.0, true),
            with_absent_children(),
            rect(0.0, 0.0, 70.0, 100.0),
        );
        assert_eq!(rects[3], rect(40.0, 0.0, 30.0, 20.0));
    }
}
