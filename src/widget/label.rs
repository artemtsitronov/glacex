use super::{LayoutContext, PaintContext, Widget};
use crate::Theme;
use crate::draw_queue::TextElement;
use crate::geometry::{Constraints, Rect, Size};
use crate::text::TextStyle;

fn resolve(style: Option<TextStyle>, theme: Theme) -> TextStyle {
    style.unwrap_or(theme.typography.label)
}

/// A single line text widget
pub struct Label {
    text: String,
    style: Option<TextStyle>, // if None, use the theme
}

impl Label {
    pub fn new(text: impl Into<String>) -> Self {
        Label {
            text: text.into(),
            style: None,
        }
    }

    pub fn style(mut self, style: TextStyle) -> Self {
        self.style = Some(style);
        self
    }
}

impl Widget for Label {
    fn measure(&self, cx: &mut LayoutContext<'_>, constraints: Constraints) -> Size {
        measure_line(cx, &self.text, self.style, constraints)
    }

    fn paint(&self, cx: &mut PaintContext<'_>, rect: Rect) {
        paint_line(cx, &self.text, self.style, rect);
    }
}

impl Widget for &'static str {
    fn measure(&self, cx: &mut LayoutContext<'_>, constraints: Constraints) -> Size {
        measure_line(cx, self, None, constraints)
    }

    fn paint(&self, cx: &mut PaintContext<'_>, rect: Rect) {
        paint_line(cx, self, None, rect);
    }
}

impl Widget for String {
    fn measure(&self, cx: &mut LayoutContext<'_>, constraints: Constraints) -> Size {
        measure_line(cx, self, None, constraints)
    }

    fn paint(&self, cx: &mut PaintContext<'_>, rect: Rect) {
        paint_line(cx, self, None, rect);
    }
}

fn measure_line(
    cx: &mut LayoutContext<'_>,
    text: &str,
    style: Option<TextStyle>,
    constraints: Constraints,
) -> Size {
    let style = resolve(style, cx.theme());
    let width = cx.measure(text, &style);
    constraints.constrain(Size {
        width,
        height: style.line_height,
    })
}

fn paint_line(cx: &mut PaintContext<'_>, text: &str, style: Option<TextStyle>, rect: Rect) {
    let theme = cx.theme();
    let style = resolve(style, theme).or_color(theme.text_primary);
    let left = rect.origin.x;
    let top = rect.origin.y;
    cx.draw_text(TextElement {
        text: String::from(text),
        style,
        position: [left, top],
        bounds: [left, top, left + rect.size.width, top + rect.size.height],
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Theme, test_util::FakeText};

    #[test]
    fn width_comes_from_measurer_and_is_clamped_by_constraints() {
        let mut fake = FakeText::new(); // 10 wide per character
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
                height: 20.0 // body line height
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

    #[test]
    fn height_comes_from_the_style_line_height() {
        let mut fake = FakeText::new();
        let theme = Theme::default();
        let mut cx = LayoutContext::new(&mut fake, theme);
        let label = Label::new("hi").style(theme.typography.display);

        let size = label.measure(
            &mut cx,
            Constraints::loose(Size {
                width: 500.0,
                height: 500.0,
            }),
        );
        assert_eq!(size.height, 34.0);
    }
}
