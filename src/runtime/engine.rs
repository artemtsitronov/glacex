use std::cell::RefCell;
use std::collections::HashSet;
use std::time::Duration;

use super::tree::paint_tree;
use crate::Interaction;
use crate::draw_queue::DrawQueue;
use crate::geometry::{Point, Rect, Size};
use crate::id::Id;
use crate::input::HitMap;
use crate::input::Mouse;
use crate::input::Pointer;
use crate::store::Store;
use crate::text::TextMeasurer;
use crate::widget::{FrameInfo, LayoutContext, PaintContext, Widget, root_rect};

const ROOT: Id = Id::new("root");

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FrameRequest {
    /// Paint again immediately (ex. animations)
    pub wants_frame: bool,
    /// Paint again after a duration of time (ex. blinking cursor)
    pub wake_after: Option<Duration>,
}

/// Everything that survives between frames
#[derive(Default)]
pub(crate) struct Engine {
    pointer: Pointer,
    mouse: Mouse,
    hit_map: HitMap,
    hidden_ids: Vec<Id>,
    draw_queue: DrawQueue,
}

impl Engine {
    pub(crate) fn paint_frame(
        &mut self,
        root: &dyn Widget,
        store: &RefCell<Store>,
        window: Size,
        text: &mut dyn TextMeasurer,
        frame_info: FrameInfo,
    ) -> FrameRequest {
        self.draw_queue.clear();

        let mut next_hit_map = HitMap::new();
        let mut store = store.borrow_mut();
        let mut paint_context = PaintContext::new(
            &mut store,
            &self.pointer,
            &self.mouse,
            &mut next_hit_map,
            &mut self.draw_queue,
            frame_info,
        );

        let window = Rect {
            origin: Point { x: 0.0, y: 0.0 },
            size: window,
        };
        let area = root_rect(root, window);
        paint_tree(
            root,
            ROOT,
            area,
            &mut LayoutContext::new(text, frame_info.theme),
            &mut paint_context,
        );

        let request = FrameRequest {
            wants_frame: paint_context.wants_frame || !self.mouse.events().is_empty(),
            wake_after: paint_context.wake_after,
        };
        let hidden_ids = std::mem::take(&mut paint_context.hidden_ids);
        let disabled_ids = std::mem::take(&mut paint_context.disabled_ids);

        let live: HashSet<Id> = next_hit_map
            .ids()
            .chain(hidden_ids.iter().copied())
            .collect();
        store.retain_type::<Interaction>(|id| live.contains(&id));

        self.hit_map = next_hit_map;
        self.hidden_ids = hidden_ids;
        self.pointer
            .set_disabled(disabled_ids.into_iter().collect());
        self.mouse.end_frame();
        request
    }

    pub(crate) fn begin_frame(&mut self, store: &mut Store) {
        self.pointer.update(&self.mouse, &self.hit_map);
        for id in self.hit_map.ids() {
            let interaction = self.pointer.interaction(id, &self.mouse);
            let interaction = if self.pointer.is_disabled(id) {
                interaction.as_disabled()
            } else {
                interaction
            };
            *store.get_or_insert_with(id, Interaction::default) = interaction;
        }
        for id in &self.hidden_ids {
            *store.get_or_insert_with(*id, Interaction::default) = Interaction::default();
        }
    }

    pub(crate) fn mouse_mut(&mut self) -> &mut Mouse {
        &mut self.mouse
    }

