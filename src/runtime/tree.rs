#[cfg(feature = "accessibility")]
use crate::accessibility::Parent;
use crate::geometry::{Rect, snap_rect_to_device_pixels};
use crate::id::Id;
use crate::widget::{LayoutContext, PaintContext, Widget};

struct Overlay<'a> {
    widget: &'a dyn Widget,
    id: Id,
    rect: Rect,
    disabled: bool,
    #[cfg(debug_assertions)]
    place: Vec<usize>,
    #[cfg(feature = "accessibility")]
    accessibility_parent: Option<Parent>,
}

pub(crate) fn paint_tree(
    widget: &dyn Widget,
    id: Id,
    rect: Rect,
    layout_context: &mut LayoutContext,
    paint_context: &mut PaintContext<'_>,
) {
    let mut overlays = Vec::new();
    paint_widget(
        widget,
        id,
        rect,
        layout_context,
        paint_context,
        &mut overlays,
    );
    paint_overlays(overlays, layout_context, paint_context);
}

fn paint_overlays(
    overlays: Vec<Overlay<'_>>,
    layout_context: &mut LayoutContext,
    paint_context: &mut PaintContext<'_>,
) {
    for overlay in overlays {
        paint_context.enter_layer_above();
        paint_context.set_disabled(overlay.disabled);
        #[cfg(debug_assertions)]
        paint_context.explicit_ids.go_to(overlay.place);
        #[cfg(feature = "accessibility")]
        paint_context.close_node(overlay.accessibility_parent);
        if !overlay.widget.is_absent() && overlay.widget.layout_props().visible {
            let id = overlay.widget.explicit_id().unwrap_or(overlay.id);
            paint_context.cover_below(id, overlay.rect);
        }
        let mut nested = Vec::new();
        paint_widget(
            overlay.widget,
            overlay.id,
            overlay.rect,
            layout_context,
            paint_context,
            &mut nested,
        );
        paint_overlays(nested, layout_context, paint_context);
    }
}

fn paint_widget<'a>(
    widget: &'a dyn Widget,
    id: Id,
    rect: Rect,
    layout_context: &mut LayoutContext,
    paint_context: &mut PaintContext<'_>,
    overlays: &mut Vec<Overlay<'a>>,
) {
    if widget.is_absent() {
        return;
    }
    let explicit = widget.explicit_id();
    let id = explicit.unwrap_or(id);
    paint_context.keep_live(id);

    if !widget.layout_props().visible {
        keep_hidden_subtree(widget, id, paint_context);
        return;
    }

    let inherited_disabled = paint_context.is_disabled();
    paint_context.set_disabled(inherited_disabled || widget.is_disabled());

    let rect = snap_rect_to_device_pixels(rect, paint_context.scale_factor());
    #[cfg(debug_assertions)]
    if explicit.is_some() {
        paint_context.explicit_ids.declare(id, Some(rect));
    }
    let rects = widget.arrange(layout_context, rect);
    debug_assert_eq!(rects.len(), widget.children().len());

    let ancestors = paint_context.ancestors();
    paint_context.begin_widget(id);
    #[cfg(debug_assertions)]
    paint_context.limit_by(&widget.layout_props());
    let focusable = widget.is_focusable();
    if focusable {
        paint_context.declare_focusable(widget.is_default_focused());
    }
    if explicit.is_some() || focusable {
        paint_context.register_hit(rect);
    }
    widget.paint(paint_context, rect);
    paint_context.finish_font_paint(layout_context);
    paint_context.finish_widget(rect, focusable);
    #[cfg(feature = "accessibility")]
    let accessibility_parent = paint_context.open_node(widget, rect);
    let child_offset = paint_context.take_child_offset();
    let above_children = paint_context.take_above_children();
    let raised_children = paint_context.take_raised_children();

    let saved = paint_context.clip();
    if let Some(rect) = paint_context.take_child_clip() {
        paint_context.set_clip(Some(match saved {
            Some(saved) => saved.intersect(rect).unwrap_or(Rect::default()),
            None => rect,
        }));
    }
    for (index, (child, child_rect)) in widget.children().iter().zip(rects).enumerate() {
        let child_rect = child_rect.translate(child_offset);

        #[cfg(debug_assertions)]
        paint_context.explicit_ids.enter(index);
        let child_id = widget.child_id(id, index);
        if raised_children.contains(&index) {
            overlays.push(Overlay {
                widget: child.as_ref(),
                id: child_id,
                rect: child_rect,
                disabled: paint_context.is_disabled(),
                #[cfg(debug_assertions)]
                place: paint_context.explicit_ids.place_in_tree(),
                #[cfg(feature = "accessibility")]
                accessibility_parent: paint_context.node_parent(),
            });
        } else {
            paint_widget(
                child.as_ref(),
                child_id,
                child_rect,
                layout_context,
                paint_context,
                overlays,
            );
        }
        #[cfg(debug_assertions)]
        paint_context.explicit_ids.leave();
    }
    #[cfg(feature = "accessibility")]
    paint_context.close_node(accessibility_parent);
    paint_context.set_clip(saved);
    paint_context.paint_above_children(above_children);
    paint_context.set_ancestors(ancestors);
    paint_context.set_disabled(inherited_disabled);
}

