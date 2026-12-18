use super::axis::{Axis, Flex, arrange_flex, measure_flex};
use crate::Id;
use crate::advanced::Widget as WidgetDerive;
use crate::geometry::{Constraints, Rect, Size};
use crate::layout::{Align, Edges, IntoPixels, Justify, LayoutProps};
use crate::widget::{LayoutContext, PaintContext, Widget};

#[derive(WidgetDerive)]
pub struct Row {
    id: Option<Id>,
    disabled: bool,
    children: Vec<Box<dyn Widget>>,
    flex: Flex,
    layout: LayoutProps,
}

impl Default for Row {
    fn default() -> Self {
        Self {
            id: None,
            disabled: false,
            children: Vec::new(),
            flex: Flex::new(Axis::Horizontal),
            layout: LayoutProps::default(),
        }
    }
}

impl Row {
    pub fn new() -> Self {
        Self::default()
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

impl Widget for Row {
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
    fn measure_is_summed_widths_by_tallest_child() {
        let row = Row::new()
            .gap(10)
            .child(fixed(40.0, 20.0))
            .child(fixed(60.0, 30.0));

        let size = row.measure(
            &mut LayoutContext::new(&mut FakeText::new(), Theme::default()),
            Constraints::loose(Size {
                width: 200.0,
                height: 200.0,
            }),
        );
        assert_eq!(size.width, 110.0);
        assert_eq!(size.height, 30.0);
    }

    #[test]
    fn arrange_places_children_along_the_row() {
        let row = Row::new()
            .gap(10)
            .align(Align::Center)
            .justify(Justify::Start)
            .child(fixed(40.0, 20.0))
            .child(fixed(30.0, 60.0));

        let rects = row.arrange(
            &mut LayoutContext::new(&mut FakeText::new(), Theme::default()),
            rect(5.0, 5.0, 200.0, 100.0),
        );
        assert_eq!(
            rects,
            vec![rect(5.0, 45.0, 40.0, 20.0), rect(55.0, 25.0, 30.0, 60.0)]
        );
    }

    #[test]
    fn arrange_gives_the_leftover_width_to_a_flex_child() {
        let row = Row::new()
            .gap(10)
            .align(Align::Start)
            .child(fixed(20.0, 30.0))
            .child(fixed(0.0, 30.0).flex(1.0));

        let rects = row.arrange(
            &mut LayoutContext::new(&mut FakeText::new(), Theme::default()),
            rect(0.0, 0.0, 200.0, 100.0),
        );
        assert_eq!(
            rects,
            vec![rect(0.0, 0.0, 20.0, 30.0), rect(30.0, 0.0, 170.0, 30.0)]
        );
    }
}
