use super::{LayoutContext, PaintContext, Widget};
use crate::Typography;
use crate::draw_queue::TextElement;
use crate::geometry::{Constraints, Rect, Size};
use crate::text::TextStyle;

/// A single line text widget
pub struct Label {
    text: String,
    style: TextStyle,
}

impl Label {
    pub fn new(text: impl Into<String>) -> Self {
        Label {
            text: text.into(),
            style: Typography::default().label,
        }
    }

    pub fn style(mut self, style: TextStyle) -> Self {
        self.style = style;
        self
    }
}

impl Widget for Label {
    fn measure(&self, cx: &mut LayoutContext<'_>, constraints: Constraints) -> Size {
        measure_line(cx, &self.text, &self.style, constraints)
    }

    fn paint(&self, cx: &mut PaintContext<'_>, rect: Rect) {
        paint_line(cx, &self.text, &self.style, rect);
    }
}

impl Widget for &'static str {
    fn measure(&self, cx: &mut LayoutContext<'_>, constraints: Constraints) -> Size {
        measure_line(cx, self, &TextStyle::default(), constraints)
    }

    fn paint(&self, cx: &mut PaintContext<'_>, rect: Rect) {
        paint_line(cx, self, &TextStyle::default(), rect);
    }
}

impl Widget for String {
    fn measure(&self, cx: &mut LayoutContext<'_>, constraints: Constraints) -> Size {
        measure_line(cx, self, &TextStyle::default(), constraints)
    }

    fn paint(&self, cx: &mut PaintContext<'_>, rect: Rect) {
        paint_line(cx, self, &TextStyle::default(), rect);
    }
}

fn measure_line(
    cx: &mut LayoutContext<'_>,
    text: &str,
    style: &TextStyle,
    constraints: Constraints,
) -> Size {
    let width = cx.measure(text, style);
    constraints.constrain(Size {
        width,
        height: cx.line_height(),
    })
}

fn paint_line(cx: &mut PaintContext<'_>, text: &str, style: &TextStyle, rect: Rect) {
    let left = rect.origin.x;
    let top = rect.origin.y;
    cx.draw_text(TextElement {
        text: String::from(text),
        style: style.clone(),
        position: [left, top],
        bounds: [left, top, left + rect.size.width, top + rect.size.height],
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Theme, test_util::FakeText};

    #[test]
    fn size_comes_from_measurer_and_clamped_by_constraints() {
        let mut fake = FakeText::new(); // 10 wide per character, 20 tall
        let mut cx = LayoutContext::new(&mut fake, Theme::default());
        let label = Label::new("hello");

        let roomy = label.measure(
            &mut cx,
            Constraints::loose(Size {
                width: 500.0,
                height: 500.0,
            }),
        );
        assert_eq!(
            roomy,
            Size {
                width: 50.0,
                height: 20.0
            }
        );

        let tight = label.measure(
            &mut cx,
            Constraints::loose(Size {
                width: 30.0,
                height: 500.0,
            }),
        );
        assert_eq!(
            tight,
            Size {
                width: 30.0,
                height: 20.0
            }
        );
    }
}
