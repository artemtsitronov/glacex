#[cfg(feature = "accessibility")]
use super::AccessibilityContext;
use super::{LayoutContext, PaintContext, Widget};
use crate::Theme;
use crate::advanced::{Capabilities, LayoutProps, Widget as WidgetDerive};
use crate::draw_queue::TextElement;
use crate::geometry::{Constraints, Rect, Size};
use crate::id::Id;
use crate::text::TextStyle;

fn resolve(style: Option<TextStyle>, theme: Theme) -> TextStyle {
    style.unwrap_or(theme.typography.label)
}

#[derive(WidgetDerive)]
pub struct Label {
    id: Option<Id>,
    layout: LayoutProps,
    text: String,
    style: Option<TextStyle>,
}

impl Label {
    pub fn new(text: impl Into<String>) -> Self {
        Label {
            id: None,
            layout: LayoutProps::default(),
            text: text.into(),
            style: None,
        }
    }
}

impl Widget for Label {
    fn measure(&self, context: &mut LayoutContext<'_>, constraints: Constraints) -> Size {
        measure_line(context, &self.text, self.style, constraints)
    }

    fn paint(&self, context: &mut PaintContext<'_>, rect: Rect) {
        paint_line(context, &self.text, self.style, rect);
    }

    #[cfg(feature = "accessibility")]
    fn accessibility(&self, context: &mut AccessibilityContext) {
        context.set_label(&self.text);
    }
}

impl Capabilities for &'static str {}

impl Widget for &'static str {
    fn measure(&self, context: &mut LayoutContext<'_>, constraints: Constraints) -> Size {
        measure_line(context, self, None, constraints)
    }

    fn paint(&self, context: &mut PaintContext<'_>, rect: Rect) {
        paint_line(context, self, None, rect);
    }

    #[cfg(feature = "accessibility")]
    fn accessibility(&self, context: &mut AccessibilityContext) {
        context.set_label(self);
    }
}

impl Capabilities for String {}

impl Widget for String {
    fn measure(&self, context: &mut LayoutContext<'_>, constraints: Constraints) -> Size {
        measure_line(context, self, None, constraints)
    }

    fn paint(&self, context: &mut PaintContext<'_>, rect: Rect) {
        paint_line(context, self, None, rect);
    }

    #[cfg(feature = "accessibility")]
    fn accessibility(&self, context: &mut AccessibilityContext) {
        context.set_label(self);
    }
}

fn measure_line(
    context: &mut LayoutContext<'_>,
    text: &str,
    style: Option<TextStyle>,
    constraints: Constraints,
) -> Size {
    let style = resolve(style, context.theme());
    let width = context.measure(text, &style);
    constraints.constrain(Size {
        width,
        height: style.line_height,
    })
}

fn paint_line(context: &mut PaintContext<'_>, text: &str, style: Option<TextStyle>, rect: Rect) {
    let theme = context.theme();
    let style = if context.is_disabled() {
        resolve(style, theme).color(theme.disabled_text)
    } else {
        resolve(style, theme).or_color(theme.text_primary)
    };
    context.draw_text(TextElement {
        text: String::from(text),
        style,
        position: rect.origin,
        bounds: rect,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Theme, test_util::FakeText};

    #[test]
    fn width_comes_from_measurer_and_is_clamped_by_constraints() {
        let mut fake = FakeText::new(); // 10 wide per character
        let mut context = LayoutContext::new(&mut fake, Theme::default());
        let label = Label::new("hello");

        let roomy = label.measure(
            &mut context,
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
            &mut context,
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
        let mut context = LayoutContext::new(&mut fake, theme);
        let label = Label::new("hi").style(theme.typography.display);

        let size = label.measure(
            &mut context,
            Constraints::loose(Size {
                width: 500.0,
                height: 500.0,
            }),
        );
        assert_eq!(size.height, 34.0);
    }
}
