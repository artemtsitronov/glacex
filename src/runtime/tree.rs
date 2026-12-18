use crate::geometry::{Point, Rect, snap_rect_to_device_pixels};
use crate::id::Id;
use crate::widget::{LayoutContext, PaintContext, Widget};

pub(crate) fn paint_tree(
    widget: &dyn Widget,
    id: Id,
    rect: Rect,
    layout_context: &mut LayoutContext,
    paint_context: &mut PaintContext<'_>,
) {
    let explicit = widget.explicit_id();
    let id = explicit.unwrap_or(id);

    if !widget.layout_props().visible {
        keep_hidden_subtree(widget, id, paint_context);
        return;
    }

    let rect = snap_rect_to_device_pixels(rect, paint_context.scale_factor());
    paint_context.set_id(id);
    if explicit.is_some() {
        paint_context.register_hit(rect);
    }
    widget.paint(paint_context, rect);
    let [dx, dy] = paint_context.take_child_offset();

    let rects = widget.arrange(layout_context, rect);
    debug_assert_eq!(rects.len(), widget.children().len());

    let saved = paint_context.clip();
    if let Some(rect) = paint_context.take_child_clip() {
        paint_context.set_clip(Some(match saved {
            Some(s) => s.intersect(rect).unwrap_or(Rect::default()),
            None => rect,
        }));
    }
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
            layout_context,
            paint_context,
        );
    }
    paint_context.set_clip(saved);
}

fn keep_hidden_subtree(widget: &dyn Widget, id: Id, paint_context: &mut PaintContext<'_>) {
    if widget.explicit_id().is_some() {
        paint_context.keep_hidden(id);
    }
    for (index, child) in widget.children().iter().enumerate() {
        let child_id = child.explicit_id().unwrap_or(id.child(index));
        keep_hidden_subtree(child.as_ref(), child_id, paint_context);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::advanced::Capabilities;
    use crate::draw_queue::DrawQueue;
    use crate::geometry::{Constraints, Size};
    use crate::input::{HitMap, Mouse, Pointer};
    use crate::layout::{Align, Justify};
    use crate::store::Store;
    use crate::test_util::{FakeText, rect};
    use crate::widget::Column;
    use crate::widget::Row;
    use crate::{FrameInfo, Theme};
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

    impl Capabilities for Probe {}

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

        let mut store = Store::default();
        let pointer = Pointer::default();
        let mouse = Mouse::default();
        let mut hit_map = HitMap::default();
        let mut draw_queue = DrawQueue::default();
        let mut paint_context = PaintContext::new(
            &mut store,
            &pointer,
            &mouse,
            &mut hit_map,
            &mut draw_queue,
            FrameInfo {
                dt: 0.016,
                scale_factor: 1.0,
                theme: Theme::default(),
            },
        );

        let root = Id::new("root");
        paint_tree(
            &tree,
            root,
            rect(0.0, 0.0, 300.0, 100.0),
            &mut LayoutContext::new(&mut FakeText::new(), Theme::default()),
            &mut paint_context,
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

        let mut store = Store::default();
        let pointer = Pointer::default();
        let mouse = Mouse::default();
        let mut hit_map = HitMap::default();
        let mut draw_queue = DrawQueue::default();
        let mut paint_context = PaintContext::new(
            &mut store,
            &pointer,
            &mouse,
            &mut hit_map,
            &mut draw_queue,
            FrameInfo {
                dt: 0.016,
                scale_factor: 2.0,
                theme: Theme::default(),
            },
        );

        let root = Id::new("root");
        paint_tree(
            &probe,
            root,
            rect(10.3, 4.8, 20.2, 7.1),
            &mut LayoutContext::new(&mut FakeText::new(), Theme::default()),
            &mut paint_context,
        );

        assert_eq!(*log.borrow(), vec![(root, rect(10.5, 5.0, 20.5, 7.5))]);
    }
}
