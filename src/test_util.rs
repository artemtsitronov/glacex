use crate::geometry::{Constraints, Point, Rect, Size};
use crate::layout::LayoutProps;
use crate::widget::{LayoutContext, PaintContext, Widget};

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
