use std::cell::RefCell;
use std::collections::HashSet;
use std::time::{Duration, Instant};

use super::tree::paint_tree;
use crate::Interaction;
use crate::clipboard::Clipboard;
use crate::draw_queue::DrawQueue;
use crate::geometry::{Point, Rect, Size};
use crate::id::Id;
use crate::input::HitMap;
use crate::input::Mouse;
use crate::input::Pointer;
use crate::input::{
    Focus, FocusRequest, InputMethodEvent, InputSnapshot, Key, Keyboard, MouseButton, Platform,
};
use crate::runtime::input_method::CompositionTarget;
use crate::store::Store;
use crate::style::CursorIcon;
use crate::text::TextMeasurer;
use crate::widget::{
    ClickAction, EditContext, FieldStep, FindTextField, FrameInfo, LayoutContext, PaintContext,
    Widget, root_rect,
};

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
    text_fields: Vec<(Id, FindTextField)>,
    edited_fields: Vec<(Id, FindTextField)>,
    waiting_fields: Vec<(Id, FindTextField)>,
    paste_wake: Option<Duration>,
    cursor_icon: CursorIcon,
    window_inactive: bool,
    lost_window_focus: bool,
    composition_area: Option<(Id, Rect)>,
    #[cfg(feature = "accessibility")]
    accessibility: crate::accessibility::Accessibility,
    #[cfg(debug_assertions)]
    warned_focus_ids: HashSet<Id>,
    #[cfg(debug_assertions)]
    warned_cursor_ids: HashSet<Id>,
    #[cfg(debug_assertions)]
    warned_scroll_ids: HashSet<Id>,
    #[cfg(debug_assertions)]
    warned_name_ids: HashSet<Id>,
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
        paint_context.window_inactive = self.window_inactive;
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

        let had_input = !self.mouse.events().is_empty() || self.keyboard.has_events();
        #[cfg(feature = "accessibility")]
        let had_input = had_input || self.accessibility.take_had_actions();
        let mut request = FrameRequest {
            wants_frame: paint_context.wants_frame || had_input,
            wake_after: [paint_context.wake_after, self.paste_wake]
                .into_iter()
                .flatten()
                .min(),
        };
        let hidden_ids = std::mem::take(&mut paint_context.hidden_ids);
        let disabled_ids = std::mem::take(&mut paint_context.disabled_ids);
        let focus_frame = std::mem::take(&mut paint_context.focus_frame);
        self.click_actions = std::mem::take(&mut paint_context.click_actions);
        let text_fields = std::mem::take(&mut paint_context.text_fields);
        self.composition_area = paint_context.composition_area.take();
        let previous_fields = std::mem::replace(&mut self.text_fields, text_fields);
        let cursor_icons = std::mem::take(&mut paint_context.cursor_icons);
        #[cfg(debug_assertions)]
        let unreachable_cursors = std::mem::take(&mut paint_context.unreachable_cursors);
        #[cfg(debug_assertions)]
        let unscrollable_views = std::mem::take(&mut paint_context.unscrollable_views);
        #[cfg(debug_assertions)]
        let unnamed_fields = std::mem::take(&mut paint_context.unnamed_fields);
        #[cfg(feature = "accessibility")]
        let nodes = paint_context.accessibility.take();
        #[cfg(debug_assertions)]
        let duplicates = std::mem::take(&mut paint_context.explicit_ids.duplicates);
        let live: HashSet<Id> = std::mem::take(&mut paint_context.live_ids)
            .into_iter()
            .collect();
        store.retain_ids(|id| live.contains(&id));

        self.hit_map = next_hit_map;
        self.cursor_icon = self
            .pointer
            .cursor_target(&self.hit_map, &self.mouse)
            .innermost_first()
            .find_map(|target| {
                cursor_icons
                    .iter()
                    .rev()
                    .find(|(id, _)| *id == target)
                    .map(|(_, icon)| *icon)
            })
            .unwrap_or_default();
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
        let hidden_fields = previous_fields.into_iter().filter(|(id, _)| {
            self.focus.finishes_composition(*id)
                && !self.text_fields.iter().any(|(shown, _)| shown == id)
        });
        let hidden_fields: Vec<_> = hidden_fields.collect();
        self.text_fields.extend(hidden_fields);
        let focused = self.focus.focused();
        request.wants_frame |= self.focus.wants_reveal()
            || self.pointer.has_disabled_press()
            || self.pointer.hover_is_outdated(&self.hit_map, &self.mouse)
            || focused != focused_while_painting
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
        #[cfg(debug_assertions)]
        for (id, path) in unreachable_cursors {
            if self.warned_cursor_ids.insert(id) {
                let warning = format!(
                    "glacex: set_cursor_icon was ignored for the widget at {path}: it has no id and registered no interaction this frame, so the pointer can't find it. Call context.interaction(rect) or give it an id."
                );
                eprintln!("{warning}");
                #[cfg(test)]
                self.warnings.push(warning);
            }
        }
        #[cfg(debug_assertions)]
        for (id, path) in unscrollable_views {
            if self.warned_scroll_ids.insert(id) {
                let warning = format!(
                    "glacex: the ScrollView at {path} can never scroll: it sits inside another ScrollView that gives it unlimited space, so it is always as big as its content. Give it a fixed size on its scroll axis."
                );
                eprintln!("{warning}");
                #[cfg(test)]
                self.warnings.push(warning);
            }
        }
        #[cfg(debug_assertions)]
        for (id, path) in unnamed_fields {
            if self.warned_name_ids.insert(id) {
                log::warn!(
                    "glacex: the text field at {path} has no name for screen readers. Give it an accessibility_label or a placeholder."
                );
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
        self.pointer
            .set_shift_held(self.keyboard.modifiers().shift());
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
                crate::accessibility::Action::Text(id, request) => {
                    self.focus.request_text(id, request);
                    Ok(())
                }
                crate::accessibility::Action::ScrollIntoView(id) => {
                    self.focus.scroll_into_view(id);
                    Ok(())
                }
                crate::accessibility::Action::Scroll(id, axis, movement) => {
                    self.focus.scroll(id, axis, movement);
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

    pub(crate) fn edit_text(
        &mut self,
        store: &mut Store,
        clipboard: &mut dyn Clipboard,
        text: &mut dyn TextMeasurer,
        now: Instant,
    ) {
        for (id, find) in self.edited_fields.drain(..) {
            if let Some(field) = find(store, id) {
                field.clear_events();
            }
        }
        if std::mem::replace(&mut self.lost_window_focus, self.window_inactive) {
            clipboard.forget_primary();
        }
        let is_dragging = self.mouse.is_held(MouseButton::Left);
        let waiting = self.stop_or_shorten_waits(store, now);
        for (id, find) in &self.text_fields {
            let presses = self.focus.taken_presses(*id, 0);
            let cancelled = self.focus.left_key(*id, Key::Escape);
            let has_events =
                (0..=presses.len()).any(|index| self.focus.field_events(*id, index).count() > 0);
            if presses.is_empty() && !cancelled && !has_events && !waiting.contains(id) {
                continue;
            }
            let Some(field) = find(store, *id) else {
                continue;
            };
            self.edited_fields.push((*id, *find));
            field.set_time(now);
            if cancelled {
                field.cancel();
            }
            let mut context = EditContext {
                platform: Platform::CURRENT,
                font_system: text.font_system(),
                clipboard,
            };
            field.resume(is_dragging, &mut context);
            for index in 0..=presses.len() {
                for input in self.focus.field_events(*id, index) {
                    field.take(FieldStep::Input(input.clone()), is_dragging, &mut context);
                }
                if let Some(press) = presses.get(index) {
                    field.take(FieldStep::Press(press.clone()), is_dragging, &mut context);
                }
            }
            if field.is_waiting() {
                self.waiting_fields.push((*id, *find));
            }
            if Platform::CURRENT == Platform::Linux {
                field.publish_selection(is_dragging, clipboard);
            }
        }
        self.focus.clear_field_events();
        let is_waiting = !self.waiting_fields.is_empty();
        self.paste_wake = is_waiting.then(|| clipboard.busy_for(now));
    }

    fn stop_or_shorten_waits(&mut self, store: &mut Store, now: Instant) -> Vec<Id> {
        let waiting = std::mem::take(&mut self.waiting_fields);
        let mut gave_up = false;
        for (id, find) in &waiting {
            let is_shown = self.text_fields.iter().any(|(shown, _)| shown == id);
            if let Some(field) = find(store, *id) {
                gave_up |= field.gives_up(now);
                if !is_shown || self.pointer.is_disabled(*id) {
                    field.stop_waiting();
                }
            }
        }
        if gave_up {
            for (id, find) in &waiting {
                if let Some(field) = find(store, *id) {
                    field.drop_queued_pastes(Platform::CURRENT);
                }
            }
        }
        waiting.into_iter().map(|(id, _)| id).collect()
    }

    pub(crate) fn cursor_icon(&self) -> CursorIcon {
        self.cursor_icon
    }

    pub(crate) fn composition_target(&self) -> Option<CompositionTarget> {
        let (field, area) = self.composition_area?;
        let is_active = !self.window_inactive && self.focus.focused() == Some(field);
        is_active.then(|| CompositionTarget {
            field,
            finished_compositions: self.focus.finished_compositions(),
            area,
        })
    }

    pub(crate) fn input_snapshot(&self) -> InputSnapshot {
        InputSnapshot {
            focused: self.focus.focused(),
            modifiers: self.keyboard.modifiers(),
            pressed: self.focus.untaken_keys().collect(),
            released: self.focus.released_keys().to_vec(),
            held: if self.focus.is_composing() {
                Vec::new()
            } else {
                self.keyboard.held_keys().collect()
            },
        }
    }

    pub(crate) fn request_focus(&mut self, requests: Vec<FocusRequest>) {
        self.focus_requests.extend(requests);
    }

    pub(crate) fn set_window_active(&mut self, active: bool) {
        self.window_inactive = !active;
        if !active {
            self.lost_window_focus = true;
            self.cancel_input();
            self.keyboard_mut()
                .push_input_method(InputMethodEvent::WindowDeactivated);
        }
    }

    pub(crate) fn cancel_input(&mut self) {
        self.mouse.cancel();
        self.keyboard_mut().cancel();
    }

    pub(crate) fn keyboard_mut(&mut self) -> &mut Keyboard {
        self.keyboard.set_mouse_events(self.mouse.events().len());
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

    pub(crate) fn clear_draw_queue(&mut self) {
        self.draw_queue.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Theme;
    use crate::Ui;
    use crate::advanced::{Capabilities, State, Widget as WidgetDerive, take_pending_change};
    use crate::clipboard::SlowClipboard;
    use crate::geometry::Constraints;
    use crate::id::IntoId;
    use crate::input::Interaction;
    use crate::runtime::input_method::{InputMethod, InputMethodStep};
    use crate::test_util::{FakeText, fixed};
    use crate::widget::{Button, Checkbox, CheckboxState, Column};
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use std::time::Instant;

    use crate::draw_queue::DrawElement;
    use crate::geometry::PathShape;
    use crate::input::{Key, KeyPress, Modifiers, ScrollRoom};
    use crate::layout::{Align, Justify, LayoutProps};
    use crate::style::Stateful;
    use crate::widget::{
        ButtonStyle, CheckboxStyle, Label, Row, ScrollView, ScrollViewState, TextField, TextInput,
        TextInputState,
    };
    use winit::event::Ime;
    use winit::keyboard::{Key as WindowKey, KeyCode, ModifiersState, NamedKey, PhysicalKey};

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
        assert!(seen[1].held() && !seen[1].clicked());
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
        assert!(held.hovered() && !held.held());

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

    #[derive(Default)]
    struct Layered {
        children: Vec<Box<dyn Widget>>,
        rects: Vec<Rect>,
        raised: Vec<usize>,
        clips: bool,
        disabled: bool,
    }

    impl Layered {
        fn child(mut self, rect: Rect, child: impl Widget + 'static) -> Self {
            self.children.push(Box::new(child));
            self.rects.push(rect);
            self
        }

        fn overlay(mut self, rect: Rect, child: impl Widget + 'static) -> Self {
            self.raised.push(self.children.len());
            self.child(rect, child)
        }
    }

    impl Widget for Layered {
        fn measure(&self, _context: &mut LayoutContext, constraints: Constraints) -> Size {
            constraints.max
        }

        fn paint(&self, context: &mut PaintContext<'_>, rect: Rect) {
            if self.clips {
                context.clip_children(rect);
            }
            for index in &self.raised {
                context.raise_child(*index);
            }
        }

        fn children(&self) -> &[Box<dyn Widget>] {
            &self.children
        }

        fn arrange(&self, _context: &mut LayoutContext, _rect: Rect) -> Vec<Rect> {
            self.rects.clone()
        }
    }

    impl Capabilities for Layered {
        fn is_disabled(&self) -> bool {
            self.disabled
        }
    }

    const TOP: Rect = area(0.0);
    const BOTTOM: Rect = area(30.0);

    const fn area(y: f32) -> Rect {
        Rect {
            origin: Point { x: 0.0, y },
            size: Size {
                width: 50.0,
                height: 20.0,
            },
        }
    }

    fn text_layers(engine: &Engine) -> Vec<(String, usize)> {
        let texts = engine.draw_queue.iter().filter_map(|(layer, element)| {
            let DrawElement::Text(text) = element else {
                return None;
            };
            Some((text.text.clone(), layer.0))
        });
        texts.collect()
    }

    #[test]
    fn an_overlay_is_above_later_widgets_and_free_of_its_parents_clip() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let clipped = Layered {
            clips: true,
            ..Layered::default()
        };
        let tree = Layered::default()
            .child(TOP, clipped.overlay(BOTTOM, Checkbox::new().id("over")))
            .child(BOTTOM, Checkbox::new().id("under"));
        engine.mouse.move_to(Point { x: 5.0, y: 35.0 });
        frame_with(&mut engine, &store, &tree);
        click(&mut engine, &store, &tree);
        assert_eq!(checkbox_state(&store, Id::new("over")), Some(true));
        assert_eq!(checkbox_state(&store, Id::new("under")), Some(false));
        assert!(!interaction_of(&store, "under").hovered());
        let levels: HashSet<usize> = engine.draw_queue.iter().map(|(layer, _)| layer.0).collect();
        assert_eq!(levels, HashSet::from([0, 1]));
    }

    #[test]
    fn each_overlay_gets_its_own_level_with_its_nested_ones_right_above_it() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let menu = Layered::default()
            .overlay(TOP, "submenu")
            .child(TOP, "menu");
        let tree = Layered::default()
            .overlay(TOP, menu)
            .overlay(TOP, "dialog")
            .child(TOP, "page");
        frame_with(&mut engine, &store, &tree);
        let expected = [("page", 0), ("menu", 1), ("submenu", 2), ("dialog", 3)];
        assert_eq!(
            text_layers(&engine),
            expected.map(|(text, level)| (text.to_string(), level))
        );
    }

    #[test]
    fn the_wheel_over_an_overlay_never_scrolls_the_view_it_belongs_to() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let content = Layered::default().overlay(BOTTOM, Checkbox::new().id("over"));
        let tree = ScrollView::new(Column::new().height(500).child(content)).id("view");
        for (y, scrolls) in [(40.0, false), (10.0, true)] {
            engine.mouse.move_to(Point { x: 5.0, y });
            frame_with(&mut engine, &store, &tree);
            engine.mouse.add_wheel(Point { x: 0.0, y: -10.0 });
            for _ in 0..5 {
                frame_with(&mut engine, &store, &tree);
            }
            let offset = scroll_state(&store).offset().y;
            assert_eq!(offset > 0.0, scrolls, "{y}");
        }
    }

    #[test]
    fn only_a_visible_overlay_stops_clicks_on_its_empty_parts() {
        for (visible, reaches_below) in [(true, false), (false, true)] {
            let store = RefCell::new(Store::default());
            let mut engine = Engine::default();
            let tree = Layered::default()
                .overlay(TOP, Column::new().visible(visible))
                .child(TOP, Checkbox::new().id("under"));
            engine.mouse.move_to(Point { x: 5.0, y: 5.0 });
            frame_with(&mut engine, &store, &tree);
            click(&mut engine, &store, &tree);
            let checked = checkbox_state(&store, Id::new("under"));
            assert_eq!(checked, Some(reaches_below));
        }
    }

    #[test]
    fn an_overlay_keeps_its_place_in_the_tree() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        #[cfg(feature = "accessibility")]
        engine.accessibility.set_active(true);
        let parent = |disabled| Layered {
            disabled,
            ..Layered::default()
        };
        let tree = parent(false)
            .child(TOP, parent(true).overlay(TOP, Checkbox::new().id("off")))
            .overlay(BOTTOM, Checkbox::new().id("on"))
            .child(BOTTOM, Checkbox::new().id("on"));
        frame_with(&mut engine, &store, &tree);
        for (name, y, toggled) in [("off", 5.0, false), ("on", 35.0, true)] {
            engine.mouse.move_to(Point { x: 5.0, y });
            click(&mut engine, &store, &tree);
            assert_eq!(checkbox_state(&store, Id::new(name)), Some(toggled));
        }
        #[cfg(debug_assertions)]
        assert!(engine.warnings[0].contains("the one at root › child 1 "));
    }

    #[test]
    fn the_focus_ring_is_drawn_on_the_level_of_its_widget() {
        let ring_level = |tree: Layered| {
            let store = RefCell::new(Store::default());
            let mut engine = Engine::default();
            engine.request_focus(vec![FocusRequest::Focus(Id::new("a"))]);
            frame_with(&mut engine, &store, &tree);
            frame_with(&mut engine, &store, &tree);
            let color = Theme::default().focus_border;
            let shapes = engine.draw_queue.iter().filter_map(|(layer, element)| {
                let DrawElement::Shape(shape) = element else {
                    return None;
                };
                (shape.border.color == color).then_some(layer.0)
            });
            shapes.last()
        };
        let boxes = [(0, "a"), (1, "b")];
        let tree = |raised: usize| {
            let stack = Layered::default();
            boxes.into_iter().fold(stack, |stack, (index, name)| {
                let checkbox = Checkbox::new().id(name);
                if index == raised {
                    stack.overlay(TOP, checkbox)
                } else {
                    stack.child(TOP, checkbox)
                }
            })
        };
        assert_eq!(ring_level(tree(0)), Some(1));
        assert_eq!(ring_level(tree(1)), Some(0));
    }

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

    #[derive(State, Default)]
    pub struct RatingState {
        stars: u32,
        #[state(readonly)]
        changed: bool,
    }

    #[derive(WidgetDerive)]
    struct Rating {
        id: Option<Id>,
    }

    impl Widget for Rating {
        fn measure(&self, _context: &mut LayoutContext, constraints: Constraints) -> Size {
            constraints.max
        }

        fn paint(&self, context: &mut PaintContext<'_>, rect: Rect) {
            let changed = context.interaction(rect).clicked();
            let state = context.state_or_init(RatingState::default);
            state.changed = changed;
            if changed {
                state.stars += 1;
                context.request_frame();
            }
        }
    }

    #[test]
    fn a_readonly_flag_rewritten_on_every_paint_reports_a_user_change_for_one_frame() {
        let mut ui = Ui::default();
        let mut engine = Engine::default();
        let rating = Rating { id: None }.id("rating");
        let frame = |ui: &mut Ui, engine: &mut Engine, stars: Option<u32>| {
            engine.begin_frame(ui.store.get_mut());
            let _ = take_pending_change();
            let seen = ui.state::<RatingState>("rating").map(|state| {
                if let Some(stars) = stars {
                    state.set_stars(stars);
                }
                (state.stars(), state.changed())
            });
            let set_by_app = take_pending_change();
            let request = engine.paint_frame(
                &rating,
                &ui.store,
                WINDOW,
                &mut FakeText::new(),
                FrameInfo {
                    delta_time: 0.016,
                    scale_factor: 1.0,
                    theme: Theme::default(),
                },
            );
            assert!(!take_pending_change());
            (seen, set_by_app, request.wants_frame)
        };

        engine.mouse.move_to(Point { x: 10.0, y: 10.0 });
        for _ in 0..3 {
            frame(&mut ui, &mut engine, None);
        }
        let idle = frame(&mut ui, &mut engine, None);
        assert_eq!(idle, (Some((0, false)), false, false));

        engine.mouse.set_left(true, Instant::now());
        frame(&mut ui, &mut engine, None);
        engine.mouse.set_left(false, Instant::now());
        let clicked = frame(&mut ui, &mut engine, None);
        assert_eq!(clicked, (Some((0, false)), false, true));

        let reported = frame(&mut ui, &mut engine, None);
        assert_eq!(reported, (Some((1, true)), false, false));

        let after = frame(&mut ui, &mut engine, None);
        assert_eq!(after, (Some((1, false)), false, false));

        let set_by_app = frame(&mut ui, &mut engine, Some(5));
        assert_eq!(set_by_app, (Some((5, false)), true, false));
        let after_app = frame(&mut ui, &mut engine, None);
        assert_eq!(after_app, (Some((5, false)), false, false));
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

    fn press_key(engine: &mut Engine, key: NamedKey, code: KeyCode, repeat: bool) {
        engine.keyboard.press(
            PhysicalKey::Code(code),
            &WindowKey::Named(key),
            None,
            repeat,
        );
    }

    fn tab(engine: &mut Engine) {
        press_key(engine, NamedKey::Tab, KeyCode::Tab, false);
        engine.keyboard.release(PhysicalKey::Code(KeyCode::Tab));
    }

    fn shift_tab(engine: &mut Engine) {
        engine
            .keyboard
            .set_modifiers(Modifiers::from_window(ModifiersState::SHIFT));
        tab(engine);
        engine.keyboard.set_modifiers(Modifiers::default());
    }

    fn focused(engine: &Engine) -> Option<Id> {
        engine.focus.focused()
    }

    fn focus_ring(engine: &Engine) -> Option<Rect> {
        let theme = Theme::default();
        engine
            .draw_queue
            .iter()
            .filter_map(|(_, element)| match element {
                DrawElement::Shape(shape)
                    if shape.border.color == theme.focus_border
                        && shape.border.width == theme.metrics.focus_ring_width =>
                {
                    let PathShape::Rect(path) = shape.path.shape() else {
                        panic!("the focus ring is a rounded rect");
                    };
                    let bounds = path.rect();
                    Some(
                        Rect::new(
                            bounds.x0 as f32,
                            bounds.y0 as f32,
                            bounds.width() as f32,
                            bounds.height() as f32,
                        )
                        .inflate(shape.border.width),
                    )
                }
                _ => None,
            })
            .last()
    }

    fn move_to_second_box(engine: &mut Engine) {
        let size = Theme::default().metrics.checkbox_size;
        engine.mouse.move_to(Point {
            x: 5.0,
            y: size + 5.0,
        });
    }

    fn three_boxes(first: Checkbox, second: Checkbox, third: Checkbox) -> Column {
        Column::new()
            .align(Align::Start)
            .justify(Justify::Start)
            .gap(0)
            .child(first.id("a"))
            .child(second.id("b"))
            .child(third.id("c"))
    }

    #[test]
    fn tab_follows_tree_order_wraps_and_skips_what_cannot_take_focus() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let tree = Column::new()
            .child(Checkbox::new().id("a"))
            .child(Checkbox::new().disabled(true))
            .child(Checkbox::new().visible(false))
            .child(Checkbox::new().focusable(false))
            .child(Column::new().disabled(true).child(Checkbox::new()))
            .child("text")
            .child(Column::new().child(Checkbox::new().id("b")));
        let (a, b) = (Some(Id::new("a")), Some(Id::new("b")));
        frame_with(&mut engine, &store, &tree);

        for expected in [a, b, a] {
            tab(&mut engine);
            frame_with(&mut engine, &store, &tree);
            assert_eq!(focused(&engine), expected);
        }
        shift_tab(&mut engine);
        frame_with(&mut engine, &store, &tree);
        assert_eq!(focused(&engine), b);
    }

    #[test]
    fn tab_with_control_is_left_to_the_app() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let tree = Checkbox::new().id("a");
        frame_with(&mut engine, &store, &tree);
        engine
            .keyboard
            .set_modifiers(Modifiers::from_window(ModifiersState::CONTROL));
        tab(&mut engine);
        frame_with(&mut engine, &store, &tree);
        assert_eq!(focused(&engine), None);
    }

    #[test]
    fn losing_the_focused_widget_clears_focus_and_tab_continues_from_its_place() {
        let gone: [fn() -> Column; 4] = [
            || {
                Column::new()
                    .child(Checkbox::new().id("a"))
                    .child(None::<Checkbox>)
                    .child(Checkbox::new().id("c"))
            },
            || {
                three_boxes(
                    Checkbox::new(),
                    Checkbox::new().disabled(true),
                    Checkbox::new(),
                )
            },
            || {
                three_boxes(
                    Checkbox::new(),
                    Checkbox::new().visible(false),
                    Checkbox::new(),
                )
            },
            || {
                three_boxes(
                    Checkbox::new(),
                    Checkbox::new().focusable(false),
                    Checkbox::new(),
                )
            },
        ];
        for tree_without_b in gone {
            for (backward, expected) in [(false, "c"), (true, "a")] {
                let store = RefCell::new(Store::default());
                let mut engine = Engine::default();
                let all = three_boxes(Checkbox::new(), Checkbox::new(), Checkbox::new());
                frame_with(&mut engine, &store, &all);
                engine.request_focus(vec![FocusRequest::Focus(Id::new("b"))]);
                frame_with(&mut engine, &store, &all);
                assert_eq!(focused(&engine), Some(Id::new("b")));

                frame_with(&mut engine, &store, &tree_without_b());
                assert_eq!(focused(&engine), None);
                if backward {
                    shift_tab(&mut engine);
                } else {
                    tab(&mut engine);
                }
                frame_with(&mut engine, &store, &tree_without_b());
                assert_eq!(focused(&engine), Some(Id::new(expected)));
            }
        }
    }

    #[test]
    fn a_mouse_press_focuses_without_a_ring_and_a_press_elsewhere_clears_focus() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let tree = three_boxes(Checkbox::new(), Checkbox::new(), Checkbox::new());
        frame_with(&mut engine, &store, &tree);

        move_to_second_box(&mut engine);
        click(&mut engine, &store, &tree);
        frame_with(&mut engine, &store, &tree);
        assert_eq!(focused(&engine), Some(Id::new("b")));
        assert_eq!(focus_ring(&engine), None);

        tab(&mut engine);
        frame_with(&mut engine, &store, &tree);
        assert_eq!(focused(&engine), Some(Id::new("c")));
        assert!(focus_ring(&engine).is_some());

        engine.mouse.move_to(Point { x: 45.0, y: 45.0 });
        click(&mut engine, &store, &tree);
        assert_eq!(focused(&engine), None);
    }

    #[test]
    fn a_click_on_the_focused_widget_hides_its_ring_until_the_next_key() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let tree = three_boxes(Checkbox::new(), Checkbox::new(), Checkbox::new());
        let shows_ring = |engine: &mut Engine| {
            frame_with(engine, &store, &tree);
            focus_ring(engine).is_some()
        };
        shows_ring(&mut engine);
        move_to_second_box(&mut engine);
        for key in [NamedKey::Tab, NamedKey::ArrowDown, NamedKey::Space] {
            engine.request_focus(vec![FocusRequest::Focus(Id::new("b"))]);
            shows_ring(&mut engine);
            assert!(shows_ring(&mut engine));
            click(&mut engine, &store, &tree);
            assert!(!shows_ring(&mut engine));
            assert_eq!(focused(&engine), Some(Id::new("b")));
            press_key(&mut engine, key, KeyCode::F1, false);
            assert!(shows_ring(&mut engine), "{key:?}");
            engine.keyboard.release(PhysicalKey::Code(KeyCode::F1));
        }

        tab(&mut engine);
        assert!(shows_ring(&mut engine));
        engine.mouse.set_right(true);
        assert!(!shows_ring(&mut engine));
    }

    #[test]
    fn a_requested_focus_shows_the_ring_and_reaches_a_widget_added_in_the_same_frame() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        frame_with(&mut engine, &store, &Column::new());

        let tree = Column::new().child(Checkbox::new().id("late"));
        engine.request_focus(vec![FocusRequest::Focus(Id::new("late"))]);
        frame_with(&mut engine, &store, &tree);
        assert_eq!(focused(&engine), Some(Id::new("late")));
        frame_with(&mut engine, &store, &tree);
        assert!(focus_ring(&engine).is_some());
    }

    #[test]
    fn focusing_something_that_cannot_take_focus_keeps_the_current_focus() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let tree = three_boxes(
            Checkbox::new(),
            Checkbox::new().disabled(true),
            Checkbox::new(),
        );
        engine.request_focus(vec![FocusRequest::Focus(Id::new("a"))]);
        frame_with(&mut engine, &store, &tree);
        for _ in 0..2 {
            engine.request_focus(vec![FocusRequest::Focus(Id::new("b"))]);
            frame_with(&mut engine, &store, &tree);
        }
        assert_eq!(focused(&engine), Some(Id::new("a")));
        #[cfg(debug_assertions)]
        assert_eq!(engine.warnings.len(), 1);
    }

    #[test]
    fn default_focused_applies_once_in_tree_order_and_loses_to_a_request() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let tree = || {
            three_boxes(
                Checkbox::new(),
                Checkbox::new().default_focused(true),
                Checkbox::new().default_focused(true),
            )
        };
        frame_with(&mut engine, &store, &tree());
        assert_eq!(focused(&engine), Some(Id::new("b")));

        engine.request_focus(vec![FocusRequest::Blur]);
        frame_with(&mut engine, &store, &tree());
        frame_with(&mut engine, &store, &tree());
        assert_eq!(focused(&engine), None);

        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        engine.request_focus(vec![FocusRequest::Focus(Id::new("a"))]);
        frame_with(&mut engine, &store, &tree());
        assert_eq!(focused(&engine), Some(Id::new("a")));
    }

    #[test]
    fn the_ring_is_pulled_inside_the_window_and_the_clip() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let button = Button::new("wide enough to fill the window").id("a");
        engine.request_focus(vec![FocusRequest::Focus(Id::new("a"))]);
        frame_with(&mut engine, &store, &button);
        frame_with(&mut engine, &store, &button);
        let ring = focus_ring(&engine).unwrap();
        assert!(ring.x() >= 0.0 && ring.y() >= 0.0);
        assert!(ring.right() <= WINDOW.width && ring.bottom() <= WINDOW.height);

        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let clipped = |clipped| ClipAway {
            children: vec![Box::new(Checkbox::new().id("box"))],
            clipped,
        };
        engine.request_focus(vec![FocusRequest::Focus(Id::new("box"))]);
        frame_with(&mut engine, &store, &clipped(false));
        frame_with(&mut engine, &store, &clipped(true));
        assert_eq!(focused(&engine), Some(Id::new("box")));
        assert_eq!(focus_ring(&engine), None);
    }

    #[test]
    fn two_checkboxes_clicked_in_one_slow_frame_both_toggle() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let tree = three_boxes(Checkbox::new(), Checkbox::new(), Checkbox::new());
        frame_with(&mut engine, &store, &tree);
        let first = |engine: &mut Engine| engine.mouse.move_to(Point { x: 5.0, y: 5.0 });
        for move_to in [first, move_to_second_box] {
            move_to(&mut engine);
            engine.mouse.set_left(true, Instant::now());
            engine.mouse.set_left(false, Instant::now());
        }
        for clicked in [true, false] {
            frame_with(&mut engine, &store, &tree);
            for (name, toggled) in [("a", true), ("b", true), ("c", false)] {
                let was_clicked = interaction_of(&store, name).clicked();
                assert_eq!(was_clicked, clicked && toggled, "{name}");
                assert_eq!(checkbox_state(&store, Id::new(name)), Some(toggled));
            }
        }
    }

    #[test]
    fn enter_clicks_on_press_and_never_on_repeat() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let button = Button::new("save").id("save");
        engine.request_focus(vec![FocusRequest::Focus(Id::new("save"))]);
        frame_with(&mut engine, &store, &button);

        press_key(&mut engine, NamedKey::Enter, KeyCode::Enter, false);
        frame_with(&mut engine, &store, &button);
        assert!(interaction_of(&store, "save").clicked());

        press_key(&mut engine, NamedKey::Enter, KeyCode::Enter, true);
        frame_with(&mut engine, &store, &button);
        assert!(!interaction_of(&store, "save").clicked());
    }

    #[test]
    fn space_is_pressed_while_held_and_clicks_once_on_release() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let tree = Checkbox::new().id("box");
        engine.request_focus(vec![FocusRequest::Focus(Id::new("box"))]);
        frame_with(&mut engine, &store, &tree);

        press_key(&mut engine, NamedKey::Space, KeyCode::Space, false);
        frame_with(&mut engine, &store, &tree);
        press_key(&mut engine, NamedKey::Space, KeyCode::Space, true);
        frame_with(&mut engine, &store, &tree);
        let held = interaction_of(&store, "box");
        assert!(held.held() && !held.clicked());
        assert_eq!(checkbox_state(&store, Id::new("box")), Some(false));

        engine.keyboard.release(PhysicalKey::Code(KeyCode::Space));
        for _ in 0..3 {
            frame_with(&mut engine, &store, &tree);
            assert_eq!(checkbox_state(&store, Id::new("box")), Some(true));
        }
    }

    #[test]
    fn moving_focus_or_losing_the_window_cancels_a_held_space() {
        for loses_window in [false, true] {
            let store = RefCell::new(Store::default());
            let mut engine = Engine::default();
            let tree = three_boxes(Checkbox::new(), Checkbox::new(), Checkbox::new());
            engine.request_focus(vec![FocusRequest::Focus(Id::new("a"))]);
            frame_with(&mut engine, &store, &tree);
            press_key(&mut engine, NamedKey::Space, KeyCode::Space, false);
            if loses_window {
                engine.cancel_input();
            } else {
                tab(&mut engine);
            }
            engine.keyboard.release(PhysicalKey::Code(KeyCode::Space));
            frame_with(&mut engine, &store, &tree);
            for name in ["a", "b"] {
                assert_eq!(checkbox_state(&store, Id::new(name)), Some(false));
            }
            let expected = if loses_window { "a" } else { "b" };
            assert_eq!(focused(&engine), Some(Id::new(expected)));
        }
    }

    #[test]
    fn keys_in_one_frame_are_handled_in_order() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let tree = three_boxes(Checkbox::new(), Checkbox::new(), Checkbox::new());
        engine.request_focus(vec![FocusRequest::Focus(Id::new("a"))]);
        frame_with(&mut engine, &store, &tree);
        tab(&mut engine);
        press_key(&mut engine, NamedKey::Enter, KeyCode::Enter, false);
        frame_with(&mut engine, &store, &tree);
        assert_eq!(checkbox_state(&store, Id::new("a")), Some(false));
        assert_eq!(checkbox_state(&store, Id::new("b")), Some(true));
    }

    #[test]
    fn losing_the_window_drops_the_press_and_its_later_release() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        engine.mouse.move_to(Point { x: 10.0, y: 10.0 });
        let tree = Checkbox::new().id("box");
        frame_with(&mut engine, &store, &tree);
        engine.mouse.set_left(true, Instant::now());
        frame_with(&mut engine, &store, &tree);
        assert!(interaction_of(&store, "box").held());

        engine.cancel_input();
        frame_with(&mut engine, &store, &tree);
        assert!(!interaction_of(&store, "box").held());
        engine.mouse.set_left(false, Instant::now());
        frame_with(&mut engine, &store, &tree);
        assert_eq!(checkbox_state(&store, Id::new("box")), Some(false));
    }

    fn press_of(store: &RefCell<Store>, name: &'static str) -> [bool; 4] {
        let seen = interaction_of(store, name);
        [seen.pressed(), seen.held(), seen.released(), seen.clicked()]
    }

    #[test]
    fn enter_and_space_report_the_whole_press() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let tree = three_boxes(Checkbox::new(), Checkbox::new(), Checkbox::new());
        engine.request_focus(vec![FocusRequest::Focus(Id::new("a"))]);
        frame_with(&mut engine, &store, &tree);
        let mut expect = |change: &dyn Fn(&mut Engine), expected: [bool; 4]| {
            change(&mut engine);
            frame_with(&mut engine, &store, &tree);
            assert_eq!(press_of(&store, "a"), expected);
            assert_eq!(press_of(&store, "b"), [false; 4]);
        };
        let space = |engine: &mut Engine| {
            press_key(engine, NamedKey::Space, KeyCode::Space, false);
        };
        let release = |engine: &mut Engine| {
            engine.keyboard.release(PhysicalKey::Code(KeyCode::Space));
        };
        expect(
            &|engine| press_key(engine, NamedKey::Enter, KeyCode::Enter, false),
            [true, true, true, true],
        );
        expect(&|_| {}, [false; 4]);
        expect(&space, [true, true, false, false]);
        expect(
            &|engine| press_key(engine, NamedKey::Space, KeyCode::Space, true),
            [false, true, false, false],
        );
        expect(&release, [false, false, true, true]);
        expect(&|_| {}, [false; 4]);

        let interruptions: [&dyn Fn(&mut Engine); 2] = [&Engine::cancel_input, &tab];
        for interrupt in interruptions {
            expect(&space, [true, true, false, false]);
            expect(interrupt, [false, false, true, false]);
            expect(&release, [false; 4]);
        }
    }

    #[test]
    fn focus_moved_by_the_app_ends_a_held_space_in_the_next_frame() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let tree = three_boxes(Checkbox::new(), Checkbox::new(), Checkbox::new());
        engine.request_focus(vec![FocusRequest::Focus(Id::new("a"))]);
        frame_with(&mut engine, &store, &tree);
        press_key(&mut engine, NamedKey::Space, KeyCode::Space, false);
        engine.request_focus(vec![FocusRequest::Next]);
        frame_with(&mut engine, &store, &tree);
        assert_eq!(press_of(&store, "a"), [true, true, false, false]);
        for expected in [[false, false, true, false], [false; 4]] {
            frame_with(&mut engine, &store, &tree);
            assert_eq!(press_of(&store, "a"), expected);
        }
    }

    #[test]
    fn a_widget_disabled_during_a_press_loses_it_for_good() {
        for with_space in [false, true] {
            let store = RefCell::new(Store::default());
            let mut engine = Engine::default();
            engine.mouse.move_to(Point { x: 5.0, y: 5.0 });
            engine.request_focus(vec![FocusRequest::Focus(Id::new("box"))]);
            let tree = |disabled| Checkbox::new().id("box").disabled(disabled);
            frame_with(&mut engine, &store, &tree(false));
            if with_space {
                press_key(&mut engine, NamedKey::Space, KeyCode::Space, false);
            } else {
                engine.mouse.set_left(true, Instant::now());
                engine.mouse.set_right(true);
            }
            for (disabled, expected) in [
                (true, [true, true, false, false]),
                (false, [false, false, true, false]),
                (false, [false; 4]),
            ] {
                frame_with(&mut engine, &store, &tree(disabled));
                assert_eq!(press_of(&store, "box"), expected);
            }
            engine.keyboard.release(PhysicalKey::Code(KeyCode::Space));
            engine.mouse.set_left(false, Instant::now());
            engine.mouse.set_right(false);
            frame_with(&mut engine, &store, &tree(false));
            assert_eq!(press_of(&store, "box"), [false; 4]);
            assert!(!interaction_of(&store, "box").right_clicked());
            assert_eq!(checkbox_state(&store, Id::new("box")), Some(false));
        }
    }

    #[test]
    fn a_label_disabled_during_a_press_ends_only_its_own_press() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        engine.mouse.move_to(Point { x: 25.0, y: 25.0 });
        let tree = |disabled| {
            let text = Column::new().disabled(disabled);
            Button::new(text.child(Label::new("save").id("text"))).id("save")
        };
        let frame = |engine: &mut Engine, disabled| {
            engine.begin_frame(&mut store.borrow_mut());
            let frame_info = FrameInfo {
                delta_time: 10.0,
                scale_factor: 1.0,
                theme: Theme::default(),
            };
            let text = &mut FakeText::new();
            let request = engine.paint_frame(&tree(disabled), &store, WINDOW, text, frame_info);
            let seen = ["save", "text"].map(|name| press_of(&store, name));
            (seen, request.wants_frame)
        };
        frame_with(&mut engine, &store, &tree(false));
        engine.mouse.set_left(true, Instant::now());
        for _ in 0..5 {
            frame(&mut engine, false);
        }
        let held = [false, true, false, false];
        assert_eq!(frame(&mut engine, false), ([held; 2], false));
        assert_eq!(frame(&mut engine, true), ([held; 2], true));
        let ended = [false, false, true, false];
        assert_eq!(frame(&mut engine, true), ([held, ended], false));
        engine.mouse.set_left(false, Instant::now());
        let clicked = [false, false, true, true];
        assert_eq!(frame(&mut engine, true).0, [clicked, [false; 4]]);
    }

    #[derive(WidgetDerive)]
    struct Handle {
        id: Option<Id>,
        layout: LayoutProps,
        disabled: bool,
        travelled: Rc<Cell<f32>>,
    }

    impl Widget for Handle {
        fn measure(&self, _context: &mut LayoutContext, constraints: Constraints) -> Size {
            constraints.constrain(Size {
                width: 10.0,
                height: 10.0,
            })
        }

        fn paint(&self, context: &mut PaintContext<'_>, rect: Rect) {
            let moved = context.interaction(rect).drag_delta().y;
            self.travelled.set(self.travelled.get() + moved);
        }
    }

    const ON_HANDLE: Point = Point { x: 5.0, y: 5.0 };
    const ON_BUTTON: Point = Point { x: 5.0, y: 15.0 };
    const ON_EMPTY_SPACE: Point = Point { x: 40.0, y: 5.0 };

    struct HandleAboveButton {
        engine: Engine,
        store: RefCell<Store>,
        travelled: Rc<Cell<f32>>,
        disabled: bool,
    }

    impl HandleAboveButton {
        fn new(disabled: bool) -> Self {
            let mut scene = HandleAboveButton {
                engine: Engine::default(),
                store: RefCell::new(Store::default()),
                travelled: Rc::default(),
                disabled,
            };
            scene.frame_at(ON_EMPTY_SPACE);
            scene
        }

        fn frame_at(&mut self, position: Point) {
            let handle = Handle {
                id: None,
                layout: LayoutProps::default(),
                disabled: self.disabled,
                travelled: self.travelled.clone(),
            };
            let tree = Column::new()
                .align(Align::Start)
                .justify(Justify::Start)
                .gap(0)
                .child(handle.id("handle"))
                .child(Button::new("save").id("button"));
            self.engine.mouse.move_to(position);
            frame_with(&mut self.engine, &self.store, &tree);
        }

        fn hovered_at(&mut self, position: Point) -> [bool; 2] {
            self.frame_at(position);
            ["handle", "button"].map(|name| interaction_of(&self.store, name).hovered())
        }
    }

    #[test]
    fn only_the_dragged_widget_can_be_hovered_until_it_is_released() {
        let mut scene = HandleAboveButton::new(false);
        let [handle_end, button_start] = [8.0, 11.0].map(|y| Point { x: 5.0, y });
        assert_eq!(scene.hovered_at(handle_end), [true, false]);
        scene.engine.mouse.set_left(true, Instant::now());
        for (position, hovered, travelled) in [
            (handle_end, [true, false], 0.0),
            (button_start, [false, false], 0.0),
            (ON_BUTTON, [false, false], 4.0),
            (ON_EMPTY_SPACE, [false, false], -6.0),
            (ON_HANDLE, [true, false], -6.0),
            (ON_BUTTON, [false, false], 4.0),
        ] {
            assert_eq!(scene.hovered_at(position), hovered, "{position:?}");
            assert_eq!(scene.travelled.get(), travelled);
            assert!(interaction_of(&scene.store, "handle").held());
        }
        scene.engine.mouse.set_left(false, Instant::now());
        assert_eq!(scene.hovered_at(ON_BUTTON), [false, true]);
        assert!(!interaction_of(&scene.store, "button").clicked());
    }

    #[test]
    fn a_press_that_no_widget_holds_leaves_hover_alone() {
        let left: fn(&mut Mouse) = |mouse| mouse.set_left(true, Instant::now());
        let right: fn(&mut Mouse) = |mouse| mouse.set_right(true);
        let middle: fn(&mut Mouse) = |mouse| mouse.set_middle(true);
        for (disabled, pressed_at, press) in [
            (false, ON_EMPTY_SPACE, left),
            (true, ON_HANDLE, left),
            (false, ON_HANDLE, right),
            (false, ON_HANDLE, middle),
        ] {
            let mut scene = HandleAboveButton::new(disabled);
            scene.engine.mouse.move_to(pressed_at);
            press(&mut scene.engine.mouse);
            assert_eq!(
                scene.hovered_at(pressed_at),
                [pressed_at == ON_HANDLE, false]
            );
            assert_eq!(scene.hovered_at(ON_BUTTON), [false, true]);
            assert_eq!(press_of(&scene.store, "handle"), [false; 4]);
        }
    }

    #[test]
    fn hover_is_free_again_once_the_dragged_widget_is_disabled() {
        let mut scene = HandleAboveButton::new(false);
        scene.engine.mouse.move_to(ON_HANDLE);
        scene.engine.mouse.set_left(true, Instant::now());
        scene.hovered_at(ON_HANDLE);
        scene.disabled = true;
        assert_eq!(scene.hovered_at(ON_BUTTON), [false, false]);
        assert_eq!(scene.hovered_at(ON_BUTTON), [false, true]);
    }

    #[test]
    fn a_widget_clipped_away_on_its_click_frame_does_not_stay_clicked() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        engine.mouse.move_to(Point { x: 10.0, y: 10.0 });
        let tree = |clipped| ClipAway {
            children: vec![Box::new(Checkbox::new().id("box"))],
            clipped,
        };
        frame_with(&mut engine, &store, &tree(false));
        engine.mouse.set_left(true, Instant::now());
        frame_with(&mut engine, &store, &tree(false));
        engine.mouse.set_left(false, Instant::now());
        frame_with(&mut engine, &store, &tree(true));
        assert!(interaction_of(&store, "box").clicked());

        frame_with(&mut engine, &store, &tree(true));
        assert_eq!(interaction_of(&store, "box"), Interaction::default());
    }

    #[test]
    fn a_button_is_clicked_through_a_label_with_an_id() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        engine.mouse.move_to(Point { x: 25.0, y: 25.0 });
        let button = Button::new(Label::new("save").id("text")).id("save");
        frame_with(&mut engine, &store, &button);
        click(&mut engine, &store, &button);
        for name in ["save", "text"] {
            let interaction = interaction_of(&store, name);
            assert!(interaction.hovered() && interaction.clicked(), "{name}");
        }
        assert_eq!(focused(&engine), Some(Id::new("save")));
    }

    #[test]
    fn a_button_inside_a_button_blocks_the_outer_one() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        engine.mouse.move_to(Point { x: 25.0, y: 25.0 });
        let tree = Button::new(Button::new("in").id("inner")).id("outer");
        frame_with(&mut engine, &store, &tree);
        click(&mut engine, &store, &tree);
        assert!(interaction_of(&store, "inner").clicked());
        assert!(!interaction_of(&store, "outer").hovered());
        assert!(!interaction_of(&store, "outer").clicked());
    }

    #[test]
    fn update_sees_the_toggled_value_on_the_click_frame_and_its_own_value_wins() {
        for overrides in [false, true] {
            let mut ui = Ui::default();
            let mut engine = Engine::default();
            engine.mouse.move_to(Point { x: 10.0, y: 10.0 });
            let tree = Checkbox::new().id("box");
            frame_with(&mut engine, &ui.store, &tree);
            engine.mouse.set_left(true, Instant::now());
            frame_with(&mut engine, &ui.store, &tree);
            engine.mouse.set_left(false, Instant::now());

            engine.begin_frame(ui.store.get_mut());
            assert!(ui.expect::<Interaction>("box").clicked());
            assert!(ui.expect::<CheckboxState>("box").checked());
            if overrides {
                ui.expect::<CheckboxState>("box").set_checked(false);
            }
            engine.paint_frame(
                &tree,
                &ui.store,
                WINDOW,
                &mut FakeText::new(),
                FrameInfo {
                    delta_time: 0.016,
                    scale_factor: 1.0,
                    theme: Theme::default(),
                },
            );
            frame_with(&mut engine, &ui.store, &tree);
            assert_eq!(ui.expect::<CheckboxState>("box").checked(), !overrides);
        }
    }

    #[test]
    fn a_toggle_counts_when_the_checkbox_is_disabled_on_its_click_frame() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        engine.mouse.move_to(Point { x: 10.0, y: 10.0 });
        let enabled = Checkbox::new().id("box");
        frame_with(&mut engine, &store, &enabled);
        engine.mouse.set_left(true, Instant::now());
        frame_with(&mut engine, &store, &enabled);
        engine.mouse.set_left(false, Instant::now());
        frame_with(
            &mut engine,
            &store,
            &Checkbox::new().id("box").disabled(true),
        );
        assert_eq!(checkbox_state(&store, Id::new("box")), Some(true));
    }

    #[test]
    fn leaving_the_window_ends_hover_and_a_release_out_there_is_not_a_click() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let tree = Checkbox::new().id("box");
        engine.mouse.move_to(Point { x: 10.0, y: 10.0 });
        frame_with(&mut engine, &store, &tree);
        engine.mouse.set_left(true, Instant::now());
        frame_with(&mut engine, &store, &tree);
        assert!(interaction_of(&store, "box").hovered());

        engine.mouse.leave();
        frame_with(&mut engine, &store, &tree);
        assert!(!interaction_of(&store, "box").hovered());
        engine.mouse.set_left(false, Instant::now());
        frame_with(&mut engine, &store, &tree);
        assert!(!interaction_of(&store, "box").clicked());

        engine.mouse.move_to(Point { x: 11.0, y: 10.0 });
        frame_with(&mut engine, &store, &tree);
        assert!(interaction_of(&store, "box").hovered());
    }

    #[test]
    fn the_app_sees_focus_and_keys_of_the_current_frame() {
        let mut ui = Ui::default();
        let mut engine = Engine::default();
        let tree = Checkbox::new().id("box");
        frame_with(&mut engine, &ui.store, &tree);
        press_key(&mut engine, NamedKey::Tab, KeyCode::Tab, false);
        engine.begin_frame(ui.store.get_mut());
        ui.input = engine.input_snapshot();
        assert!(ui.is_focused("box"));
        assert!(ui.key_pressed(Key::Tab) && ui.key_down(Key::Tab));

        frame_with(&mut engine, &ui.store, &tree);
        engine.begin_frame(ui.store.get_mut());
        ui.input = engine.input_snapshot();
        assert!(!ui.key_pressed(Key::Tab) && ui.key_down(Key::Tab));
    }

    #[test]
    fn every_shortcut_gives_its_own_part_of_the_interaction() {
        let mut ui = Ui::default();
        let mut engine = Engine::default();
        let tree = CursorProbe {
            id: Some(Id::new("box")),
            ..cursor_probe(None)
        };
        let mut seen = Vec::new();
        type Step<'a> = (f32, &'a dyn Fn(&mut Mouse));
        let steps: [Step<'_>; 8] = [
            (10.0, &|_| {}),
            (10.0, &|mouse| mouse.set_left(true, Instant::now())),
            (10.0, &|mouse| mouse.set_left(false, Instant::now())),
            (10.0, &|mouse| {
                mouse.set_left(true, Instant::now());
                mouse.set_left(false, Instant::now());
            }),
            (10.0, &|mouse| {
                mouse.set_right(true);
                mouse.set_right(false);
            }),
            (10.0, &|mouse| mouse.set_left(true, Instant::now())),
            (30.0, &|_| {}),
            (30.0, &|mouse| mouse.set_left(false, Instant::now())),
        ];
        frame_with(&mut engine, &ui.store, &tree);
        for (x, change) in steps {
            engine.mouse.move_to(Point { x, y: 10.0 });
            change(&mut engine.mouse);
            engine.begin_frame(ui.store.get_mut());
            let expected = *ui.expect::<Interaction>("box");
            let view: &Ui = &ui;
            let shortcuts = [
                view.clicked("box"),
                view.double_clicked("box"),
                view.right_clicked("box"),
                view.pressed("box"),
                view.released("box"),
                view.hovered("box"),
                view.held("box"),
                view.dragging("box"),
            ];
            assert_eq!(
                shortcuts,
                [
                    expected.clicked(),
                    expected.double_clicked(),
                    expected.right_clicked(),
                    expected.pressed(),
                    expected.released(),
                    expected.hovered(),
                    expected.held(),
                    expected.dragging(),
                ]
            );
            assert_eq!(view.drag_delta("box"), expected.drag_delta());
            seen.push(shortcuts);
            frame_without_input(&mut engine, &ui, &tree);
        }
        let column = |index: usize| seen.iter().map(|frame| frame[index]).collect::<Vec<_>>();
        for first in 0..8 {
            for second in first + 1..8 {
                assert_ne!(column(first), column(second), "{first} {second}");
            }
        }
    }

    #[test]
    fn a_key_is_released_for_the_app_only_if_the_app_got_its_press() {
        let mut ui = Ui::default();
        let mut engine = Engine::default();
        frame_with(&mut engine, &ui.store, &two_inputs());
        let mut released_after = |change: &dyn Fn(&mut Engine)| {
            change(&mut engine);
            engine.begin_frame(ui.store.get_mut());
            ui.input = engine.input_snapshot();
            let released = ui.input.released.clone();
            assert!(released.iter().all(|key| ui.key_released(*key)));
            frame_without_input(&mut engine, &ui, &two_inputs());
            released
        };
        let press: &dyn Fn(&mut Engine) = &|engine| type_letter(engine, "x");
        let release: &dyn Fn(&mut Engine) =
            &|engine| engine.keyboard.release(PhysicalKey::Code(KeyCode::KeyA));
        let focus: &dyn Fn(&mut Engine) =
            &|engine| engine.request_focus(vec![FocusRequest::Focus(Id::new("a"))]);
        let blur: &dyn Fn(&mut Engine) = &|engine| engine.request_focus(vec![FocusRequest::Blur]);
        let escape: &dyn Fn(&mut Engine) = &|engine| {
            press_key(engine, NamedKey::Escape, KeyCode::Escape, false);
            engine.keyboard.release(PhysicalKey::Code(KeyCode::Escape));
        };
        let x = [Key::Character('x')];
        for (change, expected) in [
            (press, [].as_slice()),
            (press, &[]),
            (release, &x),
            (&|_| {}, &[]),
            (press, &[]),
            (focus, &[]),
            (release, &x),
            (press, &[]),
            (blur, &[]),
            (release, &[]),
            (press, &[]),
            (&|engine| engine.set_window_active(false), &x),
            (release, &[]),
            (
                &|engine| {
                    press(engine);
                    release(engine);
                },
                &x,
            ),
            (press, &[]),
            (escape, &[Key::Escape]),
            (&|engine| type_letter(engine, "?"), &[]),
            (release, &[Key::Character('x'), Key::Character('?')]),
        ] {
            assert_eq!(released_after(change), expected);
        }
    }

    type Wheel = Rc<Cell<Point>>;

    struct WheelProbe {
        room: Option<ScrollRoom>,
        received: Wheel,
        children: Vec<Box<dyn Widget>>,
    }

    impl Widget for WheelProbe {
        fn measure(&self, _context: &mut LayoutContext, constraints: Constraints) -> Size {
            constraints.max
        }

        fn paint(&self, context: &mut PaintContext<'_>, rect: Rect) {
            self.received.set(match self.room {
                Some(room) => context.scroll_delta_within(rect, room),
                None => context.scroll_delta(rect),
            });
        }

        fn children(&self) -> &[Box<dyn Widget>] {
            &self.children
        }

        fn arrange(&self, _context: &mut LayoutContext, rect: Rect) -> Vec<Rect> {
            vec![rect; self.children.len()]
        }
    }

    impl Capabilities for WheelProbe {}

    fn wheel_received(
        rooms: &[Option<ScrollRoom>],
        nested: bool,
        shift: bool,
        wheel: Point,
    ) -> Vec<Point> {
        let received: Vec<Wheel> = rooms.iter().map(|_| Wheel::default()).collect();
        let mut children: Vec<Box<dyn Widget>> = Vec::new();
        for (room, received) in rooms.iter().zip(&received).rev() {
            let inner = if nested {
                std::mem::take(&mut children)
            } else {
                Vec::new()
            };
            children.insert(
                0,
                Box::new(WheelProbe {
                    room: *room,
                    received: received.clone(),
                    children: inner,
                }),
            );
        }
        let root = Stack { children };
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        engine.mouse.move_to(Point { x: 10.0, y: 10.0 });
        frame_with(&mut engine, &store, &root);
        if shift {
            engine
                .keyboard
                .set_modifiers(Modifiers::from_window(ModifiersState::SHIFT));
        }
        engine.mouse.add_wheel(wheel);
        frame_with(&mut engine, &store, &root);
        received.iter().map(|received| received.get()).collect()
    }

    struct Stack {
        children: Vec<Box<dyn Widget>>,
    }

    impl Widget for Stack {
        fn measure(&self, _context: &mut LayoutContext, constraints: Constraints) -> Size {
            constraints.max
        }

        fn paint(&self, _context: &mut PaintContext<'_>, _rect: Rect) {}

        fn children(&self) -> &[Box<dyn Widget>] {
            &self.children
        }

        fn arrange(&self, _context: &mut LayoutContext, rect: Rect) -> Vec<Rect> {
            vec![rect; self.children.len()]
        }
    }

    impl Capabilities for Stack {}

    const NO_ROOM: ScrollRoom = ScrollRoom {
        left: false,
        right: false,
        up: false,
        down: false,
    };
    const VERTICAL: ScrollRoom = ScrollRoom {
        up: true,
        down: true,
        ..NO_ROOM
    };
    const HORIZONTAL: ScrollRoom = ScrollRoom {
        left: true,
        right: true,
        ..NO_ROOM
    };
    const AT_THE_END: ScrollRoom = ScrollRoom {
        up: true,
        ..NO_ROOM
    };

    fn point(x: f32, y: f32) -> Point {
        Point { x, y }
    }

    #[test]
    fn the_wheel_goes_to_the_innermost_view_with_room_in_that_direction() {
        let nothing = Point::default();
        let (up, down) = (point(0.0, 40.0), point(0.0, -40.0));
        let nested =
            |rooms: [ScrollRoom; 2], wheel| wheel_received(&rooms.map(Some), true, false, wheel);
        assert_eq!(nested([VERTICAL, VERTICAL], down), [nothing, down]);
        assert_eq!(nested([VERTICAL, AT_THE_END], up), [nothing, up]);
        assert_eq!(nested([VERTICAL, AT_THE_END], down), [down, nothing]);
        assert_eq!(nested([AT_THE_END, AT_THE_END], down), [nothing, nothing]);
    }

    #[test]
    fn each_wheel_axis_finds_its_own_view_and_shift_turns_the_wheel() {
        let rooms = [Some(HORIZONTAL), Some(VERTICAL)];
        assert_eq!(
            wheel_received(&rooms, true, false, point(-10.0, -40.0)),
            [point(-10.0, 0.0), point(0.0, -40.0)]
        );
        assert_eq!(
            wheel_received(&rooms, true, true, point(0.0, -40.0)),
            [point(-40.0, 0.0), Point::default()]
        );
    }

    #[test]
    fn a_custom_scroll_delta_keeps_the_whole_wheel_as_it_came() {
        let wheel = point(0.0, -40.0);
        for shift in [false, true] {
            assert_eq!(
                wheel_received(&[Some(VERTICAL), None], true, shift, wheel),
                [Point::default(), wheel]
            );
        }
    }

    #[test]
    fn the_wheel_never_passes_to_a_view_that_is_only_behind() {
        assert_eq!(
            wheel_received(
                &[Some(VERTICAL), Some(NO_ROOM)],
                false,
                false,
                point(0.0, -40.0)
            ),
            [Point::default(), Point::default()]
        );
    }

    fn scroll_state(store: &RefCell<Store>) -> ScrollViewState {
        store
            .borrow_mut()
            .get::<ScrollViewState>(Id::new("view"))
            .unwrap()
            .clone()
    }

    fn list(count: usize) -> ScrollView {
        let boxes = (0..count).map(|index| fixed(50.0, 20.0).id(index));
        ScrollView::new(Column::new().gap(0).children(boxes)).id("view")
    }

    fn wheel(engine: &mut Engine, store: &RefCell<Store>, view: &dyn Widget, y: f32) {
        engine.mouse.add_wheel(point(0.0, y));
        frame_with(engine, store, view);
    }

    #[test]
    fn a_text_input_passes_the_wheel_on_without_focus_or_at_the_end_of_its_text() {
        let long = "a text that is much longer than the field it is in";
        let scrolled = |text: &'static str, focus: bool, wheels: &[Point]| {
            let store = RefCell::new(Store::default());
            let mut engine = Engine::default();
            engine.mouse.move_to(point(25.0, 20.0));
            let input = TextInput::new().id("name").default_text(text).width(50);
            let content = Column::new()
                .gap(0)
                .child(Checkbox::new().height(10))
                .child(input.height(20))
                .child(Checkbox::new().height(100));
            let view = ScrollView::new(content).id("view").height(50);
            frame_with(&mut engine, &store, &view);
            if focus {
                click(&mut engine, &store, &view);
                assert_eq!(focused(&engine), Some(Id::new("name")));
            }
            store
                .borrow_mut()
                .get::<TextInputState>(Id::new("name"))
                .unwrap()
                .set_caret(0);
            frame_with(&mut engine, &store, &view);
            for delta in wheels {
                engine.mouse.add_wheel(*delta);
                frame_with(&mut engine, &store, &view);
            }
            scroll_state(&store).offset().y
        };
        let (down, up) = (point(0.0, -5.0), point(0.0, 5.0));
        let to_the_end = point(0.0, -1000.0);
        assert_eq!(scrolled(long, true, &[down]), 0.0);
        assert_eq!(scrolled(long, true, &[to_the_end, down]), 5.0);
        assert_eq!(scrolled(long, true, &[to_the_end, down, up]), 5.0);
        assert_eq!(scrolled(long, true, &[to_the_end, down, up, up]), 5.0);
        let back = point(0.0, 1000.0);
        assert_eq!(scrolled(long, true, &[to_the_end, down, back, up]), 0.0);
        assert_eq!(scrolled(long, false, &[down]), 5.0);
        assert_eq!(scrolled("ab", true, &[down]), 5.0);
        assert_eq!(scrolled(long, true, &[point(-5.0, -2.0)]), 0.0);
        let crooked = [to_the_end, point(-5.0, 2.0), down];
        assert_eq!(scrolled(long, true, &crooked), 5.0);
    }

    #[test]
    fn the_wheel_scrolls_the_list_under_a_still_pointer() {
        for disabled in [false, true] {
            let store = RefCell::new(Store::default());
            let mut engine = Engine::default();
            engine.mouse.move_to(point(10.0, 10.0));
            let view = list(5).disabled(disabled);
            let hovered = |index: usize| {
                store
                    .borrow_mut()
                    .get::<Interaction>(index.into_id())
                    .is_some_and(|interaction| interaction.hovered())
            };
            frame_with(&mut engine, &store, &view);
            assert_eq!(scroll_state(&store).max_offset(), point(0.0, 50.0));

            wheel(&mut engine, &store, &view, -40.0);
            assert_eq!(scroll_state(&store).offset(), point(0.0, 40.0));
            frame_with(&mut engine, &store, &view);
            assert!(hovered(2) && !hovered(0));

            wheel(&mut engine, &store, &view, -40.0);
            assert_eq!(scroll_state(&store).offset(), point(0.0, 50.0));
            wheel(&mut engine, &store, &view, 500.0);
            assert_eq!(scroll_state(&store).offset(), point(0.0, 0.0));
        }
    }

    #[test]
    fn a_set_offset_is_clamped_to_the_content_of_the_next_paint() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        frame_with(&mut engine, &store, &list(5));
        let scroll_to = |y| {
            store
                .borrow_mut()
                .get::<ScrollViewState>(Id::new("view"))
                .unwrap()
                .set_offset(point(0.0, y));
        };
        scroll_to(f32::INFINITY);
        frame_with(&mut engine, &store, &list(6));
        assert_eq!(scroll_state(&store).offset(), point(0.0, 70.0));
        frame_with(&mut engine, &store, &list(4));
        assert_eq!(scroll_state(&store).offset(), point(0.0, 30.0));
        scroll_to(f32::NAN);
        frame_with(&mut engine, &store, &list(4));
        assert_eq!(scroll_state(&store).offset(), point(0.0, 0.0));
    }

    #[test]
    fn a_hidden_view_keeps_its_offset_and_a_removed_one_starts_again() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        engine.mouse.move_to(point(10.0, 10.0));
        let view = || list(5).default_offset(point(0.0, 10.0));
        frame_with(&mut engine, &store, &view());
        wheel(&mut engine, &store, &view(), -20.0);
        frame_with(&mut engine, &store, &view().visible(false));
        wheel(&mut engine, &store, &view().visible(false), -20.0);
        frame_with(&mut engine, &store, &view());
        assert_eq!(scroll_state(&store).offset(), point(0.0, 30.0));

        frame_with(&mut engine, &store, &Column::new());
        frame_with(&mut engine, &store, &view());
        assert_eq!(scroll_state(&store).offset(), point(0.0, 10.0));
    }

    fn glide(engine: &mut Engine, store: &RefCell<Store>, view: &dyn Widget) {
        for _ in 0..60 {
            frame_with(engine, store, view);
        }
    }

    #[test]
    fn dragging_the_thumb_scrolls_and_clicking_the_track_moves_a_page() {
        for disabled in [false, true] {
            let store = RefCell::new(Store::default());
            let mut engine = Engine::default();
            let view = list(5).disabled(disabled);
            engine.mouse.move_to(point(44.0, 5.0));
            frame_with(&mut engine, &store, &view);
            engine.mouse.set_left(true, Instant::now());
            frame_with(&mut engine, &store, &view);
            assert_eq!(scroll_state(&store).offset(), point(0.0, 0.0));
            assert!(
                !store
                    .borrow_mut()
                    .get::<Interaction>(0.into_id())
                    .unwrap()
                    .held()
            );

            engine.mouse.move_to(point(20.0, 16.0));
            frame_with(&mut engine, &store, &view);
            assert_eq!(scroll_state(&store).offset(), point(0.0, 25.0));
            engine.mouse.set_left(false, Instant::now());
            engine.mouse.move_to(point(44.0, 5.0));
            frame_with(&mut engine, &store, &view);
            assert_eq!(scroll_state(&store).offset(), point(0.0, 25.0));

            engine.mouse.set_left(true, Instant::now());
            engine.mouse.set_left(false, Instant::now());
            glide(&mut engine, &store, &view);
            assert_eq!(scroll_state(&store).offset(), point(0.0, 0.0));
            engine.mouse.move_to(point(44.0, 45.0));
            engine.mouse.set_left(true, Instant::now());
            glide(&mut engine, &store, &view);
            assert_eq!(scroll_state(&store).offset(), point(0.0, 45.0));
        }
    }

    #[test]
    fn a_scrollbar_shows_while_hovered_or_scrolled_and_then_fades() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let bars = |engine: &Engine| engine.draw_queue.iter().count();
        let view = list(5);
        engine.mouse.leave();
        frame_with(&mut engine, &store, &view);
        assert_eq!(bars(&engine), 0);

        engine.mouse.move_to(point(10.0, 10.0));
        frame_with(&mut engine, &store, &view);
        assert_eq!(bars(&engine), 2);
        engine.mouse.leave();
        for _ in 0..25 {
            frame_with(&mut engine, &store, &view);
        }
        assert_eq!(bars(&engine), 2);
        for _ in 0..75 {
            frame_with(&mut engine, &store, &view);
        }
        assert_eq!(bars(&engine), 0);

        store
            .borrow_mut()
            .get::<ScrollViewState>(Id::new("view"))
            .unwrap()
            .set_offset(point(0.0, 10.0));
        frame_with(&mut engine, &store, &view);
        assert_eq!(bars(&engine), 2);
        frame_with(&mut engine, &store, &list(2));
        assert_eq!(bars(&engine), 0);
    }

    fn turn_notches(engine: &mut Engine, store: &RefCell<Store>, view: &dyn Widget, y: f32) {
        engine.mouse.add_wheel_notches(point(0.0, y));
        frame_with(engine, store, view);
    }

    #[test]
    fn a_mouse_wheel_glides_to_its_target_and_then_the_view_goes_quiet() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        engine.mouse.move_to(point(10.0, 10.0));
        let view = list(10);
        frame_with(&mut engine, &store, &view);
        turn_notches(&mut engine, &store, &view, -40.0);
        turn_notches(&mut engine, &store, &view, -40.0);

        let mut previous = scroll_state(&store).offset().y;
        assert!(previous > 0.0 && previous < 80.0);
        while previous < 80.0 {
            frame_with(&mut engine, &store, &view);
            let offset = scroll_state(&store).offset().y;
            assert!(offset > previous && offset <= 80.0);
            previous = offset;
        }

        let mut paint = || {
            engine.begin_frame(&mut store.borrow_mut());
            engine
                .paint_frame(
                    &view,
                    &store,
                    WINDOW,
                    &mut FakeText::new(),
                    FrameInfo {
                        delta_time: 0.016,
                        scale_factor: 1.0,
                        theme: Theme::default(),
                    },
                )
                .wants_frame
        };
        assert!((0..100).any(|_| !paint()));
    }

    #[test]
    fn a_gliding_view_stops_where_the_app_or_the_thumb_puts_it() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        engine.mouse.move_to(point(44.0, 10.0));
        let view = list(10);
        let rests_at = |engine: &mut Engine, y: f32| {
            for _ in 0..3 {
                frame_with(engine, &store, &view);
                assert_eq!(scroll_state(&store).offset(), point(0.0, y));
            }
        };
        frame_with(&mut engine, &store, &view);
        turn_notches(&mut engine, &store, &view, -80.0);
        store
            .borrow_mut()
            .get::<ScrollViewState>(Id::new("view"))
            .unwrap()
            .set_offset(point(0.0, 10.0));
        rests_at(&mut engine, 10.0);

        turn_notches(&mut engine, &store, &view, -80.0);
        let grabbed = scroll_state(&store).offset().y;
        engine.mouse.set_left(true, Instant::now());
        rests_at(&mut engine, grabbed);
    }

    #[test]
    fn a_newly_focused_widget_scrolls_into_view_with_room_for_its_ring() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let view = ScrollView::new(
            Column::new()
                .gap(0)
                .child(Checkbox::new().id("first").height(20))
                .child(fixed(50.0, 100.0))
                .child(Checkbox::new().id("second").height(20))
                .child(fixed(50.0, 100.0)),
        )
        .focusable(false)
        .id("view");
        let rests_at = |engine: &mut Engine, y: f32| {
            glide(engine, &store, &view);
            assert_eq!(scroll_state(&store).offset(), point(0.0, y));
        };
        rests_at(&mut engine, 0.0);
        for expected in [0.0, 94.0, 0.0] {
            press_key(&mut engine, NamedKey::Tab, KeyCode::Tab, false);
            rests_at(&mut engine, expected);
        }

        store
            .borrow_mut()
            .get::<ScrollViewState>(Id::new("view"))
            .unwrap()
            .set_offset(point(0.0, 80.0));
        rests_at(&mut engine, 80.0);
        engine.mouse.move_to(point(5.0, 45.0));
        engine.mouse.set_left(true, Instant::now());
        rests_at(&mut engine, 80.0);
        assert_eq!(engine.focus.focused(), Some(Id::new("second")));

        press_key(&mut engine, NamedKey::Tab, KeyCode::Tab, false);
        press_key(&mut engine, NamedKey::ArrowDown, KeyCode::ArrowDown, false);
        rests_at(&mut engine, 40.0);
    }

    #[test]
    fn a_focused_widget_scrolls_into_view_through_nested_views() {
        for default_focused in [false, true] {
            let store = RefCell::new(Store::default());
            let mut engine = Engine::default();
            let deep = Checkbox::new()
                .id("deep")
                .height(20)
                .default_focused(default_focused);
            let content = Column::new()
                .gap(0)
                .child(fixed(50.0, 60.0))
                .child(deep)
                .child(fixed(50.0, 30.0));
            let tree = ScrollView::new(
                Column::new()
                    .gap(0)
                    .child(fixed(50.0, 100.0))
                    .child(ScrollView::new(content).height(40).id("inner"))
                    .child(fixed(50.0, 100.0)),
            )
            .id("view");
            frame_with(&mut engine, &store, &tree);
            if !default_focused {
                engine.request_focus(vec![FocusRequest::Focus(Id::new("deep"))]);
            }
            glide(&mut engine, &store, &tree);
            let inner = store
                .borrow_mut()
                .get::<ScrollViewState>(Id::new("inner"))
                .unwrap()
                .offset();
            assert_eq!(inner, point(0.0, 44.0));
            assert_eq!(scroll_state(&store).offset(), point(0.0, 90.0));

            engine.mouse.move_to(point(10.0, 5.0));
            frame_with(&mut engine, &store, &tree);
            turn_notches(&mut engine, &store, &tree, 90.0);
            glide(&mut engine, &store, &tree);
            assert_eq!(scroll_state(&store).offset(), point(0.0, 0.0));
        }
    }

    const KEYS: [(NamedKey, KeyCode, f32); 6] = [
        (NamedKey::ArrowDown, KeyCode::ArrowDown, 40.0),
        (NamedKey::PageDown, KeyCode::PageDown, 85.0),
        (NamedKey::ArrowUp, KeyCode::ArrowUp, 45.0),
        (NamedKey::PageUp, KeyCode::PageUp, 0.0),
        (NamedKey::End, KeyCode::End, 150.0),
        (NamedKey::Home, KeyCode::Home, 0.0),
    ];

    #[test]
    fn keys_scroll_the_view_around_the_focused_widget() {
        let trees: [(ScrollView, &str); 2] = [
            (list(10), "view"),
            (
                ScrollView::new(
                    Column::new()
                        .gap(0)
                        .child(Checkbox::new().id("box"))
                        .child(fixed(50.0, 182.0)),
                )
                .id("view"),
                "box",
            ),
        ];
        for (tree, name) in trees {
            let store = RefCell::new(Store::default());
            let mut engine = Engine::default();
            frame_with(&mut engine, &store, &tree);
            press_key(&mut engine, NamedKey::End, KeyCode::End, false);
            glide(&mut engine, &store, &tree);
            assert_eq!(scroll_state(&store).offset(), point(0.0, 0.0));

            engine.request_focus(vec![FocusRequest::Focus(Id::new(name))]);
            frame_with(&mut engine, &store, &tree);
            for (key, code, expected) in KEYS {
                press_key(&mut engine, key, code, false);
                glide(&mut engine, &store, &tree);
                assert_eq!(scroll_state(&store).offset(), point(0.0, expected));
            }
            engine
                .keyboard
                .set_modifiers(Modifiers::from_window(ModifiersState::CONTROL));
            press_key(&mut engine, NamedKey::End, KeyCode::End, false);
            glide(&mut engine, &store, &tree);
            assert_eq!(scroll_state(&store).offset(), point(0.0, 0.0));
        }
    }

    #[test]
    fn keys_pass_to_the_outer_view_when_the_inner_one_is_at_its_end() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let inner = ScrollView::new(fixed(50.0, 60.0)).height(40).id("inner");
        let tree =
            ScrollView::new(Column::new().gap(0).child(inner).child(fixed(50.0, 90.0))).id("view");
        frame_with(&mut engine, &store, &tree);
        engine.request_focus(vec![FocusRequest::Focus(Id::new("inner"))]);
        frame_with(&mut engine, &store, &tree);
        for expected in [0.0, 40.0] {
            press_key(&mut engine, NamedKey::ArrowDown, KeyCode::ArrowDown, false);
            glide(&mut engine, &store, &tree);
            assert_eq!(scroll_state(&store).offset(), point(0.0, expected));
        }
    }

    #[test]
    fn a_key_pressed_before_a_click_goes_to_the_widget_that_had_focus() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let tree = three_boxes(Checkbox::new(), Checkbox::new(), Checkbox::new());
        frame_with(&mut engine, &store, &tree);
        engine.request_focus(vec![FocusRequest::Focus(Id::new("a"))]);
        frame_with(&mut engine, &store, &tree);

        let enter = WindowKey::Named(NamedKey::Enter);
        let code = PhysicalKey::Code(KeyCode::Enter);
        engine.keyboard_mut().press(code, &enter, None, false);
        move_to_second_box(&mut engine);
        engine.mouse_mut().set_left(true, Instant::now());
        frame_with(&mut engine, &store, &tree);

        assert!(interaction_of(&store, "a").clicked());
        assert!(!interaction_of(&store, "b").clicked());
        assert_eq!(focused(&engine), Some(Id::new("b")));
    }

    #[test]
    fn enter_and_space_never_click_a_focused_scroll_view() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let tree = list(5);
        frame_with(&mut engine, &store, &tree);
        engine.request_focus(vec![FocusRequest::Focus(Id::new("view"))]);
        frame_with(&mut engine, &store, &tree);
        for (key, code) in [
            (NamedKey::Enter, KeyCode::Enter),
            (NamedKey::Space, KeyCode::Space),
        ] {
            press_key(&mut engine, key, code, false);
            engine.keyboard.release(PhysicalKey::Code(code));
            frame_with(&mut engine, &store, &tree);
            let interaction = interaction_of(&store, "view");
            assert!(!interaction.clicked() && !interaction.held());
        }
    }

    #[derive(WidgetDerive)]
    struct CustomScroller {
        id: Option<Id>,
        content: [Box<dyn Widget>; 1],
    }

    impl CustomScroller {
        fn new(content: impl Widget + 'static) -> CustomScroller {
            CustomScroller {
                id: None,
                content: [Box::new(content)],
            }
        }

        fn content_size(&self, context: &mut LayoutContext, width: f32) -> Size {
            let height = f32::INFINITY;
            self.content[0].measure(context, Constraints::loose(Size { width, height }))
        }
    }

    impl Widget for CustomScroller {
        fn measure(&self, _context: &mut LayoutContext, constraints: Constraints) -> Size {
            constraints.constrain(WINDOW)
        }

        fn paint(&self, context: &mut PaintContext<'_>, rect: Rect) {
            let wheel = context.scroll_delta(rect);
            let reveal = context.reveal_delta(rect);
            let offset = context.state_or_init(Point::default);
            offset.y = (offset.y - wheel.y - reveal.y).max(0.0);
            let offset = *offset;
            context.clip_children(rect);
            context.offset_children(point(-offset.x, -offset.y));
        }

        fn children(&self) -> &[Box<dyn Widget>] {
            &self.content
        }

        fn arrange(&self, context: &mut LayoutContext, rect: Rect) -> Vec<Rect> {
            let size = self.content_size(context, rect.size.width);
            vec![Rect {
                origin: rect.origin,
                size,
            }]
        }
    }

    fn checkboxes() -> Column {
        let boxes = (0..6).map(|index| Checkbox::new().id(index));
        Column::new().gap(10).padding(10).children(boxes)
    }

    #[test]
    fn a_custom_scroller_reveals_a_focused_child_like_a_scroll_view() {
        let store = RefCell::new(Store::default());
        let custom_store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let mut custom_engine = Engine::default();
        let view = ScrollView::new(checkboxes()).id("view");
        let custom = CustomScroller::new(checkboxes()).id("custom");
        frame_with(&mut engine, &store, &view);
        frame_with(&mut custom_engine, &custom_store, &custom);

        let mut offsets = Vec::new();
        for index in [4, 3, 5, 0, 2] {
            let request = vec![FocusRequest::Focus(index.into_id())];
            engine.request_focus(request.clone());
            custom_engine.request_focus(request);
            glide(&mut engine, &store, &view);
            for _ in 0..3 {
                frame_with(&mut custom_engine, &custom_store, &custom);
            }
            let mut custom_store = custom_store.borrow_mut();
            let offset = custom_store.get::<Point>(Id::new("custom")).unwrap().y;
            assert!((offset - scroll_state(&store).offset().y).abs() < 0.01);
            offsets.push(offset);
        }
        assert!(offsets[0] > 0.0 && offsets[2] > offsets[0]);
    }

    #[test]
    fn a_focused_child_is_revealed_through_nested_scrollers_of_both_kinds() {
        fn spaced(inner: impl Widget + 'static) -> Column {
            Column::new()
                .gap(0)
                .child(fixed(50.0, 90.0))
                .child(inner)
                .child(fixed(50.0, 90.0))
        }
        let ring_size = |tree: &dyn Widget, id: usize| {
            let store = RefCell::new(Store::default());
            let mut engine = Engine::default();
            frame_with(&mut engine, &store, tree);
            engine.request_focus(vec![FocusRequest::Focus(id.into_id())]);
            glide(&mut engine, &store, tree);
            focus_ring(&engine).unwrap().size
        };
        let whole_ring = ring_size(&checkboxes(), 0);
        let view_outside = ScrollView::new(spaced(CustomScroller::new(checkboxes())));
        let custom_outside = CustomScroller::new(spaced(ScrollView::new(checkboxes()).height(50)));
        let trees: [Box<dyn Widget>; 2] = [Box::new(view_outside), Box::new(custom_outside)];
        for tree in trees {
            assert_eq!(ring_size(tree.as_ref(), 4), whole_ring);
        }
    }

    #[derive(WidgetDerive)]
    struct Field {
        id: Option<Id>,
        focusable: bool,
        layout: LayoutProps,
    }

    impl Widget for Field {
        fn measure(&self, _context: &mut LayoutContext, constraints: Constraints) -> Size {
            constraints.max
        }

        fn paint(&self, context: &mut PaintContext<'_>, _rect: Rect) {
            context.state_or_init(TextField::default);
            context.add_text_field(|store, id| store.get::<TextField>(id), false);
        }
    }

    #[test]
    fn a_text_field_reports_what_the_user_did_for_one_frame_even_when_it_is_hidden() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let field = |visible: bool| {
            let field = Field {
                id: None,
                focusable: true,
                layout: LayoutProps::default(),
            };
            field.id("field").visible(visible)
        };
        let focus = || vec![FocusRequest::Focus(Id::new("field"))];
        frame_with(&mut engine, &store, &field(true));
        engine.request_focus(focus());
        frame_with(&mut engine, &store, &field(true));

        let events = |engine: &mut Engine| {
            let mut store = store.borrow_mut();
            let mut clipboard: Box<dyn Clipboard> = Box::default();
            engine.begin_frame(&mut store);
            engine.edit_text(
                &mut store,
                clipboard.as_mut(),
                &mut FakeText::new(),
                Instant::now(),
            );
            let field = store.get::<TextField>(Id::new("field")).unwrap();
            (field.changed(), field.cancelled())
        };
        type_letter(&mut engine, "a");
        assert_eq!(events(&mut engine), (true, false));
        frame_with(&mut engine, &store, &field(false));
        assert_eq!(events(&mut engine), (false, false));

        frame_with(&mut engine, &store, &field(true));
        engine.request_focus(focus());
        frame_with(&mut engine, &store, &field(true));
        press_key(&mut engine, NamedKey::Escape, KeyCode::Escape, false);
        assert_eq!(events(&mut engine), (false, true));
        assert_eq!(engine.input_snapshot().pressed, [Key::Escape]);
        frame_with(&mut engine, &store, &field(true));
        assert_eq!(events(&mut engine), (false, false));
    }

    #[test]
    fn typing_does_not_copy_the_layout_that_was_drawn_before() {
        let (mut ui, mut engine) = (Ui::default(), Engine::default());
        let input = TextInput::new().id("a").default_text("old");
        frame_with(&mut engine, &ui.store, &input);
        engine.request_focus(vec![FocusRequest::Focus(Id::new("a"))]);
        frame_with(&mut engine, &ui.store, &input);
        let drawn = |engine: &Engine| {
            let mut texts = engine.draw_queue.iter().filter_map(|(_, element)| {
                let DrawElement::Text(text) = element else {
                    return None;
                };
                text.laid_out.as_ref().map(std::sync::Arc::as_ptr)
            });
            texts.next().expect("the field draws its own layout")
        };
        let before = drawn(&engine);
        engine.clear_draw_queue();
        type_letter(&mut engine, "a");
        press_key(&mut engine, NamedKey::ArrowLeft, KeyCode::ArrowLeft, false);
        type_letter(&mut engine, "a");
        edit(&mut engine, &mut ui);
        frame_with(&mut engine, &ui.store, &input);
        assert_eq!(ui.expect::<TextInputState>("a").text().len(), 5);
        assert_eq!(drawn(&engine), before);
    }

    #[test]
    fn a_clicked_text_input_draws_what_is_typed_and_shows_a_ring_only_after_tab() {
        let mut ui = Ui::default();
        let mut engine = Engine::default();
        let input = TextInput::new().id("name").default_text("Ad").width(200);
        frame_with(&mut engine, &ui.store, &input);
        engine.mouse.move_to(point(5.0, 5.0));
        engine.mouse.set_left(true, Instant::now());
        frame_with(&mut engine, &ui.store, &input);
        assert_eq!(focused(&engine), Some(Id::new("name")));
        assert!(focus_ring(&engine).is_none());

        type_letter(&mut engine, "a");
        engine.begin_frame(ui.store.get_mut());
        engine.edit_text(
            ui.store.get_mut(),
            ui.clipboard.as_mut(),
            &mut FakeText::new(),
            Instant::now(),
        );
        let state = ui.expect::<TextInputState>("name");
        assert!(state.changed());
        assert_eq!(state.text(), "Ada");
        frame_with(&mut engine, &ui.store, &input);
        let drawn = |(_, element): &(_, DrawElement)| match element {
            DrawElement::Text(text) => Some(text.text.clone()),
            DrawElement::Shape(_) => None,
        };
        let texts: Vec<String> = engine.draw_queue.iter().filter_map(drawn).collect();
        assert_eq!(texts, ["Ada"]);
        assert!(focus_ring(&engine).is_none());

        tab(&mut engine);
        frame_with(&mut engine, &ui.store, &input);
        assert!(focus_ring(&engine).is_some());
    }

    #[test]
    fn tab_selects_all_of_a_text_input_but_only_what_was_there_when_it_was_pressed() {
        let mut ui = Ui::default();
        let mut engine = Engine::default();
        let input = |id: &'static str| TextInput::new().id(id).default_text("old").height(20);
        let tree = Column::new().gap(0).child(input("a")).child(input("b"));
        frame_with(&mut engine, &ui.store, &tree);
        engine.request_focus(vec![FocusRequest::Focus(Id::new("a"))]);
        frame_with(&mut engine, &ui.store, &tree);
        assert_eq!(ui.expect::<TextInputState>("a").selection(), 3..3);

        type_letter(&mut engine, "x");
        tab(&mut engine);
        type_letter(&mut engine, "y");
        tab(&mut engine);
        engine.begin_frame(ui.store.get_mut());
        engine.edit_text(
            ui.store.get_mut(),
            ui.clipboard.as_mut(),
            &mut FakeText::new(),
            Instant::now(),
        );
        let state = ui.expect::<TextInputState>("a");
        assert_eq!((state.text(), state.selection()), ("oldx", 0..4));
        let state = ui.expect::<TextInputState>("b");
        assert_eq!((state.text(), state.selection()), ("y", 1..1));
    }

    #[test]
    fn a_click_between_two_letters_of_one_frame_moves_the_caret_between_them() {
        let mut ui = Ui::default();
        let mut engine = Engine::default();
        let input = TextInput::new().id("name").default_text("old");
        frame_with(&mut engine, &ui.store, &input);
        engine.request_focus(vec![FocusRequest::Focus(Id::new("name"))]);
        frame_with(&mut engine, &ui.store, &input);
        type_letter(&mut engine, "x");
        engine.mouse.move_to(point(5.0, 10.0));
        engine.mouse.set_left(true, Instant::now());
        engine.mouse.set_left(false, Instant::now());
        engine
            .keyboard
            .set_mouse_events(engine.mouse.events().len());
        type_letter(&mut engine, "y");
        engine.mouse.move_to(point(150.0, 10.0));
        engine.begin_frame(ui.store.get_mut());
        engine.edit_text(
            ui.store.get_mut(),
            ui.clipboard.as_mut(),
            &mut FakeText::new(),
            Instant::now(),
        );
        let state = ui.expect::<TextInputState>("name");
        assert_eq!((state.text(), state.selection()), ("yoldx", 1..1));
    }

    #[test]
    fn a_read_only_text_input_leaves_typing_and_enter_to_the_app() {
        let mut ui = Ui::default();
        let mut engine = Engine::default();
        let input = TextInput::new()
            .id("key")
            .default_text("abc")
            .read_only(true);
        frame_with(&mut engine, &ui.store, &input);
        tab(&mut engine);
        type_letter(&mut engine, "s");
        press_key(&mut engine, NamedKey::Enter, KeyCode::Enter, false);
        press_key(&mut engine, NamedKey::Escape, KeyCode::Escape, false);
        engine.begin_frame(ui.store.get_mut());
        engine.edit_text(
            ui.store.get_mut(),
            ui.clipboard.as_mut(),
            &mut FakeText::new(),
            Instant::now(),
        );
        let state = ui.expect::<TextInputState>("key");
        assert_eq!((state.text(), state.selection()), ("abc", 0..3));
        assert!(state.cancelled() && !state.submitted() && !state.changed());
        let pressed = engine.input_snapshot().pressed;
        assert_eq!(
            pressed,
            [Key::Tab, Key::Character('s'), Key::Enter, Key::Escape]
        );
    }

    fn compose(engine: &mut Engine, events: &[InputMethodEvent]) {
        for event in events {
            engine.keyboard_mut().push_input_method(event.clone());
        }
    }

    fn edit(engine: &mut Engine, ui: &mut Ui) {
        engine.begin_frame(ui.store.get_mut());
        engine.edit_text(
            ui.store.get_mut(),
            ui.clipboard.as_mut(),
            &mut FakeText::new(),
            Instant::now(),
        );
    }

    fn two_inputs() -> Column {
        let input = |id: &'static str| TextInput::new().id(id).default_text("old").height(20);
        Column::new().gap(0).child(input("a")).child(input("b"))
    }

    fn composing_in_a() -> (Ui, Engine) {
        let mut ui = Ui::default();
        let mut engine = Engine::default();
        frame_with(&mut engine, &ui.store, &two_inputs());
        engine.request_focus(vec![FocusRequest::Focus(Id::new("a"))]);
        frame_with(&mut engine, &ui.store, &two_inputs());
        ui.expect::<TextInputState>("a").set_selection(0..2);
        (ui, engine)
    }

    fn finish_frame(engine: &mut Engine, ui: &mut Ui, root: &dyn Widget) {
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
        edit(engine, ui);
    }

    #[test]
    fn every_composition_in_the_order_of_windows_is_committed_even_the_same_text_twice() {
        use InputMethodEvent::*;
        let (mut ui, mut engine) = composing_in_a();
        for expected in ["\u{304b}d", "\u{304b}\u{304b}d"] {
            compose(&mut engine, &[Enabled, Preedit("\u{304b}".to_string())]);
            edit(&mut engine, &mut ui);
            let state = ui.expect::<TextInputState>("a");
            assert!(!state.changed() && state.text() != expected);
            finish_frame(&mut engine, &mut ui, &two_inputs());

            let commit = Commit("\u{304b}".to_string());
            compose(&mut engine, &[Preedit(String::new()), commit, Disabled]);
            edit(&mut engine, &mut ui);
            let state = ui.expect::<TextInputState>("a");
            assert!(state.changed());
            assert_eq!(state.text(), expected);
            finish_frame(&mut engine, &mut ui, &two_inputs());
        }
    }

    #[test]
    fn keys_wait_for_the_end_of_a_composition_and_cancelling_keeps_the_selection() {
        use InputMethodEvent::*;
        let (mut ui, mut engine) = composing_in_a();
        compose(&mut engine, &[Preedit("ka".to_string())]);
        type_letter(&mut engine, "x");
        for (key, code) in [
            (NamedKey::Tab, KeyCode::Tab),
            (NamedKey::Enter, KeyCode::Enter),
            (NamedKey::Escape, KeyCode::Escape),
        ] {
            press_key(&mut engine, key, code, false);
        }
        edit(&mut engine, &mut ui);
        let snapshot = engine.input_snapshot();
        assert!(snapshot.pressed.is_empty() && snapshot.held.is_empty());
        assert_eq!(focused(&engine), Some(Id::new("a")));
        let state = ui.expect::<TextInputState>("a");
        assert!(!state.changed() && !state.submitted() && !state.cancelled());

        finish_frame(&mut engine, &mut ui, &two_inputs());
        compose(&mut engine, &[Preedit(String::new())]);
        edit(&mut engine, &mut ui);
        let state = ui.expect::<TextInputState>("a");
        assert_eq!((state.text(), state.selection()), ("old", 0..2));

        finish_frame(&mut engine, &mut ui, &two_inputs());
        type_letter(&mut engine, "x");
        compose(&mut engine, &[Commit("\u{e9}".to_string())]);
        type_letter(&mut engine, "y");
        edit(&mut engine, &mut ui);
        let state = ui.expect::<TextInputState>("a");
        assert_eq!(state.text(), "x\u{e9}yd");
    }

    fn control(engine: &mut Engine, letter: &str) {
        let held = Modifiers::from_window(ModifiersState::CONTROL);
        engine.keyboard.set_modifiers(held);
        let key = WindowKey::Character(letter.into());
        let code = PhysicalKey::Code(KeyCode::KeyV);
        engine.keyboard.press(code, &key, None, false);
        engine.keyboard.set_modifiers(Modifiers::default());
    }

    fn pasting_in_a(clipboard: Box<dyn Clipboard>) -> (Ui, Engine) {
        let (mut ui, mut engine) = composing_in_a();
        ui.clipboard = clipboard;
        ui.expect::<TextInputState>("a").set_caret(1);
        control(&mut engine, "v");
        edit(&mut engine, &mut ui);
        (ui, engine)
    }

    fn next_frame(engine: &mut Engine, ui: &mut Ui, now: Instant) {
        frame_without_input(engine, ui, &two_inputs());
        let store = ui.store.get_mut();
        engine.begin_frame(store);
        engine.edit_text(store, ui.clipboard.as_mut(), &mut FakeText::new(), now);
    }

    fn frame_without_input(engine: &mut Engine, ui: &Ui, root: &dyn Widget) {
        let frame_info = FrameInfo {
            delta_time: 0.016,
            scale_factor: 1.0,
            theme: Theme::default(),
        };
        engine.paint_frame(root, &ui.store, WINDOW, &mut FakeText::new(), frame_info);
    }

    fn text_of(ui: &mut Ui, id: &'static str) -> String {
        ui.expect::<TextInputState>(id).text().to_owned()
    }

    #[test]
    fn input_after_a_slow_paste_ends_like_after_an_instant_one() {
        use InputMethodEvent::{Commit, Preedit};
        let steps: [fn(&mut Engine); 7] = [
            |engine| type_letter(engine, "x"),
            |engine| compose(engine, &[Preedit("ka".into())]),
            |engine| compose(engine, &[Preedit(String::new()), Commit("K".into())]),
            |engine| press_key(engine, NamedKey::ArrowLeft, KeyCode::ArrowLeft, false),
            |engine| control(engine, "v"),
            |engine| press_key(engine, NamedKey::Backspace, KeyCode::Backspace, false),
            |engine| press_key(engine, NamedKey::Enter, KeyCode::Enter, false),
        ];
        let mut instant: Box<dyn Clipboard> = Box::default();
        instant.write("PQ");
        let slow = SlowClipboard::default();
        let [direct, held] = [instant, Box::new(slow.clone())].map(|clipboard| {
            let (mut ui, mut engine) = pasting_in_a(clipboard);
            frame_without_input(&mut engine, &ui, &two_inputs());
            for step in steps {
                step(&mut engine);
                edit(&mut engine, &mut ui);
                frame_without_input(&mut engine, &ui, &two_inputs());
            }
            let mut landed = 0;
            while slow.waiting() > 0 {
                assert_eq!(text_of(&mut ui, "a").contains('x'), landed == 1);
                landed += 1;
                assert!(engine.paste_wake > Some(Duration::ZERO));
                slow.answer(Some("PQ"));
                next_frame(&mut engine, &mut ui, Instant::now());
            }
            assert_eq!(engine.paste_wake, None);
            let state = ui.expect::<TextInputState>("a");
            assert!(state.submitted());
            (landed, state.text().to_owned(), state.selection())
        });
        assert_eq!((held.0, direct.0), (2, 0));
        assert_eq!((held.1, held.2), (direct.1.clone(), direct.2));
        assert_eq!(direct.1, "oPQxPKld");
    }

    #[test]
    fn a_paste_lands_in_its_field_after_focus_moved_and_other_keys_reach_the_app() {
        let slow = SlowClipboard::default();
        let (mut ui, mut engine) = pasting_in_a(Box::new(slow.clone()));
        frame_without_input(&mut engine, &ui, &two_inputs());
        control(&mut engine, "s");
        tab(&mut engine);
        type_letter(&mut engine, "n");
        edit(&mut engine, &mut ui);
        assert_eq!(engine.input_snapshot().pressed[0], Key::Character('s'));
        assert_eq!(focused(&engine), Some(Id::new("b")));
        let texts = |ui: &mut Ui| ["a", "b"].map(|id| text_of(ui, id));
        assert_eq!(texts(&mut ui), ["old", "n"]);

        frame_without_input(&mut engine, &ui, &two_inputs());
        control(&mut engine, "v");
        edit(&mut engine, &mut ui);
        assert_eq!(slow.waiting(), 1);
        slow.answer(Some("PQ"));
        next_frame(&mut engine, &mut ui, Instant::now());
        assert!(ui.expect::<TextInputState>("a").changed());
        assert_eq!(texts(&mut ui), ["oPQld", "n"]);
        assert_eq!(slow.waiting(), 1);
        slow.answer(Some("R"));
        next_frame(&mut engine, &mut ui, Instant::now());
        assert!(!ui.expect::<TextInputState>("a").changed());
        assert_eq!(texts(&mut ui), ["oPQld", "nR"]);
    }

    #[test]
    fn a_waiting_paste_follows_the_rules_of_the_field_when_it_lands() {
        let input = |id| TextInput::new().id(id).default_text("old").height(20);
        let with = |a: TextInput| Column::new().gap(0).child(a).child(input("b"));
        type Case<'a> = (&'a str, Column, Option<&'a str>, &'a str);
        let cases: [Case; 8] = [
            ("stays", two_inputs(), None, "oPQxld"),
            ("same text", two_inputs(), Some("old"), "oPQxld"),
            ("other text", two_inputs(), Some("new"), "new"),
            ("too long", with(input("a").max_length(4)), None, "oPld"),
            ("read-only", with(input("a").read_only(true)), None, "old"),
            ("disabled", with(input("a").disabled(true)), None, "oyld"),
            ("hidden", with(input("a").visible(false)), None, "oyld"),
            ("removed", Column::new().child(input("b")), None, "oldy"),
        ];
        for (name, root, set, expected) in cases {
            let slow = SlowClipboard::default();
            let (mut ui, mut engine) = pasting_in_a(Box::new(slow.clone()));
            frame_without_input(&mut engine, &ui, &two_inputs());
            type_letter(&mut engine, "x");
            edit(&mut engine, &mut ui);
            if let Some(text) = set {
                ui.expect::<TextInputState>("a").set_text(text);
            }
            frame_without_input(&mut engine, &ui, &root);
            edit(&mut engine, &mut ui);
            let returns = ["disabled", "hidden", "removed"].contains(&name);
            let root = if returns { two_inputs() } else { root };
            engine.request_focus(vec![FocusRequest::Focus(Id::new("a"))]);
            frame_without_input(&mut engine, &ui, &root);
            if returns {
                type_letter(&mut engine, "y");
            }
            edit(&mut engine, &mut ui);
            frame_without_input(&mut engine, &ui, &root);
            slow.answer(Some("PQ"));
            edit(&mut engine, &mut ui);
            assert_eq!(text_of(&mut ui, "a"), expected, "{name}");
        }
    }

    #[test]
    fn a_held_click_counts_after_the_paste_and_the_paste_is_one_undo_step() {
        let slow = SlowClipboard::default();
        let (mut ui, mut engine) = pasting_in_a(Box::new(slow.clone()));
        frame_without_input(&mut engine, &ui, &two_inputs());
        click_at(&mut engine, point(45.0, 10.0));
        type_letter(&mut engine, "x");
        edit(&mut engine, &mut ui);
        slow.answer(Some("PQ"));
        for expected in ["oPQlxd", "oPQld", "old"] {
            next_frame(&mut engine, &mut ui, Instant::now());
            assert_eq!(text_of(&mut ui, "a"), expected);
            frame_without_input(&mut engine, &ui, &two_inputs());
            control(&mut engine, "z");
            edit(&mut engine, &mut ui);
        }
    }

    #[test]
    fn a_paste_without_an_answer_in_time_drops_every_waiting_paste_but_no_typing() {
        let slow = SlowClipboard::default();
        let (mut ui, mut engine) = pasting_in_a(Box::new(slow.clone()));
        frame_without_input(&mut engine, &ui, &two_inputs());
        type_letter(&mut engine, "x");
        control(&mut engine, "v");
        type_letter(&mut engine, "y");
        tab(&mut engine);
        control(&mut engine, "v");
        type_letter(&mut engine, "z");
        edit(&mut engine, &mut ui);
        let texts = |ui: &mut Ui| ["a", "b"].map(|id| text_of(ui, id));
        assert_eq!(texts(&mut ui), ["old", "old"]);

        let left = engine.paste_wake.unwrap();
        next_frame(&mut engine, &mut ui, Instant::now() + left);
        assert_eq!(texts(&mut ui), ["oxyld", "z"]);
        assert_eq!((engine.paste_wake, slow.waiting()), (None, 1));
    }

    #[test]
    fn the_app_and_a_field_never_read_the_clipboard_at_once() {
        let slow = SlowClipboard::default();
        let (mut ui, mut engine) = pasting_in_a(Box::new(slow.clone()));
        let now = Instant::now();
        ui.request_clipboard();
        assert!(ui.start_clipboard_read(now) > Some(Duration::ZERO));
        assert_eq!(slow.waiting(), 1);
        slow.answer(Some("P"));
        next_frame(&mut engine, &mut ui, now);
        assert_eq!(text_of(&mut ui, "a"), "oPld");
        assert!(ui.start_clipboard_read(now) > Some(Duration::ZERO));

        frame_without_input(&mut engine, &ui, &two_inputs());
        control(&mut engine, "v");
        edit(&mut engine, &mut ui);
        assert_eq!(slow.waiting(), 1);
        slow.answer(Some("Q"));
        ui.receive_clipboard(now);
        assert_eq!(ui.received_clipboard().as_deref(), Some("Q"));
        next_frame(&mut engine, &mut ui, now);
        assert_eq!((text_of(&mut ui, "a"), slow.waiting()), ("oPld".into(), 1));
        slow.answer(Some("R"));
        next_frame(&mut engine, &mut ui, now);
        assert_eq!(text_of(&mut ui, "a"), "oPRld");
    }

    fn click_at(engine: &mut Engine, position: Point) {
        engine.mouse_mut().move_to(position);
        engine.mouse_mut().set_left(true, Instant::now());
        engine.mouse_mut().set_left(false, Instant::now());
    }

    #[test]
    fn a_click_in_the_same_field_commits_before_it_moves_the_caret() {
        let (mut ui, mut engine) = composing_in_a();
        compose(&mut engine, &[InputMethodEvent::Preedit("ka".to_string())]);
        click_at(&mut engine, point(45.0, 10.0));
        type_letter(&mut engine, "x");
        edit(&mut engine, &mut ui);
        assert_eq!(ui.expect::<TextInputState>("a").text(), "kadx");
    }

    fn commits_after_a_click_in_a(click_again: bool, expected: [&str; 2]) {
        let (mut ui, mut engine) = composing_in_a();
        compose(&mut engine, &[InputMethodEvent::Preedit("ka".to_string())]);
        click_at(&mut engine, point(45.0, 10.0));
        edit(&mut engine, &mut ui);
        assert_eq!(ui.expect::<TextInputState>("a").text(), "kad");
        finish_frame(&mut engine, &mut ui, &two_inputs());
        if click_again {
            click_at(&mut engine, point(5.0, 10.0));
        }
        for expected in expected {
            compose(&mut engine, &[InputMethodEvent::Commit("ka".to_string())]);
            edit(&mut engine, &mut ui);
            assert_eq!(ui.expect::<TextInputState>("a").text(), expected);
            finish_frame(&mut engine, &mut ui, &two_inputs());
        }
    }

    #[test]
    fn a_late_commit_after_a_click_in_the_same_field_is_ignored_once() {
        commits_after_a_click_in_a(false, ["kad", "kadka"]);
    }

    #[test]
    fn a_later_click_in_the_same_field_makes_the_same_commit_count() {
        commits_after_a_click_in_a(true, ["kakad", "kakakad"]);
    }

    #[test]
    fn the_preedit_and_its_range_travel_from_the_window_to_the_screen() {
        let shapes = |range| {
            let (mut ui, mut engine) = composing_in_a();
            let preedit = Ime::Preedit("kana".to_string(), range);
            compose(&mut engine, &InputMethodEvent::from_window(preedit));
            edit(&mut engine, &mut ui);
            finish_frame(&mut engine, &mut ui, &two_inputs());
            let is_preedit = |(_, element): &(_, DrawElement)| match element {
                DrawElement::Text(text) => text.text == "kanad",
                DrawElement::Shape(_) => false,
            };
            assert_eq!(
                engine.draw_queue.iter().filter(|at| is_preedit(at)).count(),
                1
            );
            engine.draw_queue.iter().count()
        };
        let hidden_caret = shapes(None);
        assert_eq!(shapes(Some((4, 4))), hidden_caret + 1);
        assert_eq!(shapes(Some((0, 2))), hidden_caret + 2);
    }

    mod text_area {
        use super::*;
        use crate::{TextArea, TextAreaState};

        const LINES: &str = "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight";

        fn area() -> TextArea {
            let area = TextArea::new().id("a").default_text(LINES);
            area.width(100).height(72)
        }

        fn frame(engine: &mut Engine, ui: &mut Ui, root: &dyn Widget) -> bool {
            edit(engine, ui);
            let window = Size {
                width: 400.0,
                height: 100.0,
            };
            let frame_info = FrameInfo {
                delta_time: 0.016,
                scale_factor: 1.0,
                theme: Theme::default(),
            };
            let mut text = FakeText::new();
            let request = engine.paint_frame(root, &ui.store, window, &mut text, frame_info);
            request.wants_frame
        }

        fn settle(engine: &mut Engine, ui: &mut Ui, root: &dyn Widget) {
            assert!((0..300).any(|_| !frame(engine, ui, root)));
        }

        fn shown(root: &dyn Widget) -> (Engine, Ui) {
            let (mut engine, mut ui) = (Engine::default(), Ui::default());
            frame(&mut engine, &mut ui, root);
            frame(&mut engine, &mut ui, root);
            (engine, ui)
        }

        fn click(engine: &mut Engine, x: f32, y: f32) {
            engine.mouse.move_to(point(x, y));
            engine.mouse.set_left(true, Instant::now());
            engine.mouse.set_left(false, Instant::now());
        }

        fn state(ui: &mut Ui) -> &mut TextAreaState {
            ui.expect::<TextAreaState>("a")
        }

        fn drawn(engine: &Engine) -> (f32, usize) {
            let mut texts = engine.draw_queue.iter().filter_map(|(_, element)| {
                let DrawElement::Text(text) = element else {
                    return None;
                };
                let lines = text.laid_out.as_ref()?.layout_runs().count();
                Some((text.position.y, lines))
            });
            texts.next().unwrap()
        }

        #[test]
        fn its_height_follows_the_text_and_width_in_the_same_frame() {
            let text = "several words that wrap in a narrow field";
            let sized = |width: i32| {
                let area = TextArea::new().id("a").default_text(text);
                area.width(width).height(32)
            };
            let (mut engine, mut ui) = (Engine::default(), Ui::default());
            for width in [400, 100, 60, 400] {
                frame(&mut engine, &mut ui, &sized(width));
                let lines = drawn(&engine).1;
                assert_eq!(lines == 1, width == 400);
                let hidden = (lines - 1) as f32 * 20.0;
                assert_eq!(state(&mut ui).max_offset(), point(0.0, hidden));
            }
            state(&mut ui).set_text("a\nb\n\n");
            frame(&mut engine, &mut ui, &sized(400));
            assert_eq!(state(&mut ui).max_offset().y, 60.0);
        }

        #[test]
        fn the_offset_follows_the_wheel_and_the_app_even_when_disabled() {
            for disabled in [false, true] {
                let area = area().disabled(disabled);
                let (mut engine, mut ui) = shown(&area);
                assert_eq!(state(&mut ui).max_offset(), point(0.0, 100.0));
                engine.mouse.move_to(point(50.0, 30.0));
                engine.mouse.add_wheel(point(0.0, -30.0));
                frame(&mut engine, &mut ui, &area);
                assert_eq!(state(&mut ui).offset(), point(0.0, 30.0));
                assert_eq!(drawn(&engine).0, 6.0 - 30.0);

                state(&mut ui).set_offset(point(5.0, 500.0));
                frame(&mut engine, &mut ui, &area);
                assert_eq!(state(&mut ui).offset(), point(0.0, 100.0));
                assert_eq!(drawn(&engine).0, 6.0 - 100.0);

                click(&mut engine, 50.0, 30.0);
                frame(&mut engine, &mut ui, &area);
                assert_eq!(focused(&engine).is_none(), disabled);
                assert_eq!(state(&mut ui).offset().y, 100.0);
            }
        }

        #[test]
        fn clicks_and_vertical_keys_find_the_right_line_after_scrolling() {
            let (mut engine, mut ui) = shown(&area());
            state(&mut ui).set_offset(point(0.0, 40.0));
            frame(&mut engine, &mut ui, &area());
            let caret = |text: &str| LINES.find(text).unwrap();
            click(&mut engine, 10.0, 16.0);
            frame(&mut engine, &mut ui, &area());
            assert_eq!(state(&mut ui).caret(), caret("three"));
            for (key, code, expected) in [
                (NamedKey::ArrowDown, KeyCode::ArrowDown, "four"),
                (NamedKey::ArrowUp, KeyCode::ArrowUp, "three"),
                (NamedKey::PageDown, KeyCode::PageDown, "five"),
                (NamedKey::PageUp, KeyCode::PageUp, "three"),
            ] {
                press_key(&mut engine, key, code, false);
                frame(&mut engine, &mut ui, &area());
                assert_eq!(state(&mut ui).caret(), caret(expected));
            }
            state(&mut ui).set_text("ab\ncd");
            frame(&mut engine, &mut ui, &area());
            click(&mut engine, 90.0, 68.0);
            frame(&mut engine, &mut ui, &area());
            assert_eq!(state(&mut ui).caret(), 5);
        }

        #[test]
        fn a_press_on_the_scrollbar_focuses_without_moving_the_caret() {
            let (mut engine, mut ui) = shown(&area());
            state(&mut ui).set_selection(1..3);
            engine.mouse.move_to(point(94.0, 60.0));
            engine.mouse.set_left(true, Instant::now());
            frame(&mut engine, &mut ui, &area());
            engine.mouse.move_to(point(94.0, 5.0));
            for _ in 0..60 {
                frame(&mut engine, &mut ui, &area());
            }
            assert_eq!(focused(&engine), Some(Id::new("a")));
            assert!(state(&mut ui).offset().y > 0.0);
            assert_eq!(state(&mut ui).selection(), 1..3);
        }

        #[test]
        fn the_last_text_pixel_places_the_caret_and_the_scrollbar_strip_does_not() {
            for (x, caret) in [(87.5, 3), (88.0, 0), (99.5, 0)] {
                let (mut engine, mut ui) = shown(&area());
                state(&mut ui).set_caret(0);
                click(&mut engine, x, 16.0);
                frame(&mut engine, &mut ui, &area());
                assert_eq!(focused(&engine), Some(Id::new("a")));
                assert_eq!(state(&mut ui).caret(), caret, "{x}");
                let mut texts = engine.draw_queue.iter().filter_map(|(_, element)| {
                    let DrawElement::Text(text) = element else {
                        return None;
                    };
                    Some(text.bounds.right())
                });
                assert_eq!(texts.next(), Some(88.0));
            }
        }

        #[test]
        fn a_selection_is_only_drawn_on_visible_lines_and_the_area_is_one_tab_stop() {
            let text = "word\n".repeat(300);
            let area = TextArea::new().id("a").default_text(text).height(72);
            let input = TextInput::new().id("b");
            let root = Column::new().gap(0).child(area).child(input);
            let (mut engine, mut ui) = shown(&root);
            state(&mut ui).set_selection(0..usize::MAX);
            let before = engine.draw_queue.iter().count();
            tab(&mut engine);
            frame(&mut engine, &mut ui, &root);
            frame(&mut engine, &mut ui, &root);
            assert_eq!(state(&mut ui).selection(), 0..1500);
            let added = engine.draw_queue.iter().count() - before;
            assert!((3..=6).contains(&added), "{added}");
            tab(&mut engine);
            frame(&mut engine, &mut ui, &root);
            assert_eq!(focused(&engine), Some(Id::new("b")));
        }

        fn long_texts() -> [String; 2] {
            [
                "several words that wrap",
                "\u{5d0}\u{5d1}\u{5d2} \u{5d3}\u{5d4}\u{5d5} \u{5d6}\u{5d7}",
            ]
            .map(|line| format!("{line} {line}\n").repeat(20))
        }

        fn focused_on(root: &dyn Widget, text: &str) -> (Engine, Ui) {
            let (mut engine, mut ui) = shown(root);
            state(&mut ui).set_text(text);
            engine.request_focus(vec![FocusRequest::Focus(Id::new("a"))]);
            frame(&mut engine, &mut ui, root);
            frame(&mut engine, &mut ui, root);
            (engine, ui)
        }

        fn caret_top(engine: &Engine) -> f32 {
            engine.composition_target().unwrap().area.y()
        }

        fn scroll_away(engine: &mut Engine, ui: &mut Ui, offset: f32) {
            state(ui).set_offset(point(0.0, offset));
            for _ in 0..3 {
                frame(engine, ui, &area());
            }
            let max_offset = state(ui).max_offset().y;
            assert_eq!(state(ui).offset().y, offset.min(max_offset));
        }

        #[test]
        fn every_edit_and_movement_shows_the_caret_with_a_line_around_it() {
            use NamedKey::*;
            let press = |engine: &mut Engine, key: WindowKey, code, control| {
                let held = if control {
                    ModifiersState::CONTROL
                } else {
                    ModifiersState::empty()
                };
                engine.keyboard.set_modifiers(Modifiers::from_window(held));
                engine
                    .keyboard
                    .press(PhysicalKey::Code(code), &key, None, false);
                engine.keyboard.set_modifiers(Modifiers::default());
            };
            let letter = |letter: &str| WindowKey::Character(letter.into());
            for text in long_texts() {
                let (mut engine, mut ui) = focused_on(&area(), &text);
                ui.clipboard.write("one\ntwo");
                let keys = [
                    (letter("a"), KeyCode::KeyA, false),
                    (WindowKey::Named(Backspace), KeyCode::Backspace, false),
                    (letter("z"), KeyCode::KeyZ, true),
                    (letter("v"), KeyCode::KeyV, true),
                    (WindowKey::Named(Enter), KeyCode::Enter, false),
                    (WindowKey::Named(ArrowDown), KeyCode::ArrowDown, false),
                    (WindowKey::Named(ArrowUp), KeyCode::ArrowUp, false),
                    (WindowKey::Named(ArrowLeft), KeyCode::ArrowLeft, false),
                    (WindowKey::Named(PageDown), KeyCode::PageDown, false),
                    (WindowKey::Named(PageUp), KeyCode::PageUp, false),
                ];
                for away in [0.0, f32::MAX] {
                    for (key, code, control) in keys.clone() {
                        state(&mut ui).set_caret(text.len() / 2);
                        frame(&mut engine, &mut ui, &area());
                        assert!((15.0..=37.0).contains(&caret_top(&engine)));
                        scroll_away(&mut engine, &mut ui, away);
                        let before = (state(&mut ui).caret(), state(&mut ui).text().len());
                        if key == letter("a") {
                            type_letter(&mut engine, "a");
                        } else {
                            press(&mut engine, key, code, control);
                        }
                        frame(&mut engine, &mut ui, &area());
                        let after = (state(&mut ui).caret(), state(&mut ui).text().len());
                        assert_ne!(before, after, "{code:?}");
                        let top = caret_top(&engine);
                        assert!((15.0..=37.0).contains(&top), "{code:?} {top}");
                    }
                }
            }
        }

        #[test]
        fn focus_and_size_changes_show_the_caret_and_the_ends_have_no_extra_room() {
            for text in long_texts() {
                let input = TextInput::new().id("b");
                let root = Column::new().gap(0).child(area()).child(input);
                let (mut engine, mut ui) = shown(&root);
                state(&mut ui).set_text(text.clone());
                state(&mut ui).set_selection(0..text.len() / 2);
                frame(&mut engine, &mut ui, &root);
                assert_eq!(state(&mut ui).offset().y, 0.0);
                tab(&mut engine);
                frame(&mut engine, &mut ui, &root);
                frame(&mut engine, &mut ui, &root);
                assert_eq!(state(&mut ui).selection(), 0..text.len() / 2);
                assert_eq!(caret_top(&engine), 37.0);

                let narrow = area().width(60);
                frame(&mut engine, &mut ui, &narrow);
                assert!((15.0..=37.0).contains(&caret_top(&engine)));
                state(&mut ui).set_caret(0);
                frame(&mut engine, &mut ui, &narrow);
                assert_eq!(state(&mut ui).offset().y, 0.0);
                assert_eq!(caret_top(&engine), 6.0);
                state(&mut ui).set_caret(usize::MAX);
                frame(&mut engine, &mut ui, &narrow);
                assert_eq!(state(&mut ui).offset(), state(&mut ui).max_offset());
                assert_eq!(caret_top(&engine), 46.0);

                let tiny = area().height(24);
                state(&mut ui).set_caret(text.len() / 2);
                frame(&mut engine, &mut ui, &tiny);
                assert_eq!(caret_top(&engine), 2.0);
            }
        }

        #[test]
        fn the_pointer_never_moves_the_text_inside_the_field() {
            for text in long_texts() {
                let (mut engine, mut ui) = focused_on(&area(), &text);
                scroll_away(&mut engine, &mut ui, 215.0);
                for y in [1.0, 71.0] {
                    let before = state(&mut ui).caret();
                    click(&mut engine, 20.0, y);
                    for _ in 0..3 {
                        frame(&mut engine, &mut ui, &area());
                        assert_eq!(state(&mut ui).offset().y, 215.0);
                    }
                    assert_ne!(state(&mut ui).caret(), before);
                }
                engine.mouse.set_left(true, Instant::now());
                engine.mouse.move_to(point(60.0, 1.0));
                frame(&mut engine, &mut ui, &area());
                assert!(!state(&mut ui).selection().is_empty());
                assert_eq!(state(&mut ui).offset().y, 215.0);
                engine.mouse.set_left(false, Instant::now());

                let (mut engine, mut ui) = shown(&area());
                state(&mut ui).set_text(text);
                frame(&mut engine, &mut ui, &area());
                engine.mouse.move_to(point(94.0, 10.0));
                engine.mouse.set_left(true, Instant::now());
                for _ in 0..3 {
                    frame(&mut engine, &mut ui, &area());
                    assert_eq!(state(&mut ui).offset().y, 0.0);
                }
                assert_eq!(focused(&engine), Some(Id::new("a")));
            }
        }

        #[test]
        fn a_drag_held_past_an_edge_keeps_scrolling_and_selecting_until_the_end() {
            for text in long_texts() {
                let (mut engine, mut ui) = focused_on(&area(), &text);
                scroll_away(&mut engine, &mut ui, 215.0);
                engine.mouse.move_to(point(50.0, 30.0));
                engine.mouse.set_left(true, Instant::now());
                frame(&mut engine, &mut ui, &area());
                let anchor = state(&mut ui).caret();
                for (y, forward) in [(5000.0, true), (-5000.0, false)] {
                    engine.mouse.move_to(point(50.0, y));
                    let mut last = state(&mut ui).offset().y;
                    for step in 0..200 {
                        std::thread::sleep(std::time::Duration::from_millis(1));
                        frame(&mut engine, &mut ui, &area());
                        let offset = state(&mut ui).offset().y;
                        assert!(offset == last || (offset > last) == forward);
                        assert!(step > 0 || offset != last);
                        last = offset;
                    }
                    let end = if forward {
                        state(&mut ui).max_offset().y
                    } else {
                        0.0
                    };
                    assert_eq!(last, end);
                    let selection = state(&mut ui).selection();
                    let (fixed, moving) = if forward {
                        (selection.start, text.len() - selection.end)
                    } else {
                        (selection.end, selection.start)
                    };
                    assert_eq!(fixed, anchor);
                    assert!(moving < 30, "{selection:?}");
                }
            }
        }

        #[test]
        fn typing_while_the_wheel_still_glides_keeps_the_caret_visible() {
            let [text, _] = long_texts();
            let (mut engine, mut ui) = focused_on(&area(), &text);
            for caret in [0, text.len() / 2] {
                state(&mut ui).set_caret(caret);
                frame(&mut engine, &mut ui, &area());
            }
            engine.mouse.move_to(point(50.0, 30.0));
            engine.mouse.add_wheel_notches(point(0.0, -60.0));
            frame(&mut engine, &mut ui, &area());
            type_letter(&mut engine, "a");
            for _ in 0..40 {
                frame(&mut engine, &mut ui, &area());
            }
            assert!((15.0..=37.0).contains(&caret_top(&engine)));
        }

        #[test]
        fn a_held_drag_catches_up_with_the_wheel_without_moving_the_pointer() {
            for text in long_texts() {
                for precise in [true, false] {
                    let (mut engine, mut ui) = focused_on(&area(), &text);
                    scroll_away(&mut engine, &mut ui, 0.0);
                    engine.mouse.move_to(point(50.0, 10.0));
                    engine.mouse.set_left(true, Instant::now());
                    frame(&mut engine, &mut ui, &area());
                    let anchor = state(&mut ui).caret();
                    engine.mouse.move_to(point(50.0, 50.0));
                    settle(&mut engine, &mut ui, &area());
                    let before = state(&mut ui).caret();
                    if precise {
                        engine.mouse.add_wheel(point(0.0, -100.0));
                    } else {
                        engine.mouse.add_wheel_notches(point(0.0, -100.0));
                    }
                    settle(&mut engine, &mut ui, &area());
                    assert_eq!(state(&mut ui).offset().y, 100.0);
                    let caught_up = state(&mut ui).caret();
                    assert!(caught_up > before);
                    assert_eq!(state(&mut ui).selection(), anchor..caught_up);
                    engine.mouse.move_to(point(50.5, 50.0));
                    settle(&mut engine, &mut ui, &area());
                    assert_eq!(state(&mut ui).caret(), caught_up);
                }
            }
        }

        #[test]
        fn keys_win_over_a_drag_whose_release_never_arrived() {
            for text in long_texts() {
                let (mut engine, mut ui) = focused_on(&area(), &text);
                scroll_away(&mut engine, &mut ui, 215.0);
                engine.mouse.move_to(point(50.0, 30.0));
                engine.mouse.set_left(true, Instant::now());
                frame(&mut engine, &mut ui, &area());
                engine.mouse.move_to(point(50.0, 100.0));
                frame(&mut engine, &mut ui, &area());
                engine.mouse.add_wheel(point(0.0, -30.0));
                frame(&mut engine, &mut ui, &area());
                assert!(!state(&mut ui).selection().is_empty());
                press_key(
                    &mut engine,
                    NamedKey::ArrowRight,
                    KeyCode::ArrowRight,
                    false,
                );
                frame(&mut engine, &mut ui, &area());
                let caret = state(&mut ui).caret();
                settle(&mut engine, &mut ui, &area());
                assert_eq!(state(&mut ui).selection(), caret..caret);
                type_letter(&mut engine, "a");
                settle(&mut engine, &mut ui, &area());
                assert_eq!(state(&mut ui).selection(), caret + 1..caret + 1);

                engine.mouse.move_to(point(50.0, 40.0));
                frame(&mut engine, &mut ui, &area());
                assert!(!state(&mut ui).selection().is_empty());
                state(&mut ui).set_caret(caret);
                engine.mouse.enter();
                engine.mouse.move_to(point(20.0, 20.0));
                settle(&mut engine, &mut ui, &area());
                assert_eq!(state(&mut ui).selection(), caret..caret);
            }
        }

        fn inside_a_view(area_height: i32, above: i32) -> ScrollView {
            let space = |height: i32| Label::new("").height(height);
            let content = Column::new()
                .gap(0)
                .child(space(above))
                .child(area().height(area_height))
                .child(space(300));
            ScrollView::new(content).id("outer").height(100)
        }

        fn outer(ui: &mut Ui) -> &mut ScrollViewState {
            ui.expect::<ScrollViewState>("outer")
        }

        #[test]
        fn an_outer_view_follows_the_caret_of_a_taller_text_area_and_nothing_else() {
            for text in long_texts() {
                for height in [2000, 300] {
                    let view = inside_a_view(height, 30);
                    let (mut engine, mut ui) = focused_on(&view, &text);
                    settle(&mut engine, &mut ui, &view);
                    let middle = text.len() / 2;
                    for caret in [usize::MAX, 0, middle] {
                        state(&mut ui).set_caret(caret);
                        settle(&mut engine, &mut ui, &view);
                        let top = caret_top(&engine);
                        assert!((1.0..=79.0).contains(&top), "{height} {caret} {top}");
                    }
                    for (key, code) in [
                        (NamedKey::ArrowDown, KeyCode::ArrowDown),
                        (NamedKey::ArrowUp, KeyCode::ArrowUp),
                        (NamedKey::PageUp, KeyCode::PageUp),
                        (NamedKey::Enter, KeyCode::Enter),
                        (NamedKey::Backspace, KeyCode::Backspace),
                    ] {
                        for away in [0.0, 5000.0] {
                            state(&mut ui).set_caret(middle);
                            settle(&mut engine, &mut ui, &view);
                            outer(&mut ui).set_offset(point(0.0, away));
                            settle(&mut engine, &mut ui, &view);
                            let hidden = !(1.0..=79.0).contains(&caret_top(&engine));
                            assert!(hidden || height == 300);
                            press_key(&mut engine, key, code, false);
                            settle(&mut engine, &mut ui, &view);
                            let top = caret_top(&engine);
                            let first_line = height == 2000 && code == KeyCode::PageUp;
                            let highest = if first_line { 6.0 } else { 19.0 };
                            assert!((highest..=61.0).contains(&top), "{height} {code:?} {top}");
                        }
                    }

                    let inner = state(&mut ui).offset();
                    let before = outer(&mut ui).offset().y;
                    engine.mouse.leave();
                    outer(&mut ui).set_offset(point(0.0, before + 7.0));
                    for _ in 0..5 {
                        frame(&mut engine, &mut ui, &view);
                        assert_eq!(outer(&mut ui).offset().y, before + 7.0);
                        assert_eq!(state(&mut ui).offset(), inner);
                    }
                    for y in [1.0, 99.0] {
                        engine.mouse.enter();
                        click(&mut engine, 50.0, y);
                        settle(&mut engine, &mut ui, &view);
                        assert_eq!(outer(&mut ui).offset().y, before + 7.0);
                        assert_eq!(state(&mut ui).offset(), inner);
                    }
                }
            }
        }

        #[test]
        fn an_outer_view_stays_still_while_the_whole_text_area_is_visible() {
            for text in long_texts() {
                let view = inside_a_view(72, 100);
                let (mut engine, mut ui) = focused_on(&view, &text);
                settle(&mut engine, &mut ui, &view);
                for shift in [72.0, 86.0, 100.0] {
                    outer(&mut ui).set_offset(point(0.0, shift));
                    for caret in [0, usize::MAX, text.len() / 2] {
                        state(&mut ui).set_caret(caret);
                        frame(&mut engine, &mut ui, &view);
                        type_letter(&mut engine, "a");
                        settle(&mut engine, &mut ui, &view);
                        assert_eq!(outer(&mut ui).offset().y, shift);
                    }
                }
            }
        }

        #[test]
        fn a_composition_on_a_later_line_places_the_candidates_there() {
            let (mut engine, mut ui) = shown(&area());
            engine.request_focus(vec![FocusRequest::Focus(Id::new("a"))]);
            state(&mut ui).set_caret(5);
            frame(&mut engine, &mut ui, &area());
            frame(&mut engine, &mut ui, &area());
            let target = engine.composition_target().unwrap();
            assert_eq!((target.field, target.area.y()), (Id::new("a"), 26.0));
            let preedit = Ime::Preedit("several words here".to_string(), Some((0, 18)));
            compose(&mut engine, &InputMethodEvent::from_window(preedit));
            frame(&mut engine, &mut ui, &area());
            let target = engine.composition_target().unwrap();
            assert_eq!(target.area.y(), 26.0);
            assert!(target.area.x() >= 10.0 && target.area.right() <= 88.0);
            assert!(target.area.width() > 20.0);
            assert_eq!(state(&mut ui).text(), LINES);
        }

        #[cfg(feature = "accessibility")]
        #[test]
        fn a_screen_reader_sees_one_node_that_scrolls_and_no_unfinished_text() {
            use accesskit::Action::{ScrollDown, ScrollUp};
            let (mut engine, mut ui) = (Engine::default(), Ui::default());
            engine.accessibility.set_active(true);
            settle(&mut engine, &mut ui, &area());
            let node = reported(&engine, "a");
            assert_eq!(engine.accessibility.tree("window", 1.0).nodes.len(), 2 + 8);
            assert!(node.children().len() == 8 && node.clips_children());
            assert_eq!(
                (node.scroll_y(), node.scroll_y_max()),
                (Some(0.0), Some(100.0))
            );
            assert!(node.supports_action(ScrollDown) && !node.supports_action(ScrollUp));

            engine
                .accessibility
                .receive(&request(ScrollDown, Id::new("a")));
            settle(&mut engine, &mut ui, &area());
            let offset = state(&mut ui).offset().y;
            assert!(offset > 0.0);
            assert_eq!(reported(&engine, "a").scroll_y(), Some(f64::from(offset)));

            let (mut engine, mut ui) = focused_on(&area(), "one");
            engine.accessibility.set_active(true);
            let preedit = Ime::Preedit("two".to_string(), None);
            compose(&mut engine, &InputMethodEvent::from_window(preedit));
            settle(&mut engine, &mut ui, &area());
            assert_eq!(reported(&engine, "a").value(), None);
        }

        #[cfg(feature = "accessibility")]
        #[test]
        fn a_screen_reader_follows_every_change_and_gets_the_text_only_when_it_changed() {
            fn text_of(reader: &accesskit_consumer::Tree) -> String {
                let field = reader.state().focus().unwrap();
                field.document_range().text()
            }
            for text in long_texts() {
                let above = |height: i32| {
                    Column::new()
                        .gap(0)
                        .child(Label::new("").height(height))
                        .child(area())
                };
                let mut root = above(0);
                let (mut engine, mut ui) = focused_on(&root, &text);
                engine.accessibility.set_active(true);
                frame(&mut engine, &mut ui, &root);
                let first = engine.accessibility.changes("window", 2.0);
                let mut reader = accesskit_consumer::Tree::new(first, true);
                assert_eq!(text_of(&reader), text);
                let runs = |update: &accesskit::TreeUpdate| {
                    let nodes = update.nodes.iter();
                    nodes
                        .filter(|(_, node)| node.role() == accesskit::Role::TextRun)
                        .count()
                };
                for step in 0..6 {
                    match step {
                        0 => state(&mut ui).set_caret(3),
                        1 => state(&mut ui).set_offset(point(0.0, 30.0)),
                        2 => root = above(10),
                        3 => type_letter(&mut engine, "a"),
                        4 => state(&mut ui).set_text("short"),
                        _ => state(&mut ui).set_text(text.clone()),
                    }
                    settle(&mut engine, &mut ui, &root);
                    let update = engine.accessibility.changes("window", 2.0);
                    assert_eq!(runs(&update) > 0, step > 2, "{step}");
                    reader.update_and_process_changes(update, &mut Ignore);
                    assert_eq!(text_of(&reader), state(&mut ui).text());

                    let field = reader.state().focus().unwrap();
                    let caret = field.text_selection_focus().unwrap();
                    let position = state(&mut ui).caret();
                    let before = state(&mut ui).text()[..position].chars().count();
                    assert_eq!(caret.to_global_usv_index(), before);
                    let boxes = field.document_range().bounding_boxes();
                    let top = f64::from(drawn(&engine).0) * 2.0;
                    assert!((boxes[0].y0 - top).abs() < 0.01, "{step}");
                    let bounds = field.bounding_box().unwrap();
                    assert_eq!(bounds.y0, if step < 2 { 0.0 } else { 20.0 });
                    assert_eq!(bounds.height(), 144.0);
                }
                let again = engine.accessibility.changes("window", 2.0);
                assert_eq!(runs(&again), 0);
                engine.accessibility.forget_sent();
                let whole = engine.accessibility.changes("window", 2.0);
                let reader = accesskit_consumer::Tree::new(whole, true);
                assert_eq!(text_of(&reader), text);
            }
        }

        #[cfg(feature = "accessibility")]
        #[test]
        fn a_field_that_moves_leaves_and_returns_keeps_its_text_for_a_screen_reader() {
            let (mut engine, mut ui) = focused_on(&area(), LINES);
            engine.accessibility.set_active(true);
            frame(&mut engine, &mut ui, &area());
            let first = engine.accessibility.changes("window", 1.0);
            let mut reader = accesskit_consumer::Tree::new(first, true);
            let roots: [(bool, Column); 6] = [
                (true, Column::new().child(Row::new().child(area()))),
                (false, Column::new().child(area().visible(false))),
                (true, Column::new().child(area())),
                (false, Column::new()),
                (true, Column::new().child(area())),
                (true, Column::new().child(Row::new()).child(area())),
            ];
            let id = Id::new("a").to_hash();
            for (is_shown, root) in roots {
                settle(&mut engine, &mut ui, &root);
                let update = engine.accessibility.changes("window", 1.0);
                reader.update_and_process_changes(update, &mut Ignore);
                let nodes = reader.state().root();
                let mut fields = Vec::new();
                let mut open: Vec<_> = nodes.children().collect();
                while let Some(node) = open.pop() {
                    if node.is_text_input() {
                        assert_eq!(node.locate().0, accesskit::NodeId(id));
                        fields.push(node.document_range().text());
                    }
                    open.extend(node.children());
                }
                let expected: &[&str] = if is_shown { &[LINES] } else { &[] };
                assert_eq!(fields, expected);
            }
        }

        #[cfg(feature = "accessibility")]
        #[test]
        fn a_screen_reader_keeps_the_committed_text_and_caret_while_composing() {
            let (mut engine, mut ui) = focused_on(&area(), "one two");
            engine.accessibility.set_active(true);
            state(&mut ui).set_selection(0..3);
            settle(&mut engine, &mut ui, &area());
            let read = |engine: &Engine| {
                let tree = engine.accessibility.tree("window", 1.0);
                let reader = accesskit_consumer::Tree::new(tree, true);
                let field = reader.state().focus().unwrap();
                let selected = field.text_selection().unwrap().text();
                (field.document_range().text(), selected)
            };
            let committed = ("one two".to_string(), "one".to_string());
            assert_eq!(read(&engine), committed);
            let preedit = Ime::Preedit("xyz".to_string(), None);
            compose(&mut engine, &InputMethodEvent::from_window(preedit));
            settle(&mut engine, &mut ui, &area());
            assert_eq!(read(&engine), committed);
            compose(
                &mut engine,
                &InputMethodEvent::from_window(Ime::Commit("xyz".to_string())),
            );
            settle(&mut engine, &mut ui, &area());
            assert_eq!(read(&engine), ("xyz two".to_string(), String::new()));
        }

        #[cfg(feature = "accessibility")]
        fn ask(engine: &mut Engine, action: accesskit::Action, data: accesskit::ActionData) {
            let data = Some(data);
            engine.accessibility.receive(&accesskit::ActionRequest {
                data,
                ..request(action, Id::new("a"))
            });
        }

        #[cfg(feature = "accessibility")]
        fn ask_text(engine: &mut Engine, action: accesskit::Action, text: &str) {
            ask(engine, action, accesskit::ActionData::Value(text.into()));
        }

        #[cfg(feature = "accessibility")]
        fn ask_selection(engine: &mut Engine, ends: [usize; 2]) {
            let tree = engine.accessibility.tree("window", 1.0);
            let reader = accesskit_consumer::Tree::new(tree, true);
            let nodes = reader.state();
            let id = accesskit::NodeId(Id::new("a").to_hash());
            let mut open: Vec<_> = nodes.root().children().collect();
            let field = loop {
                let node = open.pop().unwrap();
                if node.locate().0 == id {
                    break node;
                }
                open.extend(node.children());
            };
            let at = |index| field.text_position_from_global_usv_index(index).unwrap();
            let mut range = at(ends[0].min(ends[1])).to_degenerate_range();
            range.set_end(at(ends[0].max(ends[1])));
            let mut selection = range.to_text_selection();
            if ends[0] > ends[1] {
                std::mem::swap(&mut selection.anchor, &mut selection.focus);
            }
            let data = accesskit::ActionData::SetTextSelection(selection);
            ask(engine, accesskit::Action::SetTextSelection, data);
        }

        #[cfg(feature = "accessibility")]
        #[test]
        fn a_screen_reader_sets_the_text_as_one_edit_of_the_user() {
            use accesskit::Action::{ReplaceSelectedText, SetValue};

            for (action, limit, given, text) in [
                (SetValue, None, "x\u{7}\r\ny", "x\ny"),
                (SetValue, None, "", ""),
                (SetValue, Some(3), "abcdef", "abc"),
                (ReplaceSelectedText, None, "X", "oXe two"),
                (ReplaceSelectedText, None, "", "oe two"),
                (ReplaceSelectedText, Some(8), "XYZ", "oXYe two"),
            ] {
                let mut root = TextArea::new().id("a").default_text("one two");
                if let Some(limit) = limit {
                    root = root.max_length(limit);
                }
                let (mut engine, mut ui) = shown(&root);
                engine.accessibility.set_active(true);
                state(&mut ui).set_selection(1..2);
                frame(&mut engine, &mut ui, &root);
                ask_text(&mut engine, action, given);
                frame(&mut engine, &mut ui, &root);
                assert_eq!(state(&mut ui).text(), text);
                assert!(state(&mut ui).changed());
                assert_eq!(focused(&engine), None);
                frame(&mut engine, &mut ui, &root);
                assert!(!state(&mut ui).changed());

                engine.request_focus(vec![FocusRequest::Focus(Id::new("a"))]);
                frame(&mut engine, &mut ui, &root);
                let control = Modifiers::from_window(ModifiersState::CONTROL);
                engine.keyboard.set_modifiers(control);
                let code = PhysicalKey::Code(KeyCode::KeyZ);
                let key = WindowKey::Character("z".into());
                engine.keyboard.press(code, &key, None, false);
                frame(&mut engine, &mut ui, &root);
                assert_eq!(state(&mut ui).text(), "one two");
            }
        }

        #[cfg(feature = "accessibility")]
        #[test]
        fn a_screen_reader_edits_single_lines_and_passwords_by_character() {
            for is_password in [false, true] {
                let root = TextInput::new().id("a").password(is_password);
                let (mut engine, mut ui) = shown(&root);
                engine.accessibility.set_active(true);
                frame(&mut engine, &mut ui, &root);
                let action = accesskit::Action::SetValue;
                ask_text(&mut engine, action, "\u{e9}\u{1f600}x\ny\n");
                frame(&mut engine, &mut ui, &root);
                ask_selection(&mut engine, [1, 2]);
                let action = accesskit::Action::ReplaceSelectedText;
                ask_text(&mut engine, action, "-");
                frame(&mut engine, &mut ui, &root);
                let state = ui.expect::<TextInputState>("a");
                assert_eq!((state.text(), state.caret()), ("\u{e9}-x y", 3));
            }
        }

        #[cfg(feature = "accessibility")]
        #[test]
        fn a_screen_reader_changes_nothing_without_a_difference_or_permission() {
            use accesskit::Action::{ReplaceSelectedText, SetValue};

            let plain = || TextArea::new().id("a").default_text("one two");
            for (root, action, given, selects) in [
                (plain(), SetValue, "one two", true),
                (plain(), SetValue, "\u{7}", true),
                (plain().max_length(7), SetValue, "one two three", true),
                (plain().read_only(true), SetValue, "x", true),
                (plain().read_only(true), ReplaceSelectedText, "x", true),
                (plain().disabled(true), SetValue, "x", false),
                (plain().disabled(true), ReplaceSelectedText, "x", false),
            ] {
                let (mut engine, mut ui) = shown(&root);
                engine.accessibility.set_active(true);
                state(&mut ui).set_selection(1..2);
                frame(&mut engine, &mut ui, &root);
                ask_text(&mut engine, action, given);
                frame(&mut engine, &mut ui, &root);
                assert_eq!(state(&mut ui).text(), "one two");
                assert_eq!(state(&mut ui).selection(), 1..2);
                assert!(!state(&mut ui).changed());

                ask_selection(&mut engine, [6, 4]);
                frame(&mut engine, &mut ui, &root);
                let expected = if selects { (4..6, 4) } else { (1..2, 2) };
                let state = state(&mut ui);
                assert_eq!((state.selection(), state.caret()), expected);
                assert!(!state.changed());
                assert_eq!(ui.clipboard.read_primary(), None);
                let node = reported(&engine, "a");
                assert_eq!(
                    node.supports_action(SetValue),
                    selects && !given.contains('x')
                );
                let selecting = accesskit::Action::SetTextSelection;
                assert_eq!(node.supports_action(selecting), selects);
            }
        }

        #[cfg(feature = "accessibility")]
        #[test]
        fn a_screen_reader_places_the_caret_on_either_side_of_a_wrap() {
            let root = TextArea::new().id("a").default_text("aaaa bbbb cccc");
            let root = root.width(80).height(72);
            let (mut engine, mut ui) = focused_on(&root, "aaaa bbbb cccc");
            engine.accessibility.set_active(true);
            frame(&mut engine, &mut ui, &root);
            let runs = reported(&engine, "a").children().to_vec();
            assert!(runs.len() > 1);
            let tree = engine.accessibility.tree("window", 1.0);
            let first = tree.nodes.iter().find(|(id, _)| *id == runs[0]).unwrap();
            let length = first.1.character_lengths().len();
            let mut tops = Vec::new();
            for (node, character_index) in [(runs[0], length), (runs[1], 0)] {
                let end = accesskit::TextPosition {
                    node,
                    character_index,
                };
                let selection = accesskit::TextSelection {
                    anchor: end,
                    focus: end,
                };
                let data = accesskit::ActionData::SetTextSelection(selection);
                ask(&mut engine, accesskit::Action::SetTextSelection, data);
                frame(&mut engine, &mut ui, &root);
                assert_eq!(state(&mut ui).caret(), length);
                let reported = reported(&engine, "a").text_selection().copied();
                assert_eq!(reported, Some(selection));
                tops.push(caret_top(&engine));
            }
            assert_eq!(tops[1] - tops[0], 20.0);
        }

        #[cfg(feature = "accessibility")]
        #[test]
        fn a_screen_reader_action_commits_the_composition_first() {
            for (ends, text, selection, caret) in [
                (None, "new", 3..3, 3),
                (Some([7, 0]), "wxyz two", 0..8, 0),
                (Some([0, 7]), "wxyz two", 0..8, 8),
            ] {
                let (mut engine, mut ui) = focused_on(&area(), "one two");
                engine.accessibility.set_active(true);
                state(&mut ui).set_selection(0..3);
                settle(&mut engine, &mut ui, &area());
                let preedit = Ime::Preedit("wxyz".to_string(), None);
                compose(&mut engine, &InputMethodEvent::from_window(preedit));
                settle(&mut engine, &mut ui, &area());
                match ends {
                    Some(ends) => ask_selection(&mut engine, ends),
                    None => ask_text(&mut engine, accesskit::Action::SetValue, "new"),
                }
                frame(&mut engine, &mut ui, &area());
                assert_eq!(state(&mut ui).text(), text);
                assert_eq!(state(&mut ui).selection(), selection);
                assert_eq!(state(&mut ui).caret(), caret);
                assert!(!engine.focus.is_composing());
                let late = Ime::Commit("wxyz".to_string());
                compose(&mut engine, &InputMethodEvent::from_window(late));
                frame(&mut engine, &mut ui, &area());
                assert_eq!(state(&mut ui).text(), text);
            }
        }

        #[cfg(feature = "accessibility")]
        #[test]
        fn a_screen_reader_selection_during_a_slow_paste_keeps_the_text_it_meant() {
            let slow = SlowClipboard::default();
            let (mut engine, mut ui) = focused_on(&area(), "one two");
            ui.clipboard = Box::new(slow.clone());
            engine.accessibility.set_active(true);
            state(&mut ui).set_selection(0..3);
            settle(&mut engine, &mut ui, &area());
            control(&mut engine, "v");
            frame(&mut engine, &mut ui, &area());
            ask_selection(&mut engine, [7, 4]);
            frame(&mut engine, &mut ui, &area());
            assert_eq!(state(&mut ui).selection(), 0..3);
            slow.answer(Some("wxyz"));
            frame(&mut engine, &mut ui, &area());
            assert_eq!(state(&mut ui).text(), "wxyz two");
            assert_eq!(state(&mut ui).selection(), 5..8);
        }

        #[cfg(all(feature = "accessibility", target_os = "linux"))]
        #[test]
        fn a_screen_reader_selection_during_a_slow_middle_click_keeps_the_text_it_meant() {
            let slow = SlowClipboard::default();
            let (mut engine, mut ui) = focused_on(&area(), "one two");
            ui.clipboard = Box::new(slow.clone());
            engine.accessibility.set_active(true);
            state(&mut ui).set_selection(0..3);
            settle(&mut engine, &mut ui, &area());
            engine.mouse.move_to(point(1.0, 10.0));
            engine.mouse.set_middle(true);
            engine.mouse.set_middle(false);
            frame(&mut engine, &mut ui, &area());
            ask_selection(&mut engine, [1, 4]);
            frame(&mut engine, &mut ui, &area());
            slow.answer(Some("wxyz"));
            frame(&mut engine, &mut ui, &area());
            assert_eq!(state(&mut ui).text(), "wxyzone two");
            assert_eq!(state(&mut ui).selection(), 5..8);
        }

        #[cfg(feature = "accessibility")]
        #[test]
        fn a_screen_reader_shows_a_line_without_moving_the_caret() {
            let text = "word\n".repeat(30);
            let long = |height| TextArea::new().id("a").default_text(&text).height(height);
            for is_focused in [false, true] {
                for (root, scrolls_itself) in [
                    (Column::new().child(long(72)), true),
                    (
                        Column::new().child(ScrollView::new(long(620)).id("outer").height(80)),
                        false,
                    ),
                ] {
                    let (mut engine, mut ui) = if is_focused {
                        focused_on(&root, &text)
                    } else {
                        shown(&root)
                    };
                    engine.accessibility.set_active(true);
                    state(&mut ui).set_caret(0);
                    settle(&mut engine, &mut ui, &root);
                    for line in [20, 2] {
                        let run = reported(&engine, "a").children()[line];
                        let scroll = accesskit::Action::ScrollIntoView;
                        engine.accessibility.receive(&accesskit::ActionRequest {
                            target_node: run,
                            ..request(scroll, Id::new("a"))
                        });
                        settle(&mut engine, &mut ui, &root);
                        assert_eq!(state(&mut ui).caret(), 0);
                        assert_eq!(focused(&engine).is_some(), is_focused);
                        let top = drawn(&engine).0 + line as f32 * 20.0;
                        assert!((0.0..=60.0).contains(&top), "{line} {top}");
                        let own = state(&mut ui).offset().y;
                        assert_eq!(own > 0.0, scrolls_itself);
                    }
                }
            }
        }

        #[cfg(feature = "accessibility")]
        struct Ignore;

        #[cfg(feature = "accessibility")]
        impl accesskit_consumer::TreeChangeHandler for Ignore {
            fn node_added(&mut self, _: &accesskit_consumer::NodeRef<'_>) {}
            fn node_updated(
                &mut self,
                _: &accesskit_consumer::NodeRef<'_>,
                _: &accesskit_consumer::NodeRef<'_>,
            ) {
            }
            fn focus_moved(
                &mut self,
                _: Option<&accesskit_consumer::NodeRef<'_>>,
                _: Option<&accesskit_consumer::NodeRef<'_>>,
            ) {
            }
            fn node_removed(&mut self, _: &accesskit_consumer::NodeRef<'_>) {}
        }

        #[test]
        fn a_text_area_inside_a_scroll_view_passes_the_wheel_on_at_its_end() {
            let below = Label::new("below").height(300);
            let content = Column::new().gap(0).child(area()).child(below);
            let view = ScrollView::new(content).id("outer").height(100);
            let (mut engine, mut ui) = shown(&view);
            engine.mouse.move_to(point(50.0, 30.0));
            for (outer, inner) in [(0.0, 100.0), (30.0, 100.0)] {
                engine.mouse.add_wheel(point(0.0, -100.0 - outer));
                frame(&mut engine, &mut ui, &view);
                assert_eq!(state(&mut ui).offset().y, inner);
                let offset = ui.expect::<ScrollViewState>("outer").offset().y;
                assert_eq!(offset > 0.0, outer > 0.0);
            }
            #[cfg(debug_assertions)]
            {
                let natural = TextArea::new().default_text(LINES);
                let (engine, _) = shown(&ScrollView::new(natural).id("outer").height(50));
                assert!(engine.warnings.is_empty(), "{:?}", engine.warnings);
            }
        }
    }

    #[cfg(target_os = "linux")]
    mod primary_selection {
        use super::*;

        fn middle_click(engine: &mut Engine, position: Point) {
            engine.mouse_mut().move_to(position);
            engine.mouse_mut().set_middle(true);
            engine.mouse_mut().set_middle(false);
        }

        fn primary_pasted_into(input: TextInput, primary: &str) -> (Ui, Engine) {
            let (mut ui, mut engine) = (Ui::default(), Engine::default());
            ui.clipboard.write_primary(primary);
            let root = Column::new().child(input.id("a").default_text("old").height(20));
            finish_frame(&mut engine, &mut ui, &root);
            ui.expect::<TextInputState>("a").set_selection(0..2);
            middle_click(&mut engine, point(45.0, 10.0));
            edit(&mut engine, &mut ui);
            (ui, engine)
        }

        #[test]
        fn a_middle_click_focuses_an_enabled_field_and_inserts_only_what_it_may() {
            let input = TextInput::new;
            for (input, primary, expected, selection, is_focused) in [
                (input(), "X", "oldX", 4..4, true),
                (input(), "a\nb", "olda b", 6..6, true),
                (input().password(true), "X", "oldX", 4..4, true),
                (input().max_length(4), "XYZ", "oldX", 4..4, true),
                (input().max_length(3), "XYZ", "old", 0..2, true),
                (input(), "", "old", 0..2, true),
                (input().read_only(true), "X", "old", 0..2, true),
                (input().disabled(true), "X", "old", 0..2, false),
            ] {
                let (mut ui, engine) = primary_pasted_into(input, primary);
                let state = ui.expect::<TextInputState>("a");
                assert_eq!((state.text(), state.selection()), (expected, selection));
                assert_eq!(state.changed(), expected != "old");
                assert_eq!(focused(&engine).is_some(), is_focused);
                assert!(!engine.focus.shows_ring(Id::new("a")));
                assert_eq!(ui.clipboard.read(), None);
            }
        }

        #[test]
        fn a_middle_click_commits_a_composition_first_and_ignores_its_late_commit_once() {
            let (mut ui, mut engine) = composing_in_a();
            ui.clipboard.write_primary("X");
            compose(&mut engine, &[InputMethodEvent::Preedit("ka".to_string())]);
            middle_click(&mut engine, point(45.0, 10.0));
            for expected in ["kadX", "kadX", "kadXka"] {
                edit(&mut engine, &mut ui);
                assert_eq!(ui.expect::<TextInputState>("a").text(), expected);
                finish_frame(&mut engine, &mut ui, &two_inputs());
                compose(&mut engine, &[InputMethodEvent::Commit("ka".to_string())]);
            }
        }

        #[test]
        fn a_slow_middle_click_lands_where_it_was_made_and_holds_what_follows() {
            for (answer, expected) in [
                (Some("PQ"), ["oldPQx", "oldPQ", "old"].as_slice()),
                (None, &["oxld", "old"]),
            ] {
                let slow = SlowClipboard::default();
                let (mut ui, mut engine) = composing_in_a();
                ui.clipboard = Box::new(slow.clone());
                middle_click(&mut engine, point(45.0, 10.0));
                edit(&mut engine, &mut ui);
                assert_eq!(focused(&engine), Some(Id::new("a")));
                ui.expect::<TextInputState>("a").set_caret(1);
                frame_without_input(&mut engine, &ui, &two_inputs());
                type_letter(&mut engine, "x");
                edit(&mut engine, &mut ui);
                assert_eq!((text_of(&mut ui, "a"), slow.waiting()), ("old".into(), 1));
                slow.answer(answer);
                for &expected in expected {
                    next_frame(&mut engine, &mut ui, Instant::now());
                    assert_eq!(text_of(&mut ui, "a"), expected);
                    frame_without_input(&mut engine, &ui, &two_inputs());
                    control(&mut engine, "z");
                    edit(&mut engine, &mut ui);
                }
            }
        }

        #[test]
        fn a_middle_click_without_an_answer_in_time_drops_the_waiting_ones() {
            let slow = SlowClipboard::default();
            let (mut ui, mut engine) = pasting_in_a(Box::new(slow.clone()));
            for y in [10.0, 30.0] {
                frame_without_input(&mut engine, &ui, &two_inputs());
                middle_click(&mut engine, point(45.0, y));
                type_letter(&mut engine, "x");
                edit(&mut engine, &mut ui);
            }
            let left = engine.paste_wake.unwrap();
            next_frame(&mut engine, &mut ui, Instant::now() + left);
            assert_eq!(["a", "b"].map(|id| text_of(&mut ui, id)), ["oxld", "oldx"]);
            assert_eq!((engine.paste_wake, slow.waiting()), (None, 1));
        }

        #[derive(Clone, Default)]
        struct RecordedPrimary(Rc<RefCell<Vec<String>>>);

        impl Clipboard for RecordedPrimary {
            fn read(&mut self) -> Option<String> {
                None
            }
            fn write(&mut self, _text: &str) {}
            fn read_primary(&mut self) -> Option<String> {
                self.0.borrow().last().cloned()
            }
            fn write_primary(&mut self, text: &str) {
                self.0.borrow_mut().push(text.to_string());
            }
        }

        type Step<'a> = &'a dyn Fn(&mut Engine, &mut Ui);

        fn published(input: TextInput, steps: &[Step<'_>]) -> Vec<String> {
            let recorded = RecordedPrimary::default();
            let (mut ui, mut engine) = (Ui::default(), Engine::default());
            ui.clipboard = Box::new(recorded.clone());
            let input = input.id("a").default_text("old").height(20);
            let root = Column::new().child(input);
            finish_frame(&mut engine, &mut ui, &root);
            for step in steps {
                step(&mut engine, &mut ui);
                edit(&mut engine, &mut ui);
                finish_frame(&mut engine, &mut ui, &root);
            }
            recorded.0.take()
        }

        #[test]
        fn a_selection_is_published_once_when_it_is_finished_and_never_from_a_password() {
            let modified = |engine: &mut Engine, modifiers, key, code| {
                let keyboard = engine.keyboard_mut();
                keyboard.set_modifiers(Modifiers::from_window(modifiers));
                keyboard.press(PhysicalKey::Code(code), &key, None, false);
                keyboard.set_modifiers(Modifiers::default());
            };
            let extend = |engine: &mut Engine| {
                let left = WindowKey::Named(NamedKey::ArrowLeft);
                modified(engine, ModifiersState::SHIFT, left, KeyCode::ArrowLeft);
            };
            let control = |engine: &mut Engine, letter: &str, code| {
                let key = WindowKey::Character(letter.into());
                modified(engine, ModifiersState::CONTROL, key, code);
            };
            let press = |engine: &mut Engine, _: &mut Ui| {
                engine.mouse_mut().move_to(point(45.0, 10.0));
                engine.mouse_mut().set_left(true, Instant::now());
            };
            let drag =
                |engine: &mut Engine, _: &mut Ui| engine.mouse_mut().move_to(point(5.0, 10.0));
            let release = |engine: &mut Engine, _: &mut Ui| {
                engine.mouse_mut().set_left(false, Instant::now())
            };
            let tab_in = |engine: &mut Engine, _: &mut Ui| tab(engine);
            let extend_twice = |engine: &mut Engine, _: &mut Ui| {
                extend(engine);
                extend(engine);
            };
            let select_all = |engine: &mut Engine, _: &mut Ui| control(engine, "a", KeyCode::KeyA);
            let copy = |engine: &mut Engine, _: &mut Ui| control(engine, "c", KeyCode::KeyC);
            let set = |_: &mut Engine, ui: &mut Ui| {
                ui.expect::<TextInputState>("a").set_selection(0..1);
            };
            let input = TextInput::new;

            assert!(published(input(), &[&press, &drag]).is_empty());
            let dragged = published(input(), &[&press, &drag, &release]);
            assert_eq!(dragged, ["old"]);
            let read_only = input().read_only(true);
            assert_eq!(published(read_only, &[&press, &drag, &release]), ["old"]);
            assert!(published(input(), &[&tab_in, &copy, &set, &copy]).is_empty());
            let by_keys = published(
                input(),
                &[&press, &release, &extend_twice, &select_all, &select_all],
            );
            assert_eq!(by_keys, ["ld", "old"]);
            let password = input().password(true);
            let secret = published(password, &[&press, &drag, &release, &select_all]);
            assert!(secret.is_empty());

            let select_and_paste = |engine: &mut Engine, ui: &mut Ui| {
                select_all(engine, ui);
                middle_click(engine, point(45.0, 10.0));
            };
            let pasted_at_once = |_: &mut Engine, ui: &mut Ui| {
                assert_eq!(ui.expect::<TextInputState>("a").text(), "oldold");
            };
            let once = published(
                input(),
                &[&press, &release, &select_and_paste, &pasted_at_once],
            );
            assert_eq!(once, ["old"]);
        }

        #[cfg(feature = "clipboard")]
        #[test]
        fn our_own_selection_is_pasted_while_the_system_has_none_until_the_window_loses_focus() {
            use crate::clipboard::{FallbackClipboard, SharedClipboard};

            struct DropsPrimary;

            impl SharedClipboard for DropsPrimary {
                fn read(&mut self) -> Result<Option<String>, String> {
                    Ok(None)
                }
                fn write(&mut self, _text: &str) -> Result<(), String> {
                    Ok(())
                }
                fn write_primary(&mut self, _text: &str) -> Result<(), String> {
                    Ok(())
                }
            }

            let select_then_paste = |is_password: bool, between: Step<'_>| {
                let (mut ui, mut engine) = (Ui::default(), Engine::default());
                ui.clipboard = Box::new(FallbackClipboard::new(DropsPrimary));
                let input = TextInput::new().id("a").default_text("old").height(20);
                let root = Column::new().child(input.password(is_password));
                let mut frame = |step: Step<'_>| {
                    step(&mut engine, &mut ui);
                    edit(&mut engine, &mut ui);
                    finish_frame(&mut engine, &mut ui, &root);
                    ui.expect::<TextInputState>("a").text().to_string()
                };
                frame(&|_, _| {});
                frame(&|engine, _| {
                    engine.mouse_mut().move_to(point(45.0, 10.0));
                    engine.mouse_mut().set_left(true, Instant::now());
                });
                frame(&|engine, _| engine.mouse_mut().move_to(point(5.0, 10.0)));
                frame(between);
                frame(&|engine, _| engine.mouse_mut().set_left(false, Instant::now()));
                frame(&|engine, _| engine.set_window_active(true));
                frame(&|engine, _| middle_click(engine, point(45.0, 10.0)))
            };
            let release: Step<'_> = &|engine, _| engine.mouse_mut().set_left(false, Instant::now());
            let lose_focus: Step<'_> = &|engine, _| engine.set_window_active(false);
            let release_and_lose_focus: Step<'_> = &|engine, ui| {
                release(engine, ui);
                edit(engine, ui);
                engine.set_window_active(false);
                engine.set_window_active(true);
            };
            assert_eq!(select_then_paste(false, release), "oldold");
            assert_eq!(select_then_paste(false, lose_focus), "old");
            assert_eq!(select_then_paste(false, release_and_lose_focus), "old");
            assert_eq!(select_then_paste(true, release), "old");
        }
    }

    fn steps(engine: &Engine, input_method: &mut InputMethod) -> Vec<InputMethodStep> {
        input_method.steps_to(engine.composition_target(), 1.0)
    }

    #[test]
    fn compositions_in_the_order_of_windows_never_switch_the_input_method() {
        use InputMethodEvent::*;
        let (mut ui, mut engine) = composing_in_a();
        let mut input_method = InputMethod::default();
        finish_frame(&mut engine, &mut ui, &two_inputs());
        let started = steps(&engine, &mut input_method);
        assert!(matches!(
            started[..],
            [InputMethodStep::TurnOn, InputMethodStep::Place(_)]
        ));
        let preedit = || Preedit("ka".to_string());
        let commit = || Commit("ka".to_string());
        let empty = || Preedit(String::new());
        for events in [
            vec![Enabled, preedit()],
            vec![empty(), commit(), Disabled],
            vec![Enabled, preedit()],
            vec![empty(), Disabled],
            vec![Enabled, preedit(), empty(), commit(), Disabled],
        ] {
            compose(&mut engine, &events);
            edit(&mut engine, &mut ui);
            finish_frame(&mut engine, &mut ui, &two_inputs());
            let steps = steps(&engine, &mut input_method);
            let only_places = |step: &InputMethodStep| matches!(step, InputMethodStep::Place(_));
            assert!(steps.iter().all(only_places), "{events:?} {steps:?}");
        }
    }

    #[test]
    fn input_methods_are_on_only_in_an_editable_field_and_restart_after_a_finished_text() {
        let (mut ui, mut engine) = composing_in_a();
        let mut input_method = InputMethod::default();
        finish_frame(&mut engine, &mut ui, &two_inputs());
        steps(&engine, &mut input_method);
        compose(&mut engine, &[InputMethodEvent::Preedit("ka".to_string())]);
        click_at(&mut engine, point(45.0, 10.0));
        edit(&mut engine, &mut ui);
        finish_frame(&mut engine, &mut ui, &two_inputs());
        let restarted = steps(&engine, &mut input_method);
        assert!(matches!(
            restarted[..],
            [
                InputMethodStep::TurnOff,
                InputMethodStep::TurnOn,
                InputMethodStep::Place(_)
            ]
        ));

        engine.set_window_active(false);
        assert!(engine.composition_target().is_none());
        engine.set_window_active(true);
        assert!(engine.composition_target().is_some());
        engine.request_focus(vec![FocusRequest::Blur]);
        finish_frame(&mut engine, &mut ui, &two_inputs());
        assert_eq!(
            steps(&engine, &mut input_method),
            [InputMethodStep::TurnOff]
        );

        let input = || TextInput::new().id("a").default_focused(true);
        for (input, is_on) in [
            (input(), true),
            (input().read_only(true), false),
            (input().disabled(true), false),
            (input().password(true), cfg!(target_os = "macos")),
        ] {
            let (mut ui, mut engine) = (Ui::default(), Engine::default());
            let root = Column::new().child(input);
            finish_frame(&mut engine, &mut ui, &root);
            finish_frame(&mut engine, &mut ui, &root);
            assert_eq!(engine.composition_target().is_some(), is_on);
        }
    }

    #[test]
    fn losing_focus_commits_once_and_ignores_only_the_repeated_commit() {
        use InputMethodEvent::*;
        let commit = || Commit("ka".to_string());
        let empty = || Preedit(String::new());
        let lose_focus: [fn(&mut Engine); 2] = [
            |engine| click_at(engine, point(5.0, 30.0)),
            |engine| engine.request_focus(vec![FocusRequest::Focus(Id::new("b"))]),
        ];
        let nothing: fn(&mut Engine) = |_| {};
        for lose_focus in lose_focus {
            for (events, action, expected) in [
                (vec![empty(), commit(), Disabled], nothing, "old"),
                (vec![Disabled, empty(), commit()], nothing, "old"),
                (vec![empty(), commit(), commit()], nothing, "oldka"),
                (
                    vec![empty(), Commit("ki".to_string()), commit()],
                    nothing,
                    "oldkika",
                ),
                (vec![Enabled, commit()], nothing, "old"),
                (
                    vec![Preedit("k".to_string()), empty(), commit()],
                    nothing,
                    "oldka",
                ),
                (
                    vec![commit()],
                    |engine: &mut Engine| type_letter(engine, "x"),
                    "oldxka",
                ),
                (
                    vec![commit()],
                    |engine| click_at(engine, point(45.0, 30.0)),
                    "oldka",
                ),
            ] {
                let (mut ui, mut engine) = composing_in_a();
                compose(&mut engine, &[Preedit("ka".to_string())]);
                edit(&mut engine, &mut ui);
                finish_frame(&mut engine, &mut ui, &two_inputs());
                lose_focus(&mut engine);
                edit(&mut engine, &mut ui);
                finish_frame(&mut engine, &mut ui, &two_inputs());
                let state = ui.expect::<TextInputState>("a");
                assert_eq!(state.text(), "kad");
                assert_eq!(focused(&engine), Some(Id::new("b")));
                ui.expect::<TextInputState>("b").set_caret(3);

                finish_frame(&mut engine, &mut ui, &two_inputs());
                action(&mut engine);
                compose(&mut engine, &events);
                edit(&mut engine, &mut ui);
                let state = ui.expect::<TextInputState>("b");
                assert_eq!(state.text(), expected);
                assert_eq!(ui.expect::<TextInputState>("a").text(), "kad");
            }
        }
    }

    #[test]
    fn a_cancelled_composition_is_never_inserted_when_the_input_method_is_then_disabled() {
        use InputMethodEvent::*;
        let empty = || Preedit(String::new());
        for (ending, expected) in [
            (vec![empty(), Disabled], "old"),
            (vec![empty(), Commit(String::new()), Disabled], "old"),
            (vec![Disabled], "kad"),
        ] {
            for frames in [1, 2] {
                let (mut ui, mut engine) = composing_in_a();
                compose(&mut engine, &[Enabled, Preedit("ka".to_string())]);
                if frames == 2 {
                    edit(&mut engine, &mut ui);
                    finish_frame(&mut engine, &mut ui, &two_inputs());
                }
                compose(&mut engine, &ending);
                edit(&mut engine, &mut ui);
                let state = ui.expect::<TextInputState>("a");
                assert_eq!(state.text(), expected);
                assert_eq!(state.changed(), expected != "old");
                if expected == "old" {
                    assert_eq!(state.selection(), 0..2);
                }
            }
        }
    }

    fn moved_to_b_while_composing() -> (Ui, Engine) {
        use InputMethodEvent::*;
        let (mut ui, mut engine) = composing_in_a();
        compose(&mut engine, &[Preedit("ka".to_string())]);
        edit(&mut engine, &mut ui);
        engine.request_focus(vec![FocusRequest::Focus(Id::new("b"))]);
        finish_frame(&mut engine, &mut ui, &two_inputs());
        compose(&mut engine, &[Disabled, Enabled, Preedit(String::new())]);
        edit(&mut engine, &mut ui);
        finish_frame(&mut engine, &mut ui, &two_inputs());
        assert_eq!(ui.expect::<TextInputState>("a").text(), "kad");
        ui.expect::<TextInputState>("b").set_caret(3);
        (ui, engine)
    }

    #[test]
    fn a_late_commit_after_a_field_change_is_ignored_once() {
        let (mut ui, mut engine) = moved_to_b_while_composing();
        for expected in ["old", "oldka", "oldkaka"] {
            compose(&mut engine, &[InputMethodEvent::Commit("ka".to_string())]);
            edit(&mut engine, &mut ui);
            assert_eq!(ui.expect::<TextInputState>("b").text(), expected);
            finish_frame(&mut engine, &mut ui, &two_inputs());
        }
    }

    #[test]
    fn a_key_a_click_or_a_preedit_after_a_field_change_makes_the_same_commit_count() {
        let key = |engine: &mut Engine| type_letter(engine, "x");
        let click = |engine: &mut Engine| click_at(engine, point(45.0, 30.0));
        let preedit = |engine: &mut Engine| {
            compose(engine, &[InputMethodEvent::Preedit("k".to_string())]);
        };
        let inputs: [fn(&mut Engine); 3] = [key, click, preedit];
        for (input, expected) in inputs.into_iter().zip(["oldxka", "oldka", "oldka"]) {
            let (mut ui, mut engine) = moved_to_b_while_composing();
            input(&mut engine);
            compose(&mut engine, &[InputMethodEvent::Commit("ka".to_string())]);
            edit(&mut engine, &mut ui);
            assert_eq!(ui.expect::<TextInputState>("b").text(), expected);
        }
    }

    #[test]
    fn an_inactive_window_commits_and_ignores_one_repeated_commit() {
        let (mut ui, mut engine) = composing_in_a();
        let commit = InputMethodEvent::Commit("ka".to_string());
        compose(&mut engine, &[InputMethodEvent::Preedit("ka".to_string())]);
        edit(&mut engine, &mut ui);
        engine.set_window_active(false);
        for expected in ["kad", "kad", "kakad"] {
            edit(&mut engine, &mut ui);
            assert_eq!(ui.expect::<TextInputState>("a").text(), expected);
            finish_frame(&mut engine, &mut ui, &two_inputs());
            compose(&mut engine, std::slice::from_ref(&commit));
        }
    }

    #[test]
    fn a_field_that_changes_while_composing_commits_or_drops_its_preedit() {
        let input = || TextInput::new().id("a");
        for (changed, expected) in [
            (input().visible(false), "kad"),
            (input().read_only(true), "old"),
            (input().disabled(true), "old"),
        ] {
            let (mut ui, mut engine) = composing_in_a();
            compose(&mut engine, &[InputMethodEvent::Preedit("ka".to_string())]);
            edit(&mut engine, &mut ui);
            finish_frame(&mut engine, &mut ui, &Column::new().child(changed));
            let state = ui.expect::<TextInputState>("a");
            assert_eq!(state.text(), expected);
        }
    }

    type Taken = Rc<RefCell<Vec<(&'static str, KeyPress)>>>;

    #[derive(WidgetDerive)]
    struct KeyTaker {
        id: Option<Id>,
        disabled: bool,
        focusable: bool,
        name: &'static str,
        taken: Taken,
    }

    impl Widget for KeyTaker {
        fn measure(&self, _context: &mut LayoutContext, _constraints: Constraints) -> Size {
            Size {
                width: 20.0,
                height: 20.0,
            }
        }

        fn paint(&self, context: &mut PaintContext<'_>, rect: Rect) {
            context.interaction(rect);
            let presses = context.take_keys(|press| {
                press.text().is_some() || matches!(press.key(), Some(Key::Enter | Key::ArrowDown))
            });
            let presses = presses.into_iter().map(|press| (self.name, press));
            self.taken.borrow_mut().extend(presses);
        }
    }

    fn two_takers(taken: &Taken) -> Column {
        let taker = |name: &'static str| {
            let taker = KeyTaker {
                id: None,
                disabled: false,
                focusable: true,
                name,
                taken: taken.clone(),
            };
            taker.id(name)
        };
        Column::new()
            .align(Align::Start)
            .justify(Justify::Start)
            .gap(0)
            .child(taker("first"))
            .child(taker("second"))
    }

    fn type_letter(engine: &mut Engine, letter: &str) {
        let key = WindowKey::Character(letter.into());
        engine
            .keyboard_mut()
            .press(PhysicalKey::Code(KeyCode::KeyA), &key, Some(letter), false);
    }

    fn typed(taken: &Taken) -> Vec<(&'static str, String)> {
        let letter = |press: &KeyPress| press.text().unwrap_or_default().to_string();
        let taken = taken.borrow();
        taken
            .iter()
            .map(|(name, press)| (*name, letter(press)))
            .collect()
    }

    #[test]
    fn a_focused_widget_takes_the_keys_it_asks_for_and_leaves_the_rest() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let taken = Taken::default();
        let tree = two_takers(&taken);
        frame_with(&mut engine, &store, &tree);
        type_letter(&mut engine, "x");
        engine.begin_frame(&mut store.borrow_mut());
        assert_eq!(engine.input_snapshot().pressed, [Key::Character('x')]);
        engine.request_focus(vec![FocusRequest::Focus(Id::new("first"))]);
        frame_with(&mut engine, &store, &tree);
        assert!(taken.borrow().is_empty());

        type_letter(&mut engine, "a");
        press_key(&mut engine, NamedKey::Enter, KeyCode::Enter, false);
        press_key(&mut engine, NamedKey::Escape, KeyCode::Escape, false);
        engine.begin_frame(&mut store.borrow_mut());
        let input = engine.input_snapshot();
        assert_eq!(input.pressed, [Key::Escape]);
        assert!(input.held.contains(&Key::Enter));
        assert!(!interaction_of(&store, "first").clicked());

        frame_with(&mut engine, &store, &tree);
        let keys: Vec<Option<Key>> = taken
            .borrow()
            .iter()
            .map(|(_, press)| press.key())
            .collect();
        assert_eq!(keys, [Some(Key::Character('a')), Some(Key::Enter)]);
        frame_with(&mut engine, &store, &tree);
        assert_eq!(taken.borrow().len(), 2);
    }

    #[test]
    fn keys_go_to_the_widget_that_had_focus_when_each_was_pressed() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let taken = Taken::default();
        let tree = two_takers(&taken);
        frame_with(&mut engine, &store, &tree);
        engine.request_focus(vec![FocusRequest::Focus(Id::new("first"))]);
        frame_with(&mut engine, &store, &tree);

        type_letter(&mut engine, "a");
        engine.mouse_mut().move_to(point(5.0, 25.0));
        engine.mouse_mut().set_left(true, Instant::now());
        type_letter(&mut engine, "b");
        engine.mouse_mut().set_left(false, Instant::now());
        tab(&mut engine);
        type_letter(&mut engine, "c");
        frame_with(&mut engine, &store, &tree);

        let expected = [("first", "a"), ("second", "b"), ("first", "c")];
        let mut found = typed(&taken);
        found.sort_by(|one, other| one.1.cmp(&other.1));
        assert_eq!(found, expected.map(|(name, text)| (name, text.to_string())));
    }

    #[cfg(debug_assertions)]
    #[test]
    fn a_view_that_can_never_scroll_warns_once_with_its_place() {
        let warnings = |inner: ScrollView| {
            let store = RefCell::new(Store::default());
            let mut engine = Engine::default();
            let tree = ScrollView::new(Column::new().child("title").child(inner));
            frame_with(&mut engine, &store, &tree);
            frame_with(&mut engine, &store, &tree);
            engine.warnings
        };
        let stuck = warnings(list(5));
        assert_eq!(stuck.len(), 1);
        assert!(stuck[0].contains("the ScrollView at root › child 0 › child 1 can"));
        assert!(warnings(list(5).height(30)).is_empty());
        assert!(warnings(list(5).horizontal(true)).is_empty());
    }

    #[derive(Default)]
    struct CursorProbe {
        id: Option<Id>,
        icon: Option<CursorIcon>,
        interactive: bool,
        disabled: bool,
        children: Vec<Box<dyn Widget>>,
    }

    impl Widget for CursorProbe {
        fn measure(&self, _context: &mut LayoutContext, _constraints: Constraints) -> Size {
            Size {
                width: 20.0,
                height: 20.0,
            }
        }

        fn paint(&self, context: &mut PaintContext<'_>, rect: Rect) {
            if let Some(icon) = self.icon {
                context.set_cursor_icon(icon);
            }
            if self.interactive {
                context.interaction(rect);
            }
        }

        fn children(&self) -> &[Box<dyn Widget>] {
            &self.children
        }

        fn arrange(&self, _context: &mut LayoutContext, rect: Rect) -> Vec<Rect> {
            vec![rect; self.children.len()]
        }
    }

    impl Capabilities for CursorProbe {
        fn explicit_id(&self) -> Option<Id> {
            self.id
        }

        fn is_disabled(&self) -> bool {
            self.disabled
        }
    }

    fn cursor_probe(icon: impl Into<Option<CursorIcon>>) -> CursorProbe {
        CursorProbe {
            icon: icon.into(),
            interactive: true,
            ..CursorProbe::default()
        }
    }

    fn cursor_row(first: CursorProbe, second: CursorProbe) -> Row {
        Row::new()
            .gap(0)
            .justify(Justify::Start)
            .align(Align::Start)
            .child(first)
            .child(second)
    }

    #[test]
    fn the_topmost_widget_decides_the_cursor_and_a_passive_one_defers_to_its_owner() {
        let passive = |icon| CursorProbe {
            id: Some(Id::new("inner")),
            icon,
            ..CursorProbe::default()
        };
        let cases = [
            (cursor_probe(CursorIcon::Text), CursorIcon::Text),
            (cursor_probe(None), CursorIcon::Default),
            (passive(Some(CursorIcon::Text)), CursorIcon::Text),
            (passive(None), CursorIcon::Pointer),
        ];
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        engine.mouse.move_to(Point { x: 10.0, y: 10.0 });
        for (inner, expected) in cases {
            let mut outer = cursor_probe(CursorIcon::Pointer);
            outer.children.push(Box::new(inner));
            frame_with(&mut engine, &store, &cursor_row(outer, cursor_probe(None)));
            assert_eq!(engine.cursor_icon(), expected);
        }
    }

    #[test]
    fn a_dragged_widget_keeps_its_cursor_until_the_release() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let tree = cursor_row(
            cursor_probe(CursorIcon::Grabbing),
            cursor_probe(CursorIcon::Text),
        );
        engine.mouse.move_to(Point { x: 10.0, y: 10.0 });
        frame_with(&mut engine, &store, &tree);
        engine.mouse.set_left(true, Instant::now());
        frame_with(&mut engine, &store, &tree);

        engine.mouse.move_to(Point { x: 30.0, y: 10.0 });
        frame_with(&mut engine, &store, &tree);
        assert_eq!(engine.cursor_icon(), CursorIcon::Grabbing);
        engine.mouse.leave();
        frame_with(&mut engine, &store, &tree);
        assert_eq!(engine.cursor_icon(), CursorIcon::Grabbing);

        engine.mouse.set_left(false, Instant::now());
        frame_with(&mut engine, &store, &tree);
        assert_eq!(engine.cursor_icon(), CursorIcon::Default);
        engine.mouse.move_to(Point { x: 30.0, y: 10.0 });
        frame_with(&mut engine, &store, &tree);
        assert_eq!(engine.cursor_icon(), CursorIcon::Text);
    }

    #[test]
    fn a_widget_that_moves_away_from_a_still_pointer_is_not_hovered_for_long() {
        let mut ui = Ui::default();
        let mut engine = Engine::default();
        engine.mouse.move_to(Point { x: 10.0, y: 10.0 });
        let mut frame = |swapped: bool| {
            let icons = [("grab", CursorIcon::Grab), ("text", CursorIcon::Text)];
            let mut probes = icons.map(|(name, icon)| CursorProbe {
                id: Some(Id::new(name)),
                ..cursor_probe(icon)
            });
            if swapped {
                probes.reverse();
            }
            let [first, second] = probes;
            engine.begin_frame(ui.store.get_mut());
            let root = cursor_row(first, second);
            let frame_info = FrameInfo {
                delta_time: 0.016,
                scale_factor: 1.0,
                theme: Theme::default(),
            };
            let text = &mut FakeText::new();
            let request = engine.paint_frame(&root, &ui.store, WINDOW, text, frame_info);
            let hovered = ["grab", "text"].into_iter().find(|name| {
                ui.state::<Interaction>(*name)
                    .is_some_and(|seen| seen.hovered())
            });
            (hovered, engine.cursor_icon(), request.wants_frame)
        };
        assert_eq!(frame(false), (None, CursorIcon::Grab, true));
        assert_eq!(frame(false), (Some("grab"), CursorIcon::Grab, false));
        assert_eq!(frame(true), (Some("grab"), CursorIcon::Text, true));
        assert_eq!(frame(true), (Some("text"), CursorIcon::Text, false));
    }

    #[test]
    fn a_layout_change_under_a_still_pointer_costs_one_frame_and_an_idle_pointer_none() {
        let nothing: fn(&mut Mouse) = |_| {};
        let press: fn(&mut Mouse) = |mouse| mouse.set_left(true, Instant::now());
        for (x, input, extra_frames) in [
            (10.0, nothing, 1),
            (10.0, press, 1),
            (45.0, nothing, 0),
            (10.0, Mouse::leave, 0),
        ] {
            let store = RefCell::new(Store::default());
            let mut engine = Engine::default();
            engine.mouse.move_to(Point { x, y: 10.0 });
            let requested_frames = |engine: &mut Engine, swapped: bool| {
                let mut probes = ["first", "second"].map(|name| CursorProbe {
                    id: Some(Id::new(name)),
                    ..cursor_probe(CursorIcon::Grab)
                });
                if swapped {
                    probes.reverse();
                }
                let [first, second] = probes;
                let root = cursor_row(first, second);
                let requests = (0..20).map(|_| {
                    engine.begin_frame(&mut store.borrow_mut());
                    let frame_info = FrameInfo {
                        delta_time: 0.016,
                        scale_factor: 1.0,
                        theme: Theme::default(),
                    };
                    let text = &mut FakeText::new();
                    let request = engine.paint_frame(&root, &store, WINDOW, text, frame_info);
                    assert_eq!(request.wake_after, None);
                    request.wants_frame
                });
                requests.collect::<Vec<_>>()
            };
            requested_frames(&mut engine, false);
            input(&mut engine.mouse);
            requested_frames(&mut engine, false);
            assert_eq!(requested_frames(&mut engine, false), [false; 20]);
            for swapped in [true, false] {
                let requests = requested_frames(&mut engine, swapped);
                assert_eq!(requests[0], extra_frames == 1, "{x}");
                assert_eq!(requests[1..], [false; 19]);
            }
        }
    }

    #[test]
    fn a_held_widget_never_shows_the_cursor_of_its_neighbour() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let tree = cursor_row(
            cursor_probe(CursorIcon::Grab),
            cursor_probe(CursorIcon::Text),
        );
        let mut icon_at = |x: f32, change: &dyn Fn(&mut Mouse)| {
            engine.mouse.move_to(Point { x, y: 10.0 });
            change(&mut engine.mouse);
            frame_with(&mut engine, &store, &tree);
            engine.cursor_icon()
        };
        let press = |mouse: &mut Mouse| mouse.set_left(true, Instant::now());
        let release = |mouse: &mut Mouse| mouse.set_left(false, Instant::now());
        assert_eq!(icon_at(19.0, &|_| {}), CursorIcon::Grab);
        assert_eq!(icon_at(19.0, &press), CursorIcon::Grab);
        assert_eq!(icon_at(21.0, &|_| {}), CursorIcon::Grab);
        assert_eq!(icon_at(21.0, &release), CursorIcon::Text);
        assert_eq!(icon_at(21.0, &press), CursorIcon::Text);
        assert_eq!(icon_at(19.0, &Mouse::leave), CursorIcon::Text);
        assert_eq!(icon_at(19.0, &release), CursorIcon::Grab);
    }

    #[test]
    fn a_press_that_leaves_a_label_shows_the_cursor_of_its_button() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let label = CursorProbe {
            id: Some(Id::new("label")),
            icon: Some(CursorIcon::Text),
            ..CursorProbe::default()
        };
        let button = Button::new(cursor_row(label, cursor_probe(None))).id("save");
        let button = button.width(50).height(50);
        engine.mouse.move_to(Point { x: 15.0, y: 25.0 });
        frame_with(&mut engine, &store, &button);
        engine.mouse.set_left(true, Instant::now());
        frame_with(&mut engine, &store, &button);
        assert_eq!(engine.cursor_icon(), CursorIcon::Text);
        engine.mouse.move_to(Point { x: 15.0, y: 2.0 });
        frame_with(&mut engine, &store, &button);
        let hovered = |name| interaction_of(&store, name).hovered();
        assert!(hovered("save") && !hovered("label"));
        assert_eq!(engine.cursor_icon(), CursorIcon::Pointer);
    }

    #[test]
    fn a_disabled_widget_shows_only_the_not_allowed_cursor() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        engine.mouse.move_to(Point { x: 10.0, y: 10.0 });
        for (asked, shown) in [
            (CursorIcon::Pointer, CursorIcon::Default),
            (CursorIcon::NotAllowed, CursorIcon::NotAllowed),
        ] {
            let mut probe = cursor_probe(asked);
            probe.disabled = true;
            frame_with(&mut engine, &store, &cursor_row(probe, cursor_probe(None)));
            assert_eq!(engine.cursor_icon(), shown);
        }
    }

    #[test]
    fn buttons_and_checkboxes_take_their_cursor_from_the_style() {
        let grab = || Stateful::new(CursorIcon::Grab).pressed(CursorIcon::Grabbing);
        let button = || Button::new("save");
        let cases: [(Box<dyn Widget>, CursorIcon, CursorIcon); 6] = [
            (Box::new(button()), CursorIcon::Pointer, CursorIcon::Pointer),
            (
                Box::new(Checkbox::new()),
                CursorIcon::Pointer,
                CursorIcon::Pointer,
            ),
            (
                Box::new(button().style(ButtonStyle::new().cursor(grab()))),
                CursorIcon::Grab,
                CursorIcon::Grabbing,
            ),
            (
                Box::new(Checkbox::new().style(CheckboxStyle::new().cursor(grab()))),
                CursorIcon::Grab,
                CursorIcon::Grabbing,
            ),
            (
                Box::new(
                    button()
                        .style(ButtonStyle::new().cursor(grab()))
                        .disabled(true),
                ),
                CursorIcon::Default,
                CursorIcon::Default,
            ),
            (
                Box::new(
                    button()
                        .style(ButtonStyle::new().cursor(grab().disabled(CursorIcon::NotAllowed)))
                        .disabled(true),
                ),
                CursorIcon::NotAllowed,
                CursorIcon::NotAllowed,
            ),
        ];
        for (widget, idle, pressed) in cases {
            let store = RefCell::new(Store::default());
            let mut engine = Engine::default();
            engine.mouse.move_to(Point { x: 25.0, y: 25.0 });
            frame_with(&mut engine, &store, widget.as_ref());
            assert_eq!(engine.cursor_icon(), idle);
            engine.mouse.set_left(true, Instant::now());
            frame_with(&mut engine, &store, widget.as_ref());
            assert_eq!(engine.cursor_icon(), pressed);
        }
    }

    #[cfg(debug_assertions)]
    #[test]
    fn a_cursor_the_pointer_can_never_find_warns_once_with_its_place() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let mut unreachable = cursor_probe(CursorIcon::Text);
        unreachable.interactive = false;
        let tree = cursor_row(cursor_probe(CursorIcon::Text), unreachable);
        frame_with(&mut engine, &store, &tree);
        frame_with(&mut engine, &store, &tree);
        assert_eq!(engine.warnings.len(), 1);
        assert!(engine.warnings[0].contains("the widget at root › child 1:"));
    }

    #[cfg(feature = "accessibility")]
    fn request(action: accesskit::Action, id: Id) -> accesskit::ActionRequest {
        accesskit::ActionRequest {
            action,
            target_tree: accesskit::TreeId::ROOT,
            target_node: accesskit::NodeId(id.to_hash()),
            data: None,
        }
    }

    #[cfg(feature = "accessibility")]
    #[test]
    fn the_accessibility_tree_reports_every_widget() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        engine.accessibility.set_active(true);
        let tree = Column::new()
            .align(Align::Start)
            .child(Button::new("Save").id("save"))
            .child(Checkbox::new().id("on").default_checked(true))
            .child(Checkbox::new().id("off").disabled(true))
            .child(Checkbox::new().id("hidden").visible(false));
        engine.request_focus(vec![FocusRequest::Focus(Id::new("on"))]);
        frame_with(&mut engine, &store, &tree);

        let update = engine.accessibility.tree("window", 2.0);
        let node_id = |id: Id| accesskit::NodeId(id.to_hash());
        let node = |id: Id| {
            let id = node_id(id);
            update
                .nodes
                .iter()
                .find(|(other, _)| *other == id)
                .map(|(_, node)| node)
        };
        let save = node(Id::new("save")).unwrap();
        assert_eq!(save.role(), accesskit::Role::Button);
        let text = Id::new("save").child(0);
        assert_eq!(save.children(), &[node_id(text)]);
        assert_eq!(node(text).unwrap().value(), Some("Save"));

        let on = node(Id::new("on")).unwrap();
        assert_eq!(on.role(), accesskit::Role::CheckBox);
        assert_eq!(on.toggled(), Some(accesskit::Toggled::True));
        let bounds = on.bounds().unwrap();
        let size = f64::from(Theme::default().metrics.checkbox_size);
        assert_eq!(bounds.x1 - bounds.x0, size * 2.0);
        assert!(!on.is_disabled());

        let off = node(Id::new("off")).unwrap();
        assert_eq!(off.toggled(), Some(accesskit::Toggled::False));
        assert!(off.is_disabled());
        assert!(!off.supports_action(accesskit::Action::Click));
        assert!(node(Id::new("hidden")).is_none());
        assert_eq!(update.focus, node_id(Id::new("on")));
    }

    #[cfg(feature = "accessibility")]
    #[test]
    fn two_widgets_with_one_id_give_one_accessibility_node() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        engine.accessibility.set_active(true);
        let tree = Column::new()
            .child(Checkbox::new().id("same"))
            .child(Checkbox::new().id("same"));
        frame_with(&mut engine, &store, &tree);
        let update = engine.accessibility.tree("window", 1.0);
        let same = accesskit::NodeId(Id::new("same").to_hash());
        assert_eq!(update.nodes.iter().filter(|(id, _)| *id == same).count(), 1);
    }

    #[cfg(feature = "accessibility")]
    #[test]
    fn screen_reader_actions_focus_and_click_once_and_skip_disabled_widgets() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        engine.accessibility.set_active(true);
        let tree = three_boxes(
            Checkbox::new(),
            Checkbox::new(),
            Checkbox::new().disabled(true),
        );
        frame_with(&mut engine, &store, &tree);
        for (action, name) in [
            (accesskit::Action::Focus, "a"),
            (accesskit::Action::Click, "b"),
            (accesskit::Action::Click, "c"),
        ] {
            engine
                .accessibility
                .receive(&request(action, Id::new(name)));
        }
        for _ in 0..3 {
            frame_with(&mut engine, &store, &tree);
        }
        assert_eq!(focused(&engine), Some(Id::new("a")));
        assert!(focus_ring(&engine).is_some());
        assert_eq!(checkbox_state(&store, Id::new("b")), Some(true));
        assert_eq!(checkbox_state(&store, Id::new("c")), Some(false));
        assert!(!interaction_of(&store, "b").clicked());
    }

    #[cfg(feature = "accessibility")]
    #[test]
    fn a_screen_reader_click_reports_only_the_click() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        engine.accessibility.set_active(true);
        let tree = Checkbox::new().id("box");
        frame_with(&mut engine, &store, &tree);
        let click = request(accesskit::Action::Click, Id::new("box"));
        engine.accessibility.receive(&click);
        frame_with(&mut engine, &store, &tree);
        assert_eq!(press_of(&store, "box"), [false, false, false, true]);
    }

    #[cfg(feature = "accessibility")]
    #[test]
    fn screen_readers_can_read_and_scroll_a_scroll_view() {
        use accesskit::Action::{Click, ScrollDown, ScrollIntoView, ScrollUp};
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        engine.accessibility.set_active(true);
        let view = list(5).disabled(true);
        frame_with(&mut engine, &store, &view);
        for (id, action, data, expected) in [
            (4.into_id(), ScrollIntoView, None, 50.0),
            (Id::new("view"), ScrollUp, None, 5.0),
            (
                Id::new("view"),
                ScrollDown,
                Some(accesskit::ActionData::ScrollUnit(
                    accesskit::ScrollUnit::Item,
                )),
                45.0,
            ),
            (0.into_id(), ScrollDown, None, 45.0),
        ] {
            engine.accessibility.receive(&accesskit::ActionRequest {
                data,
                ..request(action, id)
            });
            glide(&mut engine, &store, &view);
            assert_eq!(scroll_state(&store).offset(), point(0.0, expected));
        }

        frame_with(&mut engine, &store, &list(5));
        let update = engine.accessibility.tree("window", 2.0);
        let view_id = accesskit::NodeId(Id::new("view").to_hash());
        let (_, node) = update.nodes.iter().find(|(id, _)| *id == view_id).unwrap();
        assert_eq!(node.role(), accesskit::Role::ScrollView);
        assert!(node.clips_children());
        assert_eq!(node.scroll_y(), Some(90.0));
        assert_eq!(node.scroll_y_max(), Some(100.0));
        assert!(node.supports_action(ScrollUp) && node.supports_action(ScrollDown));
        assert!(!node.supports_action(Click));
    }

    #[cfg(feature = "accessibility")]
    fn reported(engine: &Engine, id: &'static str) -> accesskit::Node {
        let update = engine.accessibility.tree("window", 1.0);
        let id = accesskit::NodeId(Id::new(id).to_hash());
        let mut nodes = update.nodes.into_iter();
        nodes.find(|(other, _)| *other == id).unwrap().1
    }

    #[cfg(feature = "accessibility")]
    #[test]
    fn text_fields_report_their_role_name_text_and_state() {
        use accesskit::Action::{Click, Focus};
        use accesskit::Role::{MultilineTextInput, PasswordInput, TextInput as SingleLine};
        let (mut engine, mut ui) = (Engine::default(), Ui::default());
        engine.accessibility.set_active(true);
        let input = |id: &'static str| TextInput::new().id(id);
        let secret = "a\u{1f44d}\u{1f3fd}hunter2";
        let labelled = input("both").accessibility_label("Name").placeholder("Ada");
        let blank = input("blank")
            .accessibility_label(" ")
            .placeholder("Search");
        let password = input("password").password(true).default_text(secret);
        let root = Column::new()
            .child(labelled)
            .child(blank)
            .child(input("filled").placeholder("Search").default_text("x"))
            .child(
                password
                    .accessibility_label("Password")
                    .placeholder("Secret"),
            )
            .child(input("fixed").read_only(true))
            .child(
                crate::TextArea::new()
                    .id("off")
                    .default_text("a\nb")
                    .disabled(true),
            );
        edit(&mut engine, &mut ui);
        frame_with(&mut engine, &ui.store, &root);
        for (id, role, name, placeholder, text) in [
            ("both", SingleLine, Some("Name"), Some("Ada"), ""),
            ("blank", SingleLine, Some("Search"), None, ""),
            ("filled", SingleLine, Some("Search"), None, "x"),
            (
                "password",
                PasswordInput,
                Some("Password"),
                None,
                "\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}",
            ),
            ("fixed", SingleLine, None, None, ""),
            ("off", MultilineTextInput, None, None, "a\nb"),
        ] {
            let node = reported(&engine, id);
            assert_eq!(node.role(), role);
            assert_eq!((node.label(), node.placeholder()), (name, placeholder));
            let value = (role != MultilineTextInput).then_some(text);
            assert_eq!(node.value(), value);
            assert_eq!(node.is_read_only(), id == "fixed");
            assert_eq!(node.is_disabled(), id == "off");
            assert_eq!(node.supports_action(Focus), id != "off");
            assert!(!node.supports_action(Click));
        }
        let tree = format!("{:?}", engine.accessibility.tree("window", 1.0));
        assert!(!tree.contains("hunter2"));
    }

    #[cfg(debug_assertions)]
    #[test]
    fn a_text_field_without_a_label_or_placeholder_is_noticed() {
        let store = RefCell::new(Store::default());
        let mut engine = Engine::default();
        let root = Column::new()
            .child(TextInput::new().id("labelled").accessibility_label("Name"))
            .child(crate::TextArea::new().id("hinted").placeholder("Notes"))
            .child(TextInput::new().id("empty").accessibility_label(""))
            .child(crate::TextArea::new().id("neither"));
        frame_with(&mut engine, &store, &root);
        let unnamed = HashSet::from([Id::new("empty"), Id::new("neither")]);
        assert_eq!(engine.warned_name_ids, unnamed);
    }
}
