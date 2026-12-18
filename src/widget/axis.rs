use crate::geometry::{Constraints, Point, Rect, Size};
use crate::layout::{
    Align, Edges, FlexItem, Justify, LayoutProps, Length, align, distribute, justify,
};
use crate::theme::Metrics;
use crate::widget::placement::{constraints_inside, measure_child, rect_in_slot, size_around};
use crate::widget::{LayoutContext, Widget};

pub(crate) struct Flex {
    pub(crate) axis: Axis,
    pub(crate) gap: f32,
    pub(crate) align: Align,
    pub(crate) justify: Justify,
}

impl Flex {
    pub(crate) fn new(axis: Axis) -> Flex {
        Flex {
            axis,
            gap: Metrics::default().space_2,
            align: Align::default(),
            justify: Justify::default(),
        }
    }

    fn spacing(&self) -> f32 {
        self.gap.max(0.0)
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
    let sizes: Vec<Size> = children
        .iter()
        .map(|child| measure_child(child.as_ref(), context, child_constraints))
        .collect();
    let gaps = children.len().saturating_sub(1) as f32 * flex.spacing();

    let main = sizes.iter().map(|size| flex.axis.main(*size)).sum::<f32>() + gaps;
    let cross = sizes
        .iter()
        .map(|size| flex.axis.cross(*size))
        .fold(0.0, f32::max);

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
    let outer: Vec<Size> = children
        .iter()
        .map(|child| measure_child(child.as_ref(), context, child_constraints))
        .collect();

    let items: Vec<FlexItem> = children
        .iter()
        .zip(&outer)
        .map(|(child, size)| FlexItem {
            size: flex.axis.main(*size),
            flex: flex.axis.share(&child.layout_props()),
        })
        .collect();

    let main_available = flex.axis.main(content.size);
    let cross_available = flex.axis.cross(content.size);

    let mains = distribute(&items, main_available, flex.spacing());
    let offsets = justify(&mains, main_available, flex.spacing(), flex.justify);

    children
        .iter()
        .zip(&outer)
        .zip(mains.iter().zip(&offsets))
        .map(|((child, size), (&main, &offset))| {
            let (cross_offset, cross) = align(flex.axis.cross(*size), cross_available, flex.align);
            let position = flex.axis.point(offset, cross_offset);
            let slot = Rect {
                origin: Point {
                    x: content.origin.x + position.x,
                    y: content.origin.y + position.y,
                },
                size: flex.axis.size(main, cross),
            };
            rect_in_slot(child.as_ref(), slot)
        })
        .collect()
}

#[derive(Clone, Copy)]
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
}
