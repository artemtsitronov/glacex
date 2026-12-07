use super::axis::{Axis, arrange_flex, measure_flex};
use crate::geometry::{Constraints, Rect, Size};
use crate::layout::LayoutProps;
use crate::layout::{Align, Justify};
use crate::widget::{LayoutContext, PaintContext, Widget};
use crate::{Id, IntoId, Metrics};

pub struct Row {
    id: Option<Id>,
    children: Vec<Box<dyn Widget>>,
    gap: f32,
    align: Align,
    justify: Justify,
    layout: LayoutProps,
}

impl Default for Row {
    fn default() -> Self {
        Self {
            id: None,
            children: Vec::new(),
            gap: Metrics::default().space_2,
            align: Align::default(),
            justify: Justify::default(),
            layout: LayoutProps::default(),
        }
    }
}

impl Row {
    pub fn new() -> Row {
        Row::default()
    }

    pub fn id(mut self, id: impl IntoId) -> Self {
        self.id = Some(id.into_id());
        self
    }

    pub fn children<W: Widget + 'static>(mut self, children: impl IntoIterator<Item = W>) -> Self {
        self.children
            .extend(children.into_iter().map(|c| Box::new(c) as Box<dyn Widget>));
        self
    }

    pub fn child(mut self, child: impl Widget + 'static) -> Self {
        self.children.push(Box::from(child));
        self
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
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
}

impl Widget for Row {
    fn measure(&self, cx: &mut LayoutContext, constraints: Constraints) -> Size {
        measure_flex(Axis::Horizontal, &self.children, self.gap, cx, constraints)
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
            Axis::Horizontal,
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
    use crate::{Theme, test_util::*};

    /// No width of its own, so any width it gets comes from flex.
    fn flexible(height: f32, flex: f32) -> Fixed {
        Fixed {
            size: Size { width: 0.0, height },
            flex,
        }
    }

    #[test]
    fn measure_is_summed_widths_by_tallest_child() {
        let row = Row::new()
            .gap(10.0)
            .child(fixed(40.0, 20.0))
            .child(fixed(60.0, 30.0));

        let size = row.measure(
            &mut LayoutContext::new(&mut FakeText::new(), Theme::default()),
            Constraints::loose(Size {
                width: 200.0,
                height: 200.0,
            }),
        );

        // width: 40 + 60 + one gap of 10 = 110. height: tallest child = 30.
        assert_eq!(size.width, 110.0);
        assert_eq!(size.height, 30.0);
    }

    #[test]
    fn arrange_places_children_along_the_row() {
        let row = Row::new()
            .gap(10.0)
            .align(Align::Center)
            .justify(Justify::Start)
            .child(fixed(40.0, 20.0))
            .child(fixed(30.0, 60.0));

        let rects = row.arrange(
            &mut LayoutContext::new(&mut FakeText::new(), Theme::default()),
            rect(5.0, 5.0, 200.0, 100.0),
        );

        // first:  x = 5, y = 5 + (100 - 20) / 2 = 45
        // second: x = 5 + 40 + 10 = 55, y = 5 + (100 - 60) / 2 = 25
        assert_eq!(
            rects,
            vec![rect(5.0, 45.0, 40.0, 20.0), rect(55.0, 25.0, 30.0, 60.0)]
        );
    }

    #[test]
    fn arrange_gives_the_leftover_width_to_a_flex_child() {
        let row = Row::new()
            .gap(10.0)
            .align(Align::Start)
            .child(fixed(20.0, 30.0))
            .child(flexible(30.0, 1.0));

        let rects = row.arrange(
            &mut LayoutContext::new(&mut FakeText::new(), Theme::default()),
            rect(0.0, 0.0, 200.0, 100.0),
        );

        // leftover = 200 - 20 - one gap of 10 = 170, starting at x = 20 + 10 = 30.
        assert_eq!(
            rects,
            vec![rect(0.0, 0.0, 20.0, 30.0), rect(30.0, 0.0, 170.0, 30.0)]
        );
    }
}
