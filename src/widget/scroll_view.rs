use std::cell::Cell;

use super::placement::{constraints_inside, measure_child, rect_in_slot, size_around};
use super::{LayoutContext, PaintContext, Widget};
use crate::advanced::{Changed, State, Widget as WidgetDerive};
use crate::geometry::{Constraints, Point, Rect, Size, snap_to_device_pixel};
use crate::id::Id;
use crate::input::ScrollRoom;
use crate::layout::{Edges, LayoutProps, Length};

#[derive(State, Debug, Clone, Default)]
pub struct ScrollViewState {
    #[state(copy)]
    offset: Point,
    #[state(readonly, copy)]
    max_offset: Point,
    changed: Changed,
}

#[derive(WidgetDerive)]
pub struct ScrollView {
    id: Option<Id>,
    disabled: bool,
    focusable: bool,
    default_focused: bool,
    layout: LayoutProps,
    vertical: bool,
    horizontal: bool,
    default_offset: Point,
    content_size: Cell<Size>,
    children: Vec<Box<dyn Widget>>,
}

impl ScrollView {
    pub fn new(content: impl Widget + 'static) -> Self {
        ScrollView {
            id: None,
            disabled: false,
            focusable: true,
            default_focused: false,
            layout: LayoutProps::default(),
            vertical: true,
            horizontal: false,
            default_offset: Point::default(),
            content_size: Cell::default(),
            children: vec![Box::new(content)],
        }
    }

    pub fn vertical(mut self, vertical: bool) -> Self {
        self.vertical = vertical;
        self
    }

    pub fn horizontal(mut self, horizontal: bool) -> Self {
        self.horizontal = horizontal;
        self
    }

    pub fn default_offset(mut self, offset: Point) -> Self {
        self.default_offset = offset;
        self
    }

    fn content_padding(&self) -> Edges {
        self.layout.padding_or(Edges::default())
    }

    fn measure_content(&self, context: &mut LayoutContext, viewport: Size) -> Size {
        let content = self.children[0].as_ref();
        let inside = constraints_inside(Constraints::loose(viewport), self.content_padding()).max;
        let along = |scrolls: bool, length: f32| if scrolls { f32::INFINITY } else { length };
        let mut size = measure_child(
            content,
            context,
            Constraints::loose(Size {
                width: along(self.horizontal, inside.width),
                height: along(self.vertical, inside.height),
            }),
        );
        let layout = content.layout_props();
        if layout.width == Length::Fill && inside.width.is_finite() {
            size.width = size.width.max(inside.width);
        }
        if layout.height == Length::Fill && inside.height.is_finite() {
            size.height = size.height.max(inside.height);
        }
        size
    }

    fn max_offset(&self, viewport: Size, scale_factor: f32) -> Point {
        let content = self.content_size.get();
        let along = |scrolls: bool, content: f32, viewport: f32| {
            let overflow = content - viewport;
            if scrolls && overflow * scale_factor >= 0.5 {
                overflow
            } else {
                0.0
            }
        };
        Point {
            x: along(self.horizontal, content.width, viewport.width),
            y: along(self.vertical, content.height, viewport.height),
        }
    }
}

fn clamp_offset(offset: Point, max_offset: Point) -> Point {
    Point {
        x: offset.x.max(0.0).min(max_offset.x),
        y: offset.y.max(0.0).min(max_offset.y),
    }
}

impl Widget for ScrollView {
    fn measure(&self, context: &mut LayoutContext, constraints: Constraints) -> Size {
        let content = self.measure_content(context, constraints.max);
        constraints.constrain(size_around(content, self.content_padding()))
    }

    fn paint(&self, context: &mut PaintContext<'_>, rect: Rect) {
        let scale_factor = context.scale_factor();
        let max_offset = self.max_offset(rect.size, scale_factor);
        let wheel = context.wheel_delta();
        let default_offset = self.default_offset;

        let state = context.state_or_init(|| ScrollViewState {
            offset: default_offset,
            ..ScrollViewState::default()
        });
        let before = clamp_offset(state.offset, max_offset);
        let offset = clamp_offset(
            Point {
                x: before.x - wheel.x,
                y: before.y - wheel.y,
            },
            max_offset,
        );
        state.offset = offset;
        state.max_offset = max_offset;
        if offset != before {
            context.request_frame();
        }

        context.add_scroll_region(
            rect,
            ScrollRoom {
                left: offset.x > 0.0,
                right: offset.x < max_offset.x,
                up: offset.y > 0.0,
                down: offset.y < max_offset.y,
            },
        );
        #[cfg(debug_assertions)]
        context.scroll_content(self.horizontal, self.vertical);
        context.clip_children(rect);
        context.offset_children(Point {
            x: -snap_to_device_pixel(offset.x, scale_factor),
            y: -snap_to_device_pixel(offset.y, scale_factor),
        });
    }

    fn children(&self) -> &[Box<dyn Widget>] {
        &self.children
    }

    fn arrange(&self, context: &mut LayoutContext, rect: Rect) -> Vec<Rect> {
        let padding = self.content_padding();
        let size = self.measure_content(context, rect.size);
        self.content_size.set(size_around(size, padding));
        let slot = Rect {
            origin: Point {
                x: rect.origin.x + padding.left,
                y: rect.origin.y + padding.top,
            },
            size,
        };
        vec![rect_in_slot(self.children[0].as_ref(), slot)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Theme;
    use crate::test_util::{FakeText, fixed, rect};
    use crate::widget::{Column, Row};

    fn content_rect(view: &ScrollView) -> Rect {
        let mut text = FakeText::new();
        let mut context = LayoutContext::new(&mut text, Theme::default());
        view.arrange(&mut context, rect(0.0, 0.0, 50.0, 50.0))[0]
    }

    #[test]
    fn wrapped_content_wraps_at_the_viewport_and_grows_along_the_scroll_axis() {
        let boxes = || (0..5).map(|_| fixed(20.0, 20.0));
        let row = Row::new().gap(0).wrap(true).children(boxes());
        assert_eq!(
            content_rect(&ScrollView::new(row)).size,
            Size {
                width: 40.0,
                height: 60.0
            }
        );
        let column = Column::new().gap(0).wrap(true).children(boxes());
        let view = ScrollView::new(column).horizontal(true).vertical(false);
        assert_eq!(
            content_rect(&view).size,
            Size {
                width: 60.0,
                height: 40.0
            }
        );
    }

    #[test]
    fn filling_content_fills_the_viewport_but_never_shrinks() {
        let height = |natural: f32| {
            let content = fixed(10.0, natural).height(Length::Fill);
            content_rect(&ScrollView::new(content)).height()
        };
        assert_eq!(height(20.0), 50.0);
        assert_eq!(height(80.0), 80.0);
    }
}