    pub(crate) fn draw_queue(&self) -> &DrawQueue {
        &self.draw_queue
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Theme;
    use crate::advanced::Capabilities;
    use crate::geometry::Constraints;
    use crate::input::Interaction;
    use crate::test_util::{FakeText, fixed};
    use crate::widget::{Button, Checkbox, CheckboxState};
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use std::time::Instant;

    type Seen = Rc<RefCell<Vec<Interaction>>>;

    /// Fills the whole window and records the Interaction it gets each frame.
    struct Spy {
        seen: Seen,
    }

    impl Widget for Spy {
        fn measure(&self, _context: &mut LayoutContext, constraints: Constraints) -> Size {
            constraints.max
        }
        fn paint(&self, context: &mut PaintContext<'_>, rect: Rect) {
            let interaction = context.interaction(rect);
            self.seen.borrow_mut().push(interaction);
        }
    }

    impl Capabilities for Spy {}

    /// Records the id the framework paints it under.
    struct IdSpy {
        explicit: Option<Id>,
        seen: Rc<Cell<Option<Id>>>,
    }

    impl Widget for IdSpy {
        fn measure(&self, _context: &mut LayoutContext, constraints: Constraints) -> Size {
            constraints.max
        }
        fn paint(&self, context: &mut PaintContext<'_>, _rect: Rect) {
            self.seen.set(Some(context.id()));
        }
    }

    impl Capabilities for IdSpy {
        fn explicit_id(&self) -> Option<Id> {
            self.explicit
        }
    }

    /// Writes a state while painting.
    struct Writer;

    impl Widget for Writer {
        fn measure(&self, _context: &mut LayoutContext, constraints: Constraints) -> Size {
            constraints.max
        }
        fn paint(&self, context: &mut PaintContext<'_>, _rect: Rect) {
            *context.state_or_init(|| 0i32) += 7;
        }
    }

    impl Capabilities for Writer {}

    const WINDOW: Size = Size {
        width: 50.0,
        height: 50.0,
    };

    fn spy() -> (Spy, Seen) {
        let seen: Seen = Rc::new(RefCell::new(Vec::new()));
        (Spy { seen: seen.clone() }, seen)
    }

    fn run_frame(engine: &mut Engine, spy: &Spy) {
        let mut store = RefCell::from(Store::default());
        engine.begin_frame(store.get_mut());
        engine.paint_frame(
            spy,
            &store,
            WINDOW,
            &mut FakeText::new(),
            FrameInfo {
                delta_time: 0.016,
                scale_factor: 1.0,
                theme: Theme::default(),
            },
        );
    }

    #[test]
    fn hover_shows_up_one_frame_late() {
        let (spy, seen) = spy();
        let mut engine = Engine::default();
        engine.mouse.move_to(Point { x: 10.0, y: 10.0 });

        run_frame(&mut engine, &spy);
        run_frame(&mut engine, &spy);

        let seen = seen.borrow();
        assert!(!seen[0].hovered()); // no hit map yet
        assert!(seen[1].hovered()); // frame 1 filled it
    }

    #[test]
    fn a_click_lasts_exactly_one_frame() {
        let (spy, seen) = spy();
        let mut engine = Engine::default();
        let now = Instant::now();
        engine.mouse.move_to(Point { x: 10.0, y: 10.0 });

        run_frame(&mut engine, &spy); // 0: hit map gets filled
        engine.mouse.set_left(true, now);
        run_frame(&mut engine, &spy); // 1: pressed
        engine.mouse.set_left(false, now);
        run_frame(&mut engine, &spy); // 2: released on the same widget
        run_frame(&mut engine, &spy); // 3: nothing happens any more

        let seen = seen.borrow();
        assert!(seen[1].pressed() && !seen[1].clicked());
        assert!(seen[2].clicked());
        assert!(!seen[3].clicked());
    }

    #[test]
    fn a_frame_that_consumed_mouse_events_asks_for_one_more() {
        let (spy, _) = spy();
        let mut engine = Engine::default();
        engine.mouse.set_left(true, Instant::now());
        let mut store = RefCell::from(Store::default());

        engine.begin_frame(store.get_mut());
        let first = engine.paint_frame(
            &spy,
            &store,
            WINDOW,
            &mut FakeText::new(),
            FrameInfo {
                delta_time: 0.016,
                scale_factor: 1.0,
                theme: Theme::default(),
            },
        );
        assert!(first.wants_frame);

        engine.begin_frame(store.get_mut());
        let second = engine.paint_frame(
            &spy,
            &store,
            WINDOW,
            &mut FakeText::new(),
            FrameInfo {
                delta_time: 0.016,
                scale_factor: 1.0,
                theme: Theme::default(),
            },
        );
        assert!(!second.wants_frame);
    }

    #[test]
    fn painting_writes_into_the_store_it_was_given() {
        let mut store = RefCell::new(Store::default());
        let mut engine = Engine::default();

        engine.begin_frame(store.get_mut());
        engine.paint_frame(
            &Writer,
            &store,
            WINDOW,
            &mut FakeText::new(),
            FrameInfo {
                delta_time: 0.016,
                scale_factor: 1.0,
                theme: Theme::default(),
            },
        );

        assert_eq!(store.borrow_mut().get::<i32>(ROOT), Some(&mut 7));
    }

    #[test]
    fn interactions_of_widgets_that_left_the_tree_are_dropped() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let spy = |name| IdSpy {
            explicit: Some(Id::new(name)),
            seen: Rc::new(Cell::new(None)),
        };
        let (a, b) = (spy("a"), spy("b"));

        for root in [&a, &a, &b, &b] {
            engine.begin_frame(&mut store.borrow_mut());
            engine.paint_frame(
                root,
                &store,
                WINDOW,
                &mut FakeText::new(),
                FrameInfo {
                    delta_time: 0.016,
                    scale_factor: 1.0,
                    theme: Theme::default(),
                },
            );
        }

        let mut store = store.borrow_mut();
        assert!(store.get::<Interaction>(Id::new("a")).is_none());
        assert!(store.get::<Interaction>(Id::new("b")).is_some());
    }

    #[test]
    fn an_explicit_id_replaces_the_positional_one() {
        let seen = Rc::new(Cell::new(None));
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();

        let plain = IdSpy {
            explicit: None,
            seen: seen.clone(),
        };
        engine.begin_frame(&mut store.borrow_mut());
        engine.paint_frame(
            &plain,
            &store,
            WINDOW,
            &mut FakeText::new(),
            FrameInfo {
                delta_time: 0.016,
                scale_factor: 1.0,
                theme: Theme::default(),
            },
        );
        assert_eq!(seen.get(), Some(ROOT));

        let named = IdSpy {
            explicit: Some(Id::new("x")),
            seen: seen.clone(),
        };
        engine.begin_frame(&mut store.borrow_mut());
        engine.paint_frame(
            &named,
            &store,
            WINDOW,
            &mut FakeText::new(),
            FrameInfo {
                delta_time: 0.016,
                scale_factor: 1.0,
                theme: Theme::default(),
            },
        );
        assert_eq!(seen.get(), Some(Id::new("x")));
    }

