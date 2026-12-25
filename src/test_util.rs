use glyphon::FontSystem;

use crate::advanced::Widget as WidgetDerive;
use crate::geometry::{Constraints, Point, Rect, Size};
use crate::id::Id;
use crate::layout::LayoutProps;
use crate::text::{TextMeasurer, TextStyle};
use crate::widget::{LayoutContext, PaintContext, Widget};

pub(crate) struct FakeText {
    pub(crate) char_width: f32,
    pub(crate) line_height: f32,
    font_system: Option<FontSystem>,
}

impl FakeText {
    pub(crate) fn new() -> Self {
        FakeText {
            char_width: 10.0,
            line_height: 20.0,
            font_system: None,
        }
    }

    pub(crate) fn font_system(&mut self) -> &mut FontSystem {
        self.font_system.get_or_insert_with(|| {
            let mut fonts = glyphon::fontdb::Database::new();
            let geist = include_bytes!("../assets/fonts/Geist-Regular.ttf");
            fonts.load_font_data(geist.to_vec());
            FontSystem::new_with_locale_and_db("en-US".to_string(), fonts)
        })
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

#[derive(WidgetDerive)]
pub(crate) struct Fixed {
    id: Option<Id>,
    layout: LayoutProps,
    size: Size,
}

impl Widget for Fixed {
    fn measure(&self, _context: &mut LayoutContext, constraints: Constraints) -> Size {
        constraints.constrain(self.size)
    }

    fn paint(&self, context: &mut PaintContext<'_>, rect: Rect) {
        context.interaction(rect);
    }
}

pub(crate) fn fixed(width: f32, height: f32) -> Fixed {
    Fixed {
        id: None,
        layout: LayoutProps::default(),
        size: Size { width, height },
    }
}

pub(crate) fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect {
        origin: Point { x, y },
        size: Size { width, height },
    }
}
