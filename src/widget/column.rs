use super::axis::{Axis, Flex, arrange_flex, measure_flex};
use crate::advanced::Widget as WidgetDerive;
use crate::geometry::{Constraints, Rect, Size};
use crate::layout::{Align, Edges, IntoPixels, Justify, LayoutProps};
use crate::widget::{LayoutContext, PaintContext, Widget};
use crate::{Id, Metrics};

#[derive(WidgetDerive)]
pub struct Column {
    id: Option<Id>,
    disabled: bool,
    children: Vec<Box<dyn Widget>>,
    gap: f32,
    align: Align,
    justify: Justify,
    layout: LayoutProps,
}

impl Default for Column {
    fn default() -> Self {
        Self {
            id: None,
            disabled: false,
            children: Vec::new(),
            gap: Metrics::default().space_2,
            align: Align::default(),
            justify: Justify::default(),
            layout: LayoutProps::default(),
        }
    }
}

impl Column {
    pub fn new() -> Self {
        Column::default()
    }

    pub fn children<W: Widget + 'static>(mut self, children: impl IntoIterator<Item = W>) -> Self {
        self.children.extend(
            children
                .into_iter()
                .map(|child| Box::new(child) as Box<dyn Widget>),
        );
        self
    }

    pub fn child(mut self, child: impl Widget + 'static) -> Self {
        self.children.push(Box::from(child));
        self
    }

    pub fn gap(mut self, gap: impl IntoPixels) -> Self {
        self.gap = gap.into_pixels();
        self
    }

    pub fn align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }

    pub fn justify(mut self, justify: Justify) -> Self {
        self.justify = justify;
        self
    }

    fn flex_spec(&self) -> Flex {
        Flex {
            axis: Axis::Vertical,
            gap: self.gap,
            align: self.align,
            justify: self.justify,
            padding: self.layout.padding_or(Edges::default()),
        }
    }
}

impl Widget for Column {
    fn measure(&self, context: &mut LayoutContext, constraints: Constraints) -> Size {
        measure_flex(&self.flex_spec(), &self.children, context, constraints)
    }

    fn paint(&self, _context: &mut PaintContext<'_>, _rect: Rect) {}

    fn children(&self) -> &[Box<dyn Widget>] {
        &self.children
    }

    fn arrange(&self, context: &mut LayoutContext, rect: Rect) -> Vec<Rect> {
        arrange_flex(&self.flex_spec(), &self.children, context, rect)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Theme, test_util::*};

    #[test]
    fn measure_is_widest_child_by_summed_heights() {
        let column = Column::new()
            .gap(10)
            .child(fixed(40.0, 20.0))
            .child(fixed(60.0, 30.0));

        let size = column.measure(
            &mut LayoutContext::new(&mut FakeText::new(), Theme::default()),
            Constraints::loose(Size {
                width: 200.0,
                height: 200.0,
            }),
        );
        assert_eq!(size.width, 60.0);
        assert_eq!(size.height, 60.0);
    }

    #[test]
    fn arrange_places_children_down_the_column() {
        let column = Column::new()
            .gap(10)
            .align(Align::Center)
            .justify(Justify::Start)
            .child(fixed(40.0, 20.0))
            .child(fixed(60.0, 30.0));

        let rects = column.arrange(
            &mut LayoutContext::new(&mut FakeText::new(), Theme::default()),
            rect(5.0, 5.0, 100.0, 200.0),
        );
        assert_eq!(
            rects,
            vec![rect(35.0, 5.0, 40.0, 20.0), rect(25.0, 35.0, 60.0, 30.0)]
        );
    }

    #[test]
    fn arrange_gives_the_leftover_to_a_flex_child() {
        let column = Column::new()
            .gap(10)
            .align(Align::Start)
            .child(fixed(30.0, 20.0))
            .child(fixed(30.0, 0.0).flex(1.0));

        let rects = column.arrange(
            &mut LayoutContext::new(&mut FakeText::new(), Theme::default()),
            rect(0.0, 0.0, 100.0, 200.0),
        );
        assert_eq!(
            rects,
            vec![rect(0.0, 0.0, 30.0, 20.0), rect(0.0, 30.0, 30.0, 170.0)]
        );
    }

    #[test]
    fn integer_and_float_literals_give_the_same_gap_margin_and_padding() {
        let integers = Column::new().gap(20).margin(8).padding([4, 8]);
        let floats = Column::new().gap(20.0).margin(8.0).padding([4.0, 8.0]);
        assert_eq!(integers.gap, floats.gap);
        assert_eq!(integers.layout, floats.layout);
        assert_eq!(
            Column::new().gap(20u32).padding(8).layout,
            Column::new().gap(20.0).padding(8.0).layout
        );
    }
}
