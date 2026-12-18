use crate::geometry::{Constraints, Point, Rect, Size};
use crate::layout::Edges;
use crate::widget::{LayoutContext, Widget};

pub(crate) fn size_inside(size: Size, edges: Edges) -> Size {
    Rect {
        origin: Point::default(),
        size,
    }
    .inset(edges)
    .size
}

pub(crate) fn size_around(size: Size, edges: Edges) -> Size {
    Size {
        width: size.width + edges.horizontal(),
        height: size.height + edges.vertical(),
    }
}

pub(crate) fn constraints_inside(constraints: Constraints, edges: Edges) -> Constraints {
    Constraints::new(
        size_inside(constraints.min, edges),
        size_inside(constraints.max, edges),
    )
}

pub(crate) fn measure_child(
    child: &dyn Widget,
    context: &mut LayoutContext,
    constraints: Constraints,
) -> Size {
    let layout = child.layout_props();
    let available = constraints_inside(constraints, layout.margin);
    let content = child.measure(context, Constraints::loose(available.max));
    let requested = Size {
        width: layout.width.resolve(available.max.width, content.width),
        height: layout.height.resolve(available.max.height, content.height),
    };
    size_around(available.constrain(requested), layout.margin)
}

pub(crate) fn rect_in_slot(child: &dyn Widget, slot: Rect) -> Rect {
    slot.inset(child.layout_props().margin)
}

pub(crate) fn root_rect(root: &dyn Widget, window: Rect) -> Rect {
    let layout = root.layout_props();
    let area = window.inset(layout.margin);
    let requested = Size {
        width: layout.width.resolve(area.width(), area.width()),
        height: layout.height.resolve(area.height(), area.height()),
    };
    Rect {
        origin: area.origin,
        size: Constraints::loose(area.size).constrain(requested),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Length;
    use crate::Theme;
    use crate::test_util::{FakeText, fixed, rect};

    fn loose(width: f32, height: f32) -> Constraints {
        Constraints::loose(Size { width, height })
    }

    fn measure(child: &dyn Widget, constraints: Constraints) -> Size {
        measure_child(
            child,
            &mut LayoutContext::new(&mut FakeText::new(), Theme::default()),
            constraints,
        )
    }

    #[test]
    fn a_fixed_size_replaces_the_content_size_within_the_constraints() {
        let child = fixed(40.0, 20.0).width(300).height(10);
        assert_eq!(
            measure(&child, loose(200.0, 200.0)),
            Size {
                width: 200.0,
                height: 10.0
            }
        );
    }

    #[test]
    fn a_percent_is_of_the_space_left_after_the_margin() {
        let child = fixed(40.0, 20.0).width(Length::Percent(50.0)).margin(10u32);
        assert_eq!(
            measure(&child, loose(220.0, 100.0)),
            Size {
                width: 120.0,
                height: 40.0
            }
        );
    }

    #[test]
    fn the_margin_is_outside_the_rect_the_child_gets() {
        let child = fixed(40.0, 20.0).margin([5u32, 10]);
        assert_eq!(
            rect_in_slot(&child, rect(0.0, 0.0, 60.0, 30.0)),
            rect(10.0, 5.0, 40.0, 20.0)
        );
    }

    #[test]
    fn an_auto_root_fills_the_window() {
        let root = fixed(40.0, 20.0);
        assert_eq!(
            root_rect(&root, rect(0.0, 0.0, 800.0, 600.0)),
            rect(0.0, 0.0, 800.0, 600.0)
        );
    }

    #[test]
    fn a_root_keeps_its_margin_and_fixed_size_within_the_window() {
        let root = fixed(40.0, 20.0).margin(10u32).width(300).height(900);
        assert_eq!(
            root_rect(&root, rect(0.0, 0.0, 800.0, 600.0)),
            rect(10.0, 10.0, 300.0, 580.0)
        );
    }
}
