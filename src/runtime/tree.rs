use crate::geometry::Rect;
use crate::id::Id;
use crate::widget::{LayoutContext, PaintContext, Widget};

/// Paints widget and eveyrthing below it. Parents are painted before children
pub(crate) fn paint_tree(
    widget: &dyn Widget,
    id: Id,
    rect: Rect,
    layout_cx: &mut LayoutContext,
    paint_cx: &mut PaintContext<'_>,
) {
    paint_cx.set_id(id);
    widget.paint(paint_cx, rect);

    let rects = widget.arrange(layout_cx, rect);
    debug_assert_eq!(rects.len(), widget.children().len());

    for (index, (child, child_rect)) in widget.children().iter().zip(rects).enumerate() {
        paint_tree(
            child.as_ref(),
            id.child(index),
            child_rect,
            layout_cx,
            paint_cx,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw_queue::DrawQueue;
    use crate::geometry::{Constraints, Size};
    use crate::input::HitMap;
    use crate::input::Mouse;
    use crate::input::Pointer;
    use crate::layout::{Align, Justify};
    use crate::store::Store;
    use crate::test_util::{FakeText, rect};
    use crate::text::TextMeasurer;
    use crate::widget::Column;
    use crate::widget::Row;
    use std::cell::RefCell;
    use std::rc::Rc;

    type Log = Rc<RefCell<Vec<(Id, Rect)>>>;

    struct Probe {
        size: Size,
        log: Log,
    }

    impl Widget for Probe {
        fn measure(&self, _cx: &mut LayoutContext, constraints: Constraints) -> Size {
            constraints.constrain(self.size)
        }
        fn paint(&self, cx: &mut PaintContext<'_>, rect: Rect) {
            self.log.borrow_mut().push((cx.id(), rect));
        }
    }

    #[test]
    fn paints_every_widget_with_its_own_id_and_rect_in_order() {
        let log: Log = Rc::new(RefCell::new(Vec::new()));
        let probe = |width: f32, height: f32| Probe {
            size: Size { width, height },
            log: log.clone(),
        };

        let tree = Row::new()
            .gap(10.0)
            .align(Align::Start)
            .justify(Justify::Start)
            .child(probe(30.0, 20.0))
            .child(
                Column::new()
                    .gap(5.0)
                    .align(Align::Start)
                    .justify(Justify::Start)
                    .child(probe(40.0, 10.0))
                    .child(probe(40.0, 15.0)),
            );

        let mut store = Store::new();
        let pointer = Pointer::default();
        let mouse = Mouse::default();
        let mut hit_map = HitMap::default();
        let mut draw_queue = DrawQueue::default();
        let mut paint_cx = PaintContext::new(
            &mut store,
            &pointer,
            &mouse,
            &mut hit_map,
            &mut draw_queue,
            0.016,
        );

        let root = Id::new("root");
        paint_tree(
            &tree,
            root,
            rect(0.0, 0.0, 300.0, 100.0),
            &mut LayoutContext::new(&mut FakeText::new()),
            &mut paint_cx,
        );

        // Row:    A at x = 0; the column at x = 30 + 10 = 40, 40 wide, 10 + 5 + 15 = 30 tall.
        // Column: B at y = 0; C at y = 10 + 5 = 15.
        let column = root.child(1);
        assert_eq!(
            *log.borrow(),
            vec![
                (root.child(0), rect(0.0, 0.0, 30.0, 20.0)),
                (column.child(0), rect(40.0, 0.0, 40.0, 10.0)),
                (column.child(1), rect(40.0, 15.0, 40.0, 15.0)),
            ]
        );
    }
}
