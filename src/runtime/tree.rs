use crate::Interaction;
use crate::geometry::{Point, Rect, snap_rect_to_device_pixels};
use crate::id::Id;
use crate::store::Store;
use crate::widget::{LayoutContext, PaintContext, Widget};

/// Paints widget and eveyrthing below it. Parents are painted before children
pub(crate) fn paint_tree(
    widget: &dyn Widget,
    id: Id,
    rect: Rect,
    layout_cx: &mut LayoutContext,
    paint_cx: &mut PaintContext<'_>,
) {
    let explicit = widget.explicit_id();
    let id = explicit.unwrap_or(id);

    let rect = snap_rect_to_device_pixels(rect, paint_cx.scale_factor());
    paint_cx.set_id(id);
    if explicit.is_some() {
        paint_cx.register_hit(rect);
    }
    widget.paint(paint_cx, rect);
    let [dx, dy] = paint_cx.take_child_offset();

    let rects = widget.arrange(layout_cx, rect);
    debug_assert_eq!(rects.len(), widget.children().len());

    for (index, (child, child_rect)) in widget.children().iter().zip(rects).enumerate() {
        let child_rect = Rect {
            origin: Point {
                x: child_rect.origin.x + dx,
                y: child_rect.origin.y + dy,
            },
            size: child_rect.size,
        };

        paint_tree(
            child.as_ref(),
            id.child(index),
            child_rect,
            layout_cx,
            paint_cx,
        );
    }
}

/// Registers what the app can look up by name, without layout or painting.
pub(crate) fn declare_tree(widget: &dyn Widget, id: Id, store: &mut Store) {
    let explicit = widget.explicit_id();
    let id = explicit.unwrap_or(id);
    if explicit.is_some() {
        store.get_or_insert_with(id, Interaction::default);
    }
    for (index, child) in widget.children().iter().enumerate() {
        declare_tree(child.as_ref(), id.child(index), store);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Theme;
    use crate::draw_queue::DrawQueue;
    use crate::geometry::{Constraints, Size};
    use crate::input::{HitMap, Mouse, Pointer};
    use crate::layout::{Align, Justify};
    use crate::store::Store;
    use crate::test_util::{FakeText, rect};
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
            1.0,
            Theme::default(),
        );

        let root = Id::new("root");
        paint_tree(
            &tree,
            root,
            rect(0.0, 0.0, 300.0, 100.0),
            &mut LayoutContext::new(&mut FakeText::new(), Theme::default()),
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

    #[test]
    fn widgets_receive_rects_snapped_to_device_pixels() {
        let log: Log = Rc::new(RefCell::new(Vec::new()));
        let probe = Probe {
            size: Size {
                width: 20.2,
                height: 7.1,
            },
            log: log.clone(),
        };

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
            2.0, // scale factor,
            Theme::default(),
        );

        let root = Id::new("root");
        paint_tree(
            &probe,
            root,
            rect(10.3, 4.8, 20.2, 7.1),
            &mut LayoutContext::new(&mut FakeText::new(), Theme::default()),
            &mut paint_cx,
        );

        assert_eq!(*log.borrow(), vec![(root, rect(10.5, 5.0, 20.5, 7.5))]);
    }
}