    #[test]
    fn one_warm_up_frame_makes_explicit_ids_readable_before_the_first_update() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let named = IdSpy {
            explicit: Some(Id::new("x")),
            seen: Rc::new(Cell::new(None)),
        };

        engine.paint_frame(
            &named,
            &store,
            WINDOW,
            &mut FakeText::new(),
            FrameInfo {
                delta_time: 0.0,
                scale_factor: 1.0,
                theme: Theme::default(),
            },
        );
        engine.begin_frame(&mut store.borrow_mut());

        assert!(
            store
                .borrow_mut()
                .get::<Interaction>(Id::new("x"))
                .is_some()
        );
    }

    fn frame_with(engine: &mut Engine, store: &RefCell<Store>, root: &dyn Widget) {
        engine.begin_frame(&mut store.borrow_mut());
        engine.paint_frame(
            root,
            store,
            WINDOW,
            &mut FakeText::new(),
            FrameInfo {
                delta_time: 0.016,
                scale_factor: 1.0,
                theme: Theme::default(),
            },
        );
    }

    #[test]
    fn a_hidden_widget_keeps_a_default_interaction_instead_of_its_last_one() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        engine.mouse.move_to(Point { x: 10.0, y: 10.0 });
        let shown = fixed(50.0, 50.0).id("x");
        let hidden = fixed(50.0, 50.0).id("x").visible(false);

        frame_with(&mut engine, &store, &shown);
        frame_with(&mut engine, &store, &shown);
        let hovered = *store.borrow_mut().get::<Interaction>(Id::new("x")).unwrap();
        assert!(hovered.hovered());

        frame_with(&mut engine, &store, &hidden);
        frame_with(&mut engine, &store, &hidden);
        assert_eq!(
            store.borrow_mut().get::<Interaction>(Id::new("x")),
            Some(&mut Interaction::default())
        );
    }

    fn click(engine: &mut Engine, store: &RefCell<Store>, root: &dyn Widget) {
        let now = Instant::now();
        engine.mouse.set_left(true, now);
        frame_with(engine, store, root);
        engine.mouse.set_left(false, now);
        frame_with(engine, store, root);
    }

    fn interaction_of(store: &RefCell<Store>, name: &'static str) -> Interaction {
        *store
            .borrow_mut()
            .get::<Interaction>(Id::new(name))
            .unwrap()
    }

    #[test]
    fn a_disabled_button_is_hovered_but_never_pressed_or_clicked() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        engine.mouse.move_to(Point { x: 10.0, y: 10.0 });
        let button = Button::new("save").id("save").disabled(true);
        frame_with(&mut engine, &store, &button);

        engine.mouse.set_left(true, Instant::now());
        frame_with(&mut engine, &store, &button);
        let held = interaction_of(&store, "save");
        assert!(held.hovered() && !held.pressed());

        engine.mouse.set_left(false, Instant::now());
        frame_with(&mut engine, &store, &button);
        let released = interaction_of(&store, "save");
        assert!(released.hovered() && !released.clicked());
    }

    #[test]
    fn a_disabled_checkbox_never_toggles_and_toggles_again_once_enabled() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        engine.mouse.move_to(Point { x: 10.0, y: 10.0 });
        let checked = |store: &RefCell<Store>| {
            store
                .borrow_mut()
                .get::<CheckboxState>(Id::new("box"))
                .unwrap()
                .checked()
        };

        let disabled = Checkbox::new().id("box").disabled(true);
        frame_with(&mut engine, &store, &disabled);
        click(&mut engine, &store, &disabled);
        assert!(!checked(&store));

        let enabled = Checkbox::new().id("box");
        frame_with(&mut engine, &store, &enabled);
        click(&mut engine, &store, &enabled);
        assert!(checked(&store));
        assert!(interaction_of(&store, "box").clicked());
    }

    #[test]
    fn a_press_that_started_while_disabled_does_not_click_after_enabling() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        engine.mouse.move_to(Point { x: 10.0, y: 10.0 });
        let disabled = Checkbox::new().id("box").disabled(true);
        let enabled = Checkbox::new().id("box");
        frame_with(&mut engine, &store, &disabled);

        engine.mouse.set_left(true, Instant::now());
        frame_with(&mut engine, &store, &disabled);
        engine.mouse.set_left(false, Instant::now());
        frame_with(&mut engine, &store, &enabled);

        let checked = store
            .borrow_mut()
            .get::<CheckboxState>(Id::new("box"))
            .unwrap()
            .checked();
        assert!(!checked);
    }
}
