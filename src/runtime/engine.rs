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
use crate::input::{Focus, FocusRequest, InputSnapshot, Keyboard};
use crate::store::Store;
use crate::text::TextMeasurer;
use crate::widget::{ClickAction, FrameInfo, LayoutContext, PaintContext, Widget, root_rect};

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
    keyboard: Keyboard,
    focus: Focus,
    focus_requests: Vec<FocusRequest>,
    click_actions: Vec<(Id, ClickAction)>,
    #[cfg(feature = "accessibility")]
    accessibility: crate::accessibility::Accessibility,
    #[cfg(debug_assertions)]
    warned_focus_ids: HashSet<Id>,
    #[cfg(debug_assertions)]
    warned_ids: HashSet<Id>,
    #[cfg(all(test, debug_assertions))]
    warnings: Vec<String>,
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
        paint_context.set_focus(&self.focus);
        #[cfg(feature = "accessibility")]
        {
            paint_context.accessibility = self.accessibility.start_nodes();
        }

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
        paint_context.draw_focus_ring(window);

        let had_input = !self.mouse.events().is_empty() || !self.keyboard.events().is_empty();
        #[cfg(feature = "accessibility")]
        let had_input = had_input || self.accessibility.take_had_actions();
        let mut request = FrameRequest {
            wants_frame: paint_context.wants_frame || had_input,
            wake_after: paint_context.wake_after,
        };
        let hidden_ids = std::mem::take(&mut paint_context.hidden_ids);
        let disabled_ids = std::mem::take(&mut paint_context.disabled_ids);
        let focus_frame = std::mem::take(&mut paint_context.focus_frame);
        self.click_actions = std::mem::take(&mut paint_context.click_actions);
        #[cfg(feature = "accessibility")]
        let nodes = paint_context.accessibility.take();
        #[cfg(debug_assertions)]
        let duplicates = std::mem::take(&mut paint_context.explicit_ids.duplicates);
        let live: HashSet<Id> = std::mem::take(&mut paint_context.live_ids)
            .into_iter()
            .collect();
        store.retain_ids(|id| live.contains(&id));

        self.hit_map = next_hit_map;
        self.hidden_ids = hidden_ids;
        self.pointer
            .set_disabled(disabled_ids.into_iter().collect());
        self.mouse.end_frame();
        self.keyboard.end_frame();

        let focused_while_painting = self.focus.focused();
        let ring_while_painting =
            focused_while_painting.is_some_and(|id| self.focus.shows_ring(id));
        self.focus.end_frame(focus_frame);
        for focus_request in std::mem::take(&mut self.focus_requests) {
            if let Err(id) = self.focus.request(focus_request) {
                self.warn_not_focusable(id);
            }
        }
        let focused = self.focus.focused();
        request.wants_frame |= focused != focused_while_painting
            || focused.is_some_and(|id| self.focus.shows_ring(id)) != ring_while_painting;
        #[cfg(feature = "accessibility")]
        self.accessibility.finish(nodes, focused);
        #[cfg(debug_assertions)]
        for duplicate in duplicates {
            if self.warned_ids.insert(duplicate.id) {
                let warning = duplicate.warning();
                eprintln!("{warning}");
                #[cfg(test)]
                self.warnings.push(warning);
            }
        }
        request
    }

    #[cfg(debug_assertions)]
    fn warn_not_focusable(&mut self, id: Id) {
        if self.warned_focus_ids.insert(id) {
            let warning = format!(
                "glacex: ui.focus({id:?}) was ignored: no visible, enabled, focusable widget has that id"
            );
            eprintln!("{warning}");
            #[cfg(test)]
            self.warnings.push(warning);
        }
    }

    #[cfg(not(debug_assertions))]
    fn warn_not_focusable(&mut self, _id: Id) {}

    pub(crate) fn begin_frame(&mut self, store: &mut Store) {
        self.pointer.update(&self.mouse, &self.hit_map);
        self.focus.begin_frame();
        #[cfg(feature = "accessibility")]
        for action in self.accessibility.take_actions() {
            let _ = match action {
                crate::accessibility::Action::Focus(id) => {
                    self.focus.request(FocusRequest::Focus(id))
                }
                crate::accessibility::Action::Click(id) => {
                    self.focus.click(id);
                    Ok(())
                }
            };
        }
        self.focus
            .update(&self.mouse, &self.hit_map, &self.keyboard);
        for id in self.hit_map.ids().chain(self.hit_map.clipped_ids()) {
            let interaction = self
                .pointer
                .interaction(id, &self.mouse)
                .with_activation(self.focus.activation(id));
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
        for (id, action) in std::mem::take(&mut self.click_actions) {
            if store
                .get::<Interaction>(id)
                .is_some_and(|interaction| interaction.clicked())
            {
                action(store, id);
            }
        }
    }

    pub(crate) fn input_snapshot(&self) -> InputSnapshot {
        InputSnapshot {
            focused: self.focus.focused(),
            modifiers: self.keyboard.modifiers(),
            pressed: self.keyboard.pressed_keys().collect(),
            held: self.keyboard.held_keys().collect(),
        }
    }

    pub(crate) fn request_focus(&mut self, requests: Vec<FocusRequest>) {
        self.focus_requests.extend(requests);
    }

    pub(crate) fn cancel_input(&mut self) {
        self.mouse.cancel();
        self.keyboard.cancel();
    }

    pub(crate) fn keyboard_mut(&mut self) -> &mut Keyboard {
        &mut self.keyboard
    }

    #[cfg(feature = "accessibility")]
    pub(crate) fn accessibility_mut(&mut self) -> &mut crate::accessibility::Accessibility {
        &mut self.accessibility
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
    use crate::Ui;
    use crate::advanced::Capabilities;
    use crate::geometry::Constraints;
    use crate::id::IntoId;
    use crate::input::Interaction;
    use crate::test_util::{FakeText, fixed};
    use crate::widget::{Button, Checkbox, CheckboxState, Column};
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

    #[test]
    fn a_positional_widget_hidden_while_hovered_is_not_hovered_when_shown_again() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        engine.mouse.move_to(Point { x: 10.0, y: 10.0 });
        let tree = |visible: bool| Column::new().child(fixed(50.0, 50.0).visible(visible));
        let id = ROOT.child(0);
        let hovered = |store: &RefCell<Store>| {
            store
                .borrow_mut()
                .get::<Interaction>(id)
                .is_some_and(|interaction| interaction.hovered())
        };

        frame_with(&mut engine, &store, &tree(true));
        frame_with(&mut engine, &store, &tree(true));
        engine.begin_frame(&mut store.borrow_mut());
        assert!(hovered(&store));

        frame_with(&mut engine, &store, &tree(false));
        frame_with(&mut engine, &store, &tree(false));
        engine.begin_frame(&mut store.borrow_mut());
        assert!(!hovered(&store));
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

    fn checkbox_state(store: &RefCell<Store>, id: Id) -> Option<bool> {
        store
            .borrow_mut()
            .get::<CheckboxState>(id)
            .map(|state| state.checked())
    }

    fn check(store: &RefCell<Store>, id: Id) {
        store
            .borrow_mut()
            .get::<CheckboxState>(id)
            .unwrap()
            .set_checked(true);
    }

    #[test]
    fn a_widget_that_becomes_none_loses_its_state_and_comes_back_fresh() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let tree = |shown: bool| Column::new().child(shown.then(|| Checkbox::new().id("box")));
        let id = Id::new("box");

        frame_with(&mut engine, &store, &tree(true));
        check(&store, id);
        frame_with(&mut engine, &store, &tree(true));
        assert_eq!(checkbox_state(&store, id), Some(true));
        assert!(store.borrow_mut().get::<Interaction>(id).is_some());

        frame_with(&mut engine, &store, &tree(false));
        assert_eq!(checkbox_state(&store, id), None);
        assert!(store.borrow_mut().get::<Interaction>(id).is_none());

        frame_with(&mut engine, &store, &tree(true));
        assert_eq!(checkbox_state(&store, id), Some(false));
    }

    #[test]
    fn a_hidden_widget_keeps_its_state_whether_its_id_is_positional_or_explicit() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let tree = |visible: bool| {
            Column::new()
                .child(Checkbox::new().visible(visible))
                .child(Checkbox::new().id("named").visible(visible))
        };
        let positional = ROOT.child(0);
        let explicit = Id::new("named");

        frame_with(&mut engine, &store, &tree(true));
        check(&store, positional);
        check(&store, explicit);
        for _ in 0..3 {
            frame_with(&mut engine, &store, &tree(false));
        }
        assert_eq!(checkbox_state(&store, positional), Some(true));
        assert_eq!(checkbox_state(&store, explicit), Some(true));
    }

    #[test]
    fn a_hidden_subtree_keeps_the_state_of_every_descendant() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let tree = |visible: bool| {
            Column::new().child(
                Column::new()
                    .visible(visible)
                    .child(Column::new().child(Checkbox::new()))
                    .child(Checkbox::new().id("deep")),
            )
        };
        let positional = ROOT.child(0).child(0).child(0);
        let explicit = Id::new("deep");

        frame_with(&mut engine, &store, &tree(true));
        check(&store, positional);
        check(&store, explicit);
        for _ in 0..3 {
            frame_with(&mut engine, &store, &tree(false));
        }
        assert_eq!(checkbox_state(&store, positional), Some(true));
        assert_eq!(checkbox_state(&store, explicit), Some(true));
    }

    struct ClipAway {
        children: Vec<Box<dyn Widget>>,
        clipped: bool,
    }

    impl Widget for ClipAway {
        fn measure(&self, _context: &mut LayoutContext, constraints: Constraints) -> Size {
            constraints.max
        }

        fn paint(&self, context: &mut PaintContext<'_>, _rect: Rect) {
            if self.clipped {
                context.clip_children(Rect::new(1000.0, 1000.0, 1.0, 1.0));
            }
        }

        fn children(&self) -> &[Box<dyn Widget>] {
            &self.children
        }

        fn arrange(&self, _context: &mut LayoutContext, rect: Rect) -> Vec<Rect> {
            vec![rect]
        }
    }

    impl Capabilities for ClipAway {}

    #[test]
    fn a_clipped_away_child_keeps_its_state_and_interaction() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let tree = |clipped: bool| ClipAway {
            children: vec![Box::new(Checkbox::new().id("box"))],
            clipped,
        };
        let id = Id::new("box");

        frame_with(&mut engine, &store, &tree(false));
        frame_with(&mut engine, &store, &tree(false));
        check(&store, id);
        for _ in 0..3 {
            frame_with(&mut engine, &store, &tree(true));
        }
        assert!(!engine.hit_map.ids().any(|hit| hit == id));
        assert_eq!(checkbox_state(&store, id), Some(true));
        assert!(store.borrow_mut().get::<Interaction>(id).is_some());
    }

    #[test]
    fn removing_an_item_from_a_children_list_drops_only_that_items_state() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let tree = |items: &[usize]| {
            Column::new()
                .children(items.iter().map(|&item| Checkbox::new().id(("item", item))))
                .child(Checkbox::new())
        };
        let item = |index: usize| ("item", index).into_id();
        let after = ROOT.child(1);

        frame_with(&mut engine, &store, &tree(&[0, 1, 2]));
        for id in [item(0), item(1), item(2), after] {
            check(&store, id);
        }
        frame_with(&mut engine, &store, &tree(&[0, 2]));

        assert_eq!(checkbox_state(&store, item(0)), Some(true));
        assert_eq!(checkbox_state(&store, item(1)), None);
        assert_eq!(checkbox_state(&store, item(2)), Some(true));
        assert_eq!(checkbox_state(&store, after), Some(true));
    }

    fn update_then_paint(engine: &mut Engine, ui: &mut Ui, root: &dyn Widget, checked: bool) {
        engine.begin_frame(ui.store.get_mut());
        ui.expect::<Interaction>("box");
        ui.expect::<CheckboxState>("box").set_checked(checked);
        engine.paint_frame(
            root,
            &ui.store,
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
    fn state_is_collected_only_after_paint_so_update_can_still_read_it() {
        let mut ui = Ui::default();
        let mut engine = Engine::default();
        let with_box = Column::new().child(Checkbox::new().id("box"));

        frame_with(&mut engine, &ui.store, &with_box);
        update_then_paint(&mut engine, &mut ui, &with_box, true);
        assert!(ui.expect::<CheckboxState>("box").checked());

        update_then_paint(&mut engine, &mut ui, &Column::new(), false);
        assert!(ui.state::<CheckboxState>("box").is_none());
        assert!(ui.state::<Interaction>("box").is_none());
    }

    #[cfg(any(debug_assertions, feature = "strict"))]
    #[test]
    #[should_panic(expected = "with id")]
    fn expect_on_a_collected_id_panics_like_an_unknown_id() {
        let mut ui = Ui::default();
        let mut engine = Engine::default();
        frame_with(&mut engine, &ui.store, &Checkbox::new().id("box"));
        frame_with(&mut engine, &ui.store, &Column::new());
        ui.expect::<CheckboxState>("box");
    }

    #[cfg(debug_assertions)]
    #[test]
    fn two_widgets_with_one_explicit_id_produce_one_warning_naming_both() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let tree = Column::new()
            .child(fixed(10.0, 10.0))
            .child(Column::new().child(fixed(20.0, 20.0).id("same")))
            .child(fixed(30.0, 30.0).id("same").visible(false));

        frame_with(&mut engine, &store, &tree);
        frame_with(&mut engine, &store, &tree);

        assert_eq!(engine.warnings.len(), 1);
        let warning = &engine.warnings[0];
        assert!(warning.contains("the explicit id \"same\" in one frame"));
        assert!(warning.contains("the one at root › child 1 › child 0 (20×20 at 0, "));
        assert!(warning.contains("the hidden one at root › child 2"));
    }

    #[cfg(debug_assertions)]
    #[test]
    fn unique_absent_or_successive_ids_produce_no_warning() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let tree = |second: Option<Checkbox>| {
            Column::new()
                .child(Checkbox::new().id("one"))
                .child(second)
                .child(Checkbox::new().id("two"))
        };

        frame_with(&mut engine, &store, &tree(None));
        frame_with(&mut engine, &store, &tree(None));
        frame_with(&mut engine, &store, &Checkbox::new().id("one"));
        assert!(engine.warnings.is_empty());

        frame_with(&mut engine, &store, &tree(Some(Checkbox::new().id("one"))));
        assert_eq!(engine.warnings.len(), 1);
    }
}