fn keep_hidden_subtree(widget: &dyn Widget, id: Id, paint_context: &mut PaintContext<'_>) {
    if widget.is_absent() {
        return;
    }
    paint_context.keep_live(id);
    if widget.explicit_id().is_some() {
        paint_context.keep_hidden(id);
        #[cfg(debug_assertions)]
        paint_context.explicit_ids.declare(id, None);
    } else {
        paint_context.forget_interaction(id);
    }
    for (index, child) in widget.children().iter().enumerate() {
        let child_id = child.explicit_id().unwrap_or(widget.child_id(id, index));
        #[cfg(debug_assertions)]
        paint_context.explicit_ids.enter(index);
        keep_hidden_subtree(child.as_ref(), child_id, paint_context);
        #[cfg(debug_assertions)]
        paint_context.explicit_ids.leave();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Theme;
    use crate::advanced::Capabilities;
    use crate::draw_queue::{DrawElement, DrawQueue};
    use crate::geometry::{Constraints, Size};
    use crate::input::{HitMap, Mouse, Pointer};
    use crate::layout::{Align, Justify};
    use crate::store::Store;
    use crate::test_util::{FakeText, rect};
    use crate::widget::FrameInfo;
    use crate::widget::Row;
    use crate::widget::{Button, Column};
    use std::cell::RefCell;
    use std::rc::Rc;

    type Log = Rc<RefCell<Vec<(Id, Rect)>>>;

    struct Probe {
        size: Size,
        log: Log,
    }

    impl Widget for Probe {
        fn measure(&self, _context: &mut LayoutContext, constraints: Constraints) -> Size {
            constraints.constrain(self.size)
        }
        fn paint(&self, context: &mut PaintContext<'_>, rect: Rect) {
            self.log.borrow_mut().push((context.id(), rect));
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
            .gap(10)
            .align(Align::Start)
            .justify(Justify::Start)
            .child(probe(30.0, 20.0))
            .child(
                Column::new()
                    .gap(5)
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
                delta_time: 0.016,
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
                delta_time: 0.016,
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

    struct DisabledProbe {
        seen: Rc<RefCell<Vec<bool>>>,
    }

    impl Widget for DisabledProbe {
        fn measure(&self, _context: &mut LayoutContext, constraints: Constraints) -> Size {
            constraints.constrain(Size {
                width: 10.0,
                height: 10.0,
            })
        }

        fn paint(&self, context: &mut PaintContext<'_>, _rect: Rect) {
            self.seen.borrow_mut().push(context.is_disabled());
        }
    }

    impl Capabilities for DisabledProbe {}

    fn paint_into(root: &dyn Widget, draw_queue: &mut DrawQueue) {
        let mut store = Store::default();
        let pointer = Pointer::default();
        let mouse = Mouse::default();
        let mut hit_map = HitMap::default();
        let mut paint_context = PaintContext::new(
            &mut store,
            &pointer,
            &mouse,
            &mut hit_map,
            draw_queue,
            FrameInfo {
                delta_time: 0.016,
                scale_factor: 1.0,
                theme: Theme::default(),
            },
        );
        paint_tree(
            root,
            Id::new("root"),
            rect(0.0, 0.0, 300.0, 100.0),
            &mut LayoutContext::new(&mut FakeText::new(), Theme::default()),
            &mut paint_context,
        );
    }

    #[test]
    fn a_disabled_ancestor_disables_every_descendant_and_nothing_beside_it() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let tree = Row::new()
            .child(
                Column::new()
                    .disabled(true)
                    .child(Column::new().child(DisabledProbe { seen: seen.clone() })),
            )
            .child(DisabledProbe { seen: seen.clone() });

        paint_into(&tree, &mut DrawQueue::default());

        assert_eq!(*seen.borrow(), vec![true, false]);
    }

    #[test]
    fn a_label_inside_a_disabled_column_uses_the_disabled_text_colour() {
        let theme = Theme::default();
        let tree = Row::new()
            .child(Column::new().disabled(true).child("dimmed"))
            .child("normal");
        let mut draw_queue = DrawQueue::default();

        paint_into(&tree, &mut draw_queue);

        let colours: Vec<_> = draw_queue
            .iter()
            .filter_map(|(_, element)| match element {
                DrawElement::Text(text) => Some((text.text.clone(), text.style.color)),
                DrawElement::Shape(_) => None,
            })
            .collect();
        assert_eq!(
            colours,
            vec![
                ("dimmed".to_string(), Some(theme.disabled_text)),
                ("normal".to_string(), Some(theme.text_primary)),
            ]
        );
    }

    fn painted_ids(tree: &dyn Widget, log: &Log) -> Vec<Id> {
        log.borrow_mut().clear();
        paint_into(tree, &mut DrawQueue::default());
        log.borrow().iter().map(|(id, _)| *id).collect()
    }

    #[test]
    fn siblings_keep_their_positional_ids_around_a_none() {
        let log: Log = Rc::new(RefCell::new(Vec::new()));
        let probe = || Probe {
            size: Size {
                width: 10.0,
                height: 10.0,
            },
            log: log.clone(),
        };
        let tree = |middle: Option<Probe>| Row::new().child(probe()).child(middle).child(probe());
        let root = Id::new("root");

        assert_eq!(
            painted_ids(&tree(Some(probe())), &log),
            vec![root.child(0), root.child(1), root.child(2)]
        );
        assert_eq!(
            painted_ids(&tree(None), &log),
            vec![root.child(0), root.child(2)]
        );
        assert_eq!(
            painted_ids(
                &Row::new().child(probe()).child(probe()).child(probe()),
                &log
            ),
            vec![root.child(0), root.child(1), root.child(2)]
        );
    }

    #[test]
    fn none_and_unit_draw_nothing() {
        let tree = Row::new()
            .child(None::<Button>)
            .child(())
            .child(Some(Button::new("shown")));
        let mut draw_queue = DrawQueue::default();
        paint_into(&tree, &mut draw_queue);
        let mut only_button = DrawQueue::default();
        paint_into(&Row::new().child(Button::new("shown")), &mut only_button);
        assert_eq!(draw_queue.iter().count(), only_button.iter().count());
    }

    struct Named {
        name: &'static str,
        log: Log,
    }

    impl Widget for Named {
        fn measure(&self, _context: &mut LayoutContext, constraints: Constraints) -> Size {
            constraints.constrain(Size {
                width: 10.0,
                height: 10.0,
            })
        }

        fn paint(&self, context: &mut PaintContext<'_>, rect: Rect) {
            self.log.borrow_mut().push((context.id(), rect));
        }
    }

    impl Capabilities for Named {
        fn explicit_id(&self) -> Option<Id> {
            Some(Id::new(self.name))
        }
    }

    fn list_probes(log: &Log, count: usize) -> impl Iterator<Item = Probe> {
        let log = log.clone();
        (0..count).map(move |_| Probe {
            size: Size {
                width: 10.0,
                height: 10.0,
            },
            log: log.clone(),
        })
    }

    #[test]
    fn the_sibling_after_a_children_list_keeps_its_id_whatever_the_list_holds() {
        let log: Log = Rc::new(RefCell::new(Vec::new()));
        let root = Id::new("root");
        for count in [0, 1, 3] {
            let tree = Row::new()
                .children(list_probes(&log, count))
                .child(Named {
                    name: "after",
                    log: log.clone(),
                })
                .child(list_probes(&log, 1).next());
            let ids = painted_ids(&tree, &log);
            assert_eq!(ids[count..], [Id::new("after"), root.child(2)]);
        }
    }

    #[test]
    fn items_in_a_children_list_are_indexed_within_the_list() {
        let log: Log = Rc::new(RefCell::new(Vec::new()));
        let root = Id::new("root");
        let tree = Row::new()
            .children(list_probes(&log, 1))
            .children(list_probes(&log, 3))
            .child(list_probes(&log, 1).next());
        let list = root.child(1);
        assert_eq!(
            painted_ids(&tree, &log),
            vec![
                root.child(0).child(0),
                list.child(0),
                list.child(1),
                list.child(2),
                root.child(2),
            ]
        );
    }

    #[test]
    fn explicit_ids_inside_a_children_list_are_unaffected() {
        let log: Log = Rc::new(RefCell::new(Vec::new()));
        let named = |name| Named {
            name,
            log: log.clone(),
        };
        let tree = Row::new()
            .child(list_probes(&log, 1).next())
            .children([named("first"), named("second")]);
        assert_eq!(
            painted_ids(&tree, &log)[1..],
            [Id::new("first"), Id::new("second")]
        );
    }
}
