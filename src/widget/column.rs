use super::axis::{Axis, ChildSlots, Flex, arrange_flex, measure_flex};
use crate::Id;
use crate::advanced::Widget as WidgetDerive;
use crate::geometry::{Constraints, Rect, Size};
use crate::layout::{Align, Edges, IntoPixels, Justify, LayoutProps};
use crate::widget::{LayoutContext, PaintContext, Widget};

#[derive(WidgetDerive)]
pub struct Column {
    id: Option<Id>,
    disabled: bool,
    children: Vec<Box<dyn Widget>>,
    slots: ChildSlots,
    flex: Flex,
    layout: LayoutProps,
}

impl Default for Column {
    fn default() -> Self {
        Self {
            id: None,
            disabled: false,
            children: Vec::new(),
            slots: ChildSlots::default(),
            flex: Flex::new(Axis::Vertical),
            layout: LayoutProps::default(),
        }
    }
}

impl Column {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn children<W: Widget + 'static>(mut self, children: impl IntoIterator<Item = W>) -> Self {
        let before = self.children.len();
        self.children.extend(
            children
                .into_iter()
                .map(|child| Box::new(child) as Box<dyn Widget>),
        );
        self.slots.push_list(self.children.len() - before);
        self
    }

    pub fn child(mut self, child: impl Widget + 'static) -> Self {
        self.children.push(Box::from(child));
        self.slots.push_child();
        self
    }

    pub fn gap(mut self, gap: impl IntoPixels) -> Self {
        self.flex.gap = gap.into_pixels();
        self
    }

    pub fn align(mut self, align: Align) -> Self {
        self.flex.align = align;
        self
    }

    pub fn justify(mut self, justify: Justify) -> Self {
        self.flex.justify = justify;
        self
    }

    pub fn wrap(mut self, wrap: bool) -> Self {
        self.flex.wrap = wrap;
        self
    }

    fn content_padding(&self) -> Edges {
        self.layout.padding_or(Edges::default())
    }
}

impl Widget for Column {
    fn measure(&self, context: &mut LayoutContext, constraints: Constraints) -> Size {
        measure_flex(
            &self.flex,
            self.content_padding(),
            &self.children,
            context,
            constraints,
        )
    }

    fn paint(&self, _context: &mut PaintContext<'_>, _rect: Rect) {}

    fn children(&self) -> &[Box<dyn Widget>] {
        &self.children
    }

    fn child_id(&self, id: Id, index: usize) -> Id {
        self.slots.child_id(id, index)
    }

    fn arrange(&self, context: &mut LayoutContext, rect: Rect) -> Vec<Rect> {
        arrange_flex(
            &self.flex,
            self.content_padding(),
            &self.children,
            context,
            rect,
        )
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
        assert_eq!(integers.flex.gap, floats.flex.gap);
        assert_eq!(integers.layout, floats.layout);
        assert_eq!(
            Column::new().gap(20u32).padding(8).layout,
            Column::new().gap(20.0).padding(8.0).layout
        );
    }
}
