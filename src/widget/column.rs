use super::axis::{Axis, arrange_flex, measure_flex};
use crate::geometry::{Constraints, Rect, Size};
use crate::layout::LayoutProps;
use crate::layout::{Align, Justify};
use crate::widget::{LayoutContext, PaintContext, Widget};

#[derive(Default)]
pub struct Column {
    children: Vec<Box<dyn Widget>>,
    gap: f32,
    align: Align,
    justify: Justify,
    layout: LayoutProps,
}

impl Column {
    pub fn new() -> Column {
        Column::default()
    }

    pub fn add_children<W: Widget + 'static>(&mut self, children: impl IntoIterator<Item = W>) {
        self.children
            .extend(children.into_iter().map(|c| Box::new(c) as Box<dyn Widget>));
    }
    pub fn set_children<W: Widget + 'static>(&mut self, children: impl IntoIterator<Item = W>) {
        self.children.clear();
        self.add_children(children);
    }
    pub fn children<W: Widget + 'static>(
        mut self,
        children: impl IntoIterator<Item = W>,
    ) -> Column {
        self.add_children(children);
        self
    }

    pub fn add_child(&mut self, child: impl Widget + 'static) {
        self.children.push(Box::from(child));
    }
    pub fn child(mut self, child: impl Widget + 'static) -> Column {
        self.add_child(child);
        self
    }

    pub fn set_gap(&mut self, gap: f32) {
        self.gap = gap;
    }
    pub fn gap(mut self, gap: f32) -> Column {
        self.set_gap(gap);
        self
    }

    pub fn set_align(&mut self, align: Align) {
        self.align = align;
    }
    pub fn align(mut self, align: Align) -> Column {
        self.set_align(align);
        self
    }

    pub fn set_justify(&mut self, justify: Justify) {
        self.justify = justify;
    }
    pub fn justify(mut self, justify: Justify) -> Column {
        self.set_justify(justify);
        self
    }
}

impl Widget for Column {
    fn measure(&self, cx: &mut LayoutContext, constraints: Constraints) -> Size {
        measure_flex(Axis::Vertical, &self.children, self.gap, cx, constraints)
    }

    fn paint(&self, _cx: &mut PaintContext<'_>, _rect: Rect) {}

    fn children(&self) -> &[Box<dyn Widget>] {
        &self.children
    }

    fn layout_props(&self) -> LayoutProps {
        self.layout.clone()
    }

    fn arrange(&self, cx: &mut LayoutContext, rect: Rect) -> Vec<Rect> {
        arrange_flex(
            Axis::Vertical,
            &self.children,
            self.gap,
            self.align,
            self.justify,
            cx,
            rect,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::*;

    fn flexible(width: f32, flex: f32) -> Fixed {
        Fixed {
            size: Size { width, height: 0.0 },
            flex,
        }
    }

    #[test]
    fn measure_is_widest_child_by_summed_heights() {
        let column = Column::new()
            .gap(10.0)
            .child(fixed(40.0, 20.0))
            .child(fixed(60.0, 30.0));

        let size = column.measure(
            &mut LayoutContext::new(&mut FakeText::new()),
            Constraints::loose(Size {
                width: 200.0,
                height: 200.0,
            }),
        );

        // width: widest child = 60. height: 20 + 30 + one gap of 10 = 60.
        assert_eq!(size.width, 60.0);
        assert_eq!(size.height, 60.0);
    }

    #[test]
    fn arrange_places_children_down_the_column() {
        let column = Column::new()
            .gap(10.0)
            .align(Align::Center)
            .justify(Justify::Start)
            .child(fixed(40.0, 20.0))
            .child(fixed(60.0, 30.0));

        let rects = column.arrange(
            &mut LayoutContext::new(&mut FakeText::new()),
            rect(5.0, 5.0, 100.0, 200.0),
        );

        // first:  x = 5 + (100 - 40) / 2 = 35, y = 5
        // second: x = 5 + (100 - 60) / 2 = 25, y = 5 + 20 + 10 = 35
        assert_eq!(
            rects,
            vec![rect(35.0, 5.0, 40.0, 20.0), rect(25.0, 35.0, 60.0, 30.0)]
        );
    }

    #[test]
    fn arrange_gives_the_leftover_to_a_flex_child() {
        let column = Column::new()
            .gap(10.0)
            .align(Align::Start)
            .child(fixed(30.0, 20.0))
            .child(flexible(30.0, 1.0));

        let rects = column.arrange(
            &mut LayoutContext::new(&mut FakeText::new()),
            rect(0.0, 0.0, 100.0, 200.0),
        );

        // leftover = 200 - 20 - one gap of 10 = 170, so the flex child is 170 high,
        // and it starts at y = 20 + 10 = 30.
        assert_eq!(
            rects,
            vec![rect(0.0, 0.0, 30.0, 20.0), rect(0.0, 30.0, 30.0, 170.0)]
        );
    }
}
