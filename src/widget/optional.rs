use crate::advanced::Capabilities;
use crate::geometry::{Constraints, Rect, Size};
use crate::id::Id;
use crate::layout::LayoutProps;
use crate::widget::{AccessibilityContext, LayoutContext, PaintContext, Widget};

impl Capabilities for () {}

impl Widget for () {
    fn measure(&self, _context: &mut LayoutContext, _constraints: Constraints) -> Size {
        Size::default()
    }

    fn paint(&self, _context: &mut PaintContext<'_>, _rect: Rect) {}

    fn is_absent(&self) -> bool {
        true
    }
}

impl<W: Widget> Capabilities for Option<W> {
    fn explicit_id(&self) -> Option<Id> {
        self.as_ref().and_then(Capabilities::explicit_id)
    }

    fn is_disabled(&self) -> bool {
        self.as_ref().is_some_and(Capabilities::is_disabled)
    }

    fn is_focusable(&self) -> bool {
        self.as_ref().is_some_and(Capabilities::is_focusable)
    }

    fn is_default_focused(&self) -> bool {
        self.as_ref().is_some_and(Capabilities::is_default_focused)
    }

    fn layout_props(&self) -> LayoutProps {
        self.as_ref()
            .map(Capabilities::layout_props)
            .unwrap_or_default()
    }
}

impl<W: Widget> Widget for Option<W> {
    fn measure(&self, context: &mut LayoutContext, constraints: Constraints) -> Size {
        self.as_ref()
            .map(|widget| widget.measure(context, constraints))
            .unwrap_or_default()
    }

    fn paint(&self, context: &mut PaintContext<'_>, rect: Rect) {
        if let Some(widget) = self {
            widget.paint(context, rect);
        }
    }

    fn children(&self) -> &[Box<dyn Widget>] {
        self.as_ref().map_or(&[], Widget::children)
    }

    fn arrange(&self, context: &mut LayoutContext, rect: Rect) -> Vec<Rect> {
        self.as_ref()
            .map(|widget| widget.arrange(context, rect))
            .unwrap_or_default()
    }

    fn accessibility(&self, context: &mut AccessibilityContext) {
        if let Some(widget) = self {
            widget.accessibility(context);
        }
    }

    fn is_absent(&self) -> bool {
        self.as_ref().is_none_or(Widget::is_absent)
    }

    fn child_id(&self, id: Id, index: usize) -> Id {
        match self {
            Some(widget) => widget.child_id(id, index),
            None => id.child(index),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Theme;
    use crate::layout::Length;
    use crate::test_util::{FakeText, fixed, rect};
    use crate::widget::{Checkbox, Column};

    fn measured(widget: &dyn Widget) -> Size {
        let mut text = FakeText::new();
        let mut context = LayoutContext::new(&mut text, Theme::default());
        widget.measure(
            &mut context,
            Constraints::loose(Size {
                width: 500.0,
                height: 500.0,
            }),
        )
    }

    #[test]
    fn none_and_unit_are_absent_and_take_no_space() {
        let none: Option<Column> = None;
        for widget in [&none as &dyn Widget, &()] {
            assert!(widget.is_absent());
            assert_eq!(measured(widget), Size::default());
            assert!(widget.children().is_empty());
            assert_eq!(widget.explicit_id(), None);
            assert_eq!(widget.layout_props(), LayoutProps::default());
        }
    }

    #[test]
    fn some_forwards_everything_to_its_widget() {
        let column = || {
            Column::new()
                .id("list")
                .disabled(true)
                .width(Length::FILL)
                .child(fixed(30.0, 20.0))
                .child(fixed(30.0, 20.0))
        };
        let some = Some(column());
        let plain = column();
        assert!(!some.is_absent());
        assert_eq!(some.explicit_id(), plain.explicit_id());
        assert_eq!(some.is_disabled(), plain.is_disabled());
        assert_eq!(some.layout_props(), plain.layout_props());
        assert_eq!(some.children().len(), 2);
        assert_eq!(measured(&some), measured(&plain));
        assert!(Some(Checkbox::new()).is_focusable());

        let listed = || {
            Column::new()
                .child(fixed(1.0, 1.0))
                .children([fixed(1.0, 1.0)])
        };
        let parent = Id::new("parent");
        assert_eq!(
            Some(listed()).child_id(parent, 1),
            listed().child_id(parent, 1)
        );

        let mut text = FakeText::new();
        let mut context = LayoutContext::new(&mut text, Theme::default());
        let area = rect(0.0, 0.0, 100.0, 100.0);
        assert_eq!(
            some.arrange(&mut context, area),
            plain.arrange(&mut context, area)
        );
    }

    #[test]
    fn some_of_an_absent_widget_is_absent() {
        assert!(Some(()).is_absent());
        assert!(Some(None::<Column>).is_absent());
    }
}
