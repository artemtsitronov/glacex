use crate::advanced::Capabilities;
use crate::geometry::{Constraints, Point, Rect, Size};
use crate::layout::LayoutProps;
use crate::text::{TextMeasurer, TextStyle};
use crate::widget::{LayoutContext, PaintContext, Widget};

/// Text measurer for tests
pub(crate) struct FakeText {
    pub(crate) char_width: f32,
    pub(crate) line_height: f32,
}

impl FakeText {
    pub(crate) fn new() -> Self {
        FakeText {
            char_width: 10.0,
            line_height: 20.0,
        }
    }
}

impl TextMeasurer for FakeText {
    fn measure(&mut self, text: &str, _style: &TextStyle) -> f32 {
        text.chars().count() as f32 * self.char_width
    }

    fn line_height(&self) -> f32 {
        self.line_height
    }
}

/// A sample widget with fixed size (tests only)
pub(crate) struct Fixed {
    pub(crate) size: Size,
    pub(crate) flex: f32,
}

impl Widget for Fixed {
    fn measure(&self, _cx: &mut LayoutContext, constraints: Constraints) -> Size {
        constraints.constrain(self.size)
    }
    fn paint(&self, _cx: &mut PaintContext<'_>, _rect: Rect) {}
}

impl Capabilities for Fixed {
    fn layout_props(&self) -> LayoutProps {
        LayoutProps {
            flex: self.flex,
            ..LayoutProps::default()
        }
    }
}

pub(crate) fn fixed(width: f32, height: f32) -> Fixed {
    Fixed {
        size: Size { width, height },
        flex: 0.0,
    }
}

pub(crate) fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect {
        origin: Point { x, y },
        size: Size { width, height },
    }
}
