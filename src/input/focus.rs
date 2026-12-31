use crate::geometry::Point;
use crate::id::Id;
use crate::input::keyboard::{KeyEvent, KeyState};
use crate::input::{
    HitMap, InputMethodEvent, Key, KeyPress, Keyboard, KeyboardEvent, Mouse, MouseButton,
    MouseEvent, Platform, TypedEvent,
};
#[cfg(feature = "accessibility")]
use crate::text_edit::CaretSide;
use crate::widget::Axis;
use std::collections::HashSet;
use std::ops::Range;
use winit::keyboard::PhysicalKey;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum FocusRequest {
    Focus(Id),
    Blur,
    Next,
    Previous,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Activation {
    pub(crate) held: bool,
    pub(crate) pressed: bool,
    pub(crate) released: bool,
    pub(crate) clicked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Movement {
    Lines(f32),
    Pages(f32),
    Start,
    End,
}

impl Movement {
    pub(crate) fn is_forward(self) -> bool {
        match self {
            Movement::Lines(count) | Movement::Pages(count) => count > 0.0,
            Movement::Start => false,
            Movement::End => true,
        }
    }

    fn of_key(key: Key) -> Option<(&'static [Axis], Movement)> {
        const VERTICAL: &[Axis] = &[Axis::Vertical];
        const HORIZONTAL: &[Axis] = &[Axis::Horizontal];
        const EITHER: &[Axis] = &[Axis::Vertical, Axis::Horizontal];
        Some(match key {
            Key::ArrowUp => (VERTICAL, Movement::Lines(-1.0)),
            Key::ArrowDown => (VERTICAL, Movement::Lines(1.0)),
            Key::ArrowLeft => (HORIZONTAL, Movement::Lines(-1.0)),
            Key::ArrowRight => (HORIZONTAL, Movement::Lines(1.0)),
            Key::PageUp => (EITHER, Movement::Pages(-1.0)),
            Key::PageDown => (EITHER, Movement::Pages(1.0)),
            Key::Home => (EITHER, Movement::Start),
            Key::End => (EITHER, Movement::End),
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum FieldEvent {
    TabbedInto,
    ScrollbarPressed,
    Pressed {
        position: Point,
        click_count: u32,
        extend: bool,
    },
    Dragged(Point),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum CompositionEvent {
    Preedit(String),
    PreeditRange(Option<Range<usize>>),
    Committed(String),
    Finished,
}

#[cfg(feature = "accessibility")]
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum TextRequest {
    SetText(String),
    ReplaceSelection(String),
    Select {
        anchor: usize,
        caret: (usize, CaretSide),
    },
    Show(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum FieldInput {
    #[cfg(feature = "accessibility")]
    Request(TextRequest),
    Event(FieldEvent),
    PrimaryPaste(Point),
    Composition(CompositionEvent),
}

pub(crate) type KeyRule = Box<dyn Fn(&KeyPress) -> bool>;

#[derive(Default)]
pub(crate) struct FocusFrame {
    pub(crate) order: Vec<Id>,
    pub(crate) first_default: Option<Id>,
    pub(crate) without_activation: Vec<Id>,
    pub(crate) key_rules: Vec<(Id, KeyRule)>,
    pub(crate) reveal_deltas: Vec<(Id, Point)>,
    pub(crate) text_fields: Vec<Id>,
    pub(crate) composing_fields: Vec<Id>,
}

#[derive(Default)]
pub(crate) struct Focus {
    focused: Option<Id>,
    ring: bool,
    reveal: Option<Id>,
    order: Vec<Id>,
    resume_after: Vec<Id>,
    space_held: Option<Id>,
    pressed: Vec<Id>,
    ended_presses: Vec<Id>,
    released: Vec<Id>,
    clicked: Vec<Id>,
    without_activation: Vec<Id>,
    scrolls: Vec<(Id, Axis, Movement)>,
    key_rules: Vec<(Id, KeyRule)>,
    reveal_deltas: Vec<(Id, Point)>,
    taken_presses: Vec<(Id, usize, KeyPress)>,
    untaken_keys: Vec<(Option<Id>, Key)>,
    app_keys: Vec<(PhysicalKey, Key)>,
    released_keys: Vec<Key>,
    field_events: Vec<(Id, usize, FieldInput)>,
    dragging: Option<Id>,
    text_fields: Vec<Id>,
    composing_fields: Vec<Id>,
    preedit: Option<String>,
    finished_compositions: u64,
    remembered_commit: Option<String>,
}

impl Focus {
    pub(crate) fn focused(&self) -> Option<Id> {
        self.focused
    }

    pub(crate) fn shows_ring(&self, id: Id) -> bool {
        self.ring && self.focused == Some(id)
    }

    pub(crate) fn wants_reveal(&self) -> bool {
        self.reveal.is_some()
    }

    pub(crate) fn reveals(&self, id: Id) -> bool {
        self.reveal == Some(id)
    }

    pub(crate) fn activation(&self, id: Id) -> Activation {
        let pressed = self.pressed.contains(&id);
        Activation {
            held: self.space_held == Some(id) || pressed,
            pressed,
            released: self.released.contains(&id),
            clicked: self.clicked.contains(&id),
        }
    }

    pub(crate) fn begin_frame(&mut self) {
        self.pressed.clear();
        self.clicked.clear();
        self.scrolls.clear();
        self.taken_presses.clear();
        self.untaken_keys.clear();
        self.released_keys.clear();
        self.field_events
            .retain(|(_, _, event)| *event == FieldInput::Composition(CompositionEvent::Finished));
        for (_, after_presses, _) in &mut self.field_events {
            *after_presses = 0;
        }
    }

    pub(crate) fn clear_field_events(&mut self) {
        self.field_events.clear();
    }

    pub(crate) fn finishes_composition(&self, id: Id) -> bool {
        let finished = FieldInput::Composition(CompositionEvent::Finished);
        self.field_events
            .iter()
            .any(|(field, _, event)| *field == id && *event == finished)
    }

    pub(crate) fn finished_compositions(&self) -> u64 {
        self.finished_compositions
    }

    pub(crate) fn is_composing(&self) -> bool {
        self.preedit.is_some()
    }

    pub(crate) fn taken_presses(&self, id: Id, rule: usize) -> Vec<KeyPress> {
        self.taken_presses
            .iter()
            .filter(|(taker, by_rule, _)| *taker == id && *by_rule == rule)
            .map(|(_, _, press)| press.clone())
            .collect()
    }

    pub(crate) fn reveal_delta(&self, id: Id) -> Point {
        let mut deltas = self.reveal_deltas.iter();
        deltas
            .find(|(scroller, _)| *scroller == id)
            .map_or(Point::default(), |(_, delta)| *delta)
    }

    pub(crate) fn field_events(
        &self,
        id: Id,
        after_presses: usize,
    ) -> impl Iterator<Item = &FieldInput> + '_ {
        self.field_events
            .iter()
            .filter(move |(field, after, _)| (*field, *after) == (id, after_presses))
            .map(|(_, _, event)| event)
    }

    fn add_field_input(&mut self, id: Id, input: FieldInput) {
        let presses = self.taken_presses(id, 0).len();
        self.field_events.push((id, presses, input));
    }

    fn add_field_event(&mut self, id: Id, event: FieldEvent) {
        self.add_field_input(id, FieldInput::Event(event));
    }

    fn compose(&mut self, id: Id, event: CompositionEvent) {
        self.add_field_input(id, FieldInput::Composition(event));
    }

    fn drag_to(&mut self, position: Point) {
        self.dragging = self.dragging.filter(|id| self.focused == Some(*id));
        if let Some(id) = self.dragging {
            self.add_field_event(id, FieldEvent::Dragged(position));
        }
    }

    pub(crate) fn untaken_keys(&self) -> impl Iterator<Item = Key> {
        self.untaken_keys.iter().map(|(_, key)| *key)
    }

    pub(crate) fn released_keys(&self) -> &[Key] {
        &self.released_keys
    }

    fn release_app_keys(&mut self, is_released: impl Fn(PhysicalKey) -> bool) {
        let released = self.app_keys.extract_if(.., |(held, _)| is_released(*held));
        self.released_keys.extend(released.map(|(_, key)| key));
    }

    pub(crate) fn left_key(&self, id: Id, key: Key) -> bool {
        self.untaken_keys.contains(&(Some(id), key))
    }

    fn take_press(&mut self, press: KeyPress) -> bool {
        let Some(focused) = self.focused else {
            return false;
        };
        let mut rules = self.key_rules.iter().filter(|(id, _)| *id == focused);
        let Some(rule) = rules.position(|(_, takes)| takes(&press)) else {
            return false;
        };
        self.taken_presses.push((focused, rule, press));
        true
    }

    #[cfg(feature = "accessibility")]
    pub(crate) fn click(&mut self, id: Id) {
        if !self.without_activation.contains(&id) {
            self.clicked.push(id);
        }
    }

    #[cfg(feature = "accessibility")]
    pub(crate) fn request_text(&mut self, id: Id, request: TextRequest) {
        if self.focused == Some(id) {
            self.finish_and_remember_composition();
        }
        self.add_field_input(id, FieldInput::Request(request));
    }

    #[cfg(feature = "accessibility")]
    pub(crate) fn scroll_into_view(&mut self, id: Id) {
        self.reveal = Some(id);
    }

    #[cfg(feature = "accessibility")]
    pub(crate) fn scroll(&mut self, id: Id, axis: Axis, movement: Movement) {
        self.scrolls.push((id, axis, movement));
    }

    pub(crate) fn scrolls(&self, id: Id, axis: Axis) -> impl Iterator<Item = Movement> {
        self.scrolls
            .iter()
            .filter(move |(target, along, _)| *target == id && *along == axis)
            .map(|(_, _, movement)| *movement)
    }

    fn activated(&self) -> Option<Id> {
        self.focused
            .filter(|id| !self.without_activation.contains(id))
    }

    fn scroll_with(&mut self, key: Key, hits: &HitMap) {
        let Some((id, (axes, movement))) = self.focused.zip(Movement::of_key(key)) else {
            return;
        };
        self.ring = true;
        let target = axes
            .iter()
            .find_map(|axis| Some((hits.key_target(id, *axis, movement)?, *axis)));
        if let Some((target, axis)) = target {
            self.scrolls.push((target, axis, movement));
        }
    }

    pub(crate) fn update(&mut self, mouse: &Mouse, hits: &HitMap, keyboard: &Keyboard) {
        let mut keys = keyboard.events_in_order().into_iter().peekable();
        for (index, event) in mouse.events().iter().enumerate() {
            while let Some((_, event)) = keys.next_if(|(mouse_events, _)| *mouse_events <= index) {
                self.handle_typed_event(&event, hits);
            }
            if matches!(event, MouseEvent::Pressed { .. }) {
                self.ring = false;
                self.remembered_commit = None;
            }
            match *event {
                MouseEvent::Pressed {
                    button: MouseButton::Left,
                    position,
                    click_count,
                } => {
                    let target = hits.focus_target(position);
                    match target {
                        Some(id) => self.focus_with_mouse(id),
                        None => self.clear(),
                    }
                    let on_scrollbar = hits.is_scrollbar(position);
                    self.dragging = target.filter(|_| !on_scrollbar);
                    if let Some(id) = target {
                        let press = if on_scrollbar {
                            FieldEvent::ScrollbarPressed
                        } else {
                            FieldEvent::Pressed {
                                position,
                                click_count,
                                extend: keyboard.modifiers().shift(),
                            }
                        };
                        self.add_field_event(id, press);
                    }
                }
                MouseEvent::Released {
                    button: MouseButton::Left,
                    position,
                } => {
                    self.drag_to(position);
                    self.dragging = None;
                }
                MouseEvent::Pressed {
                    button: MouseButton::Middle,
                    position,
                    ..
                } if Platform::CURRENT == Platform::Linux && !hits.is_scrollbar(position) => {
                    let target = hits.focus_target(position);
                    if let Some(id) = target.filter(|id| self.text_fields.contains(id)) {
                        self.focus_with_mouse(id);
                        self.add_field_input(id, FieldInput::PrimaryPaste(position));
                    }
                }
                MouseEvent::Cancelled { position } => {
                    self.drag_to(position);
                    self.dragging = None;
                }
                _ => {}
            }
        }
        for (_, event) in keys {
            self.handle_typed_event(&event, hits);
        }
        self.drag_to(mouse.position());
        self.released = std::mem::take(&mut self.ended_presses);
    }

    fn end_space_press(&mut self) -> Option<Id> {
        let id = self.space_held.take();
        self.ended_presses.extend(id);
        id
    }

    fn focus_with_mouse(&mut self, id: Id) {
        if self.focused == Some(id) {
            self.finish_and_remember_composition();
        } else {
            self.set(id, false);
        }
    }

    fn handle_typed_event(&mut self, event: &TypedEvent<'_>, hits: &HitMap) {
        match event {
            TypedEvent::Keyboard(KeyboardEvent::Key(event)) => self.handle_key(event, hits),
            TypedEvent::Keyboard(KeyboardEvent::Cancelled) => {
                self.end_space_press();
                self.release_app_keys(|_| true);
            }
            TypedEvent::InputMethod(event) => self.handle_input_method(event),
        }
    }

    fn handle_input_method(&mut self, event: &InputMethodEvent) {
        let field = self.focused.filter(|id| self.composing_fields.contains(id));
        match event {
            InputMethodEvent::Enabled => {}
            InputMethodEvent::Disabled => {
                self.finish_composition();
            }
            InputMethodEvent::WindowDeactivated => self.finish_and_remember_composition(),
            InputMethodEvent::Preedit(text) if text.is_empty() => {
                if let Some(id) = field
                    && self.preedit.take().is_some()
                {
                    self.compose(id, CompositionEvent::Preedit(String::new()));
                }
            }
            InputMethodEvent::Preedit(text) => {
                self.remembered_commit = None;
                if let Some(id) = field {
                    self.preedit = Some(text.clone());
                    self.compose(id, CompositionEvent::Preedit(text.clone()));
                }
            }
            InputMethodEvent::PreeditRange(range) => {
                if let Some(id) = field.filter(|_| self.is_composing()) {
                    self.compose(id, CompositionEvent::PreeditRange(range.clone()));
                }
            }
            InputMethodEvent::Commit(text) => {
                self.preedit = None;
                let repeats = self.remembered_commit.take().as_ref() == Some(text);
                if let Some(id) = field.filter(|_| !repeats) {
                    self.compose(id, CompositionEvent::Committed(text.clone()));
                }
            }
        }
    }

    fn finish_composition(&mut self) -> Option<String> {
        let (id, preedit) = self.focused.zip(self.preedit.take())?;
        self.finished_compositions += 1;
        self.compose(id, CompositionEvent::Finished);
        Some(preedit)
    }

    fn finish_and_remember_composition(&mut self) {
        if let Some(preedit) = self.finish_composition() {
            self.remembered_commit = Some(preedit);
        }
    }

    fn handle_key(&mut self, event: &KeyEvent, hits: &HitMap) {
        if event.state == KeyState::Pressed {
            if self.is_composing() {
                return;
            }
            self.remembered_commit = None;
            if self.take_press(event.to_press()) {
                return;
            }
            let focused = self.focused;
            if let Some(key) = event.logical_key {
                self.untaken_keys.push((focused, key));
                let held = (event.physical_key, key);
                if !self.app_keys.contains(&held) {
                    self.app_keys.push(held);
                }
            }
        } else {
            self.release_app_keys(|held| held == event.physical_key);
        }
        match (event.logical_key, event.state) {
            (Some(Key::Tab), KeyState::Pressed) if event.modifiers.only_shift_or_none() => {
                let before = self.focused;
                self.advance(event.modifiers.shift());
                if let Some(id) = self.focused.filter(|_| self.focused != before) {
                    self.add_field_event(id, FieldEvent::TabbedInto);
                }
            }
            (Some(Key::Enter), KeyState::Pressed)
                if event.modifiers.only_shift_or_none() && !event.repeat =>
            {
                if let Some(id) = self.activated() {
                    self.ring = true;
                    self.pressed.push(id);
                    self.ended_presses.push(id);
                    self.clicked.push(id);
                }
            }
            (Some(Key::Space), KeyState::Pressed)
                if event.modifiers.only_shift_or_none() && !event.repeat =>
            {
                if let Some(id) = self.activated() {
                    self.ring = true;
                    self.pressed.push(id);
                    self.space_held = Some(id);
                }
            }
            (Some(Key::Space), KeyState::Released) => {
                if let Some(id) = self.end_space_press() {
                    self.clicked.push(id);
                }
            }
            (Some(key), KeyState::Pressed) if event.modifiers.only_shift_or_none() => {
                self.scroll_with(key, hits);
            }
            _ => {}
        }
    }

    pub(crate) fn request(&mut self, request: FocusRequest) -> Result<(), Id> {
        match request {
            FocusRequest::Focus(id) => {
                if !self.order.contains(&id) {
                    return Err(id);
                }
                self.set(id, true);
            }
            FocusRequest::Blur => self.clear(),
            FocusRequest::Next => self.advance(false),
            FocusRequest::Previous => self.advance(true),
        }
        Ok(())
    }

    pub(crate) fn end_frame(&mut self, frame: FocusFrame) {
        self.reveal = None;
        self.without_activation = frame.without_activation;
        self.key_rules = frame.key_rules;
        self.reveal_deltas = frame.reveal_deltas;
        self.text_fields = frame.text_fields;
        self.composing_fields = frame.composing_fields;
        let mut seen = HashSet::new();
        let order = frame.order.into_iter().filter(|id| seen.insert(*id));
        let previous = std::mem::replace(&mut self.order, order.collect());
        if let Some(focused) = self.focused
            && !seen.contains(&focused)
        {
            self.clear();
            self.resume_after = previous
                .into_iter()
                .take_while(|id| *id != focused)
                .collect();
        }
        if let Some(id) = frame.first_default {
            self.set(id, true);
        }
        if !self
            .focused
            .is_some_and(|id| self.composing_fields.contains(&id))
        {
            self.preedit = None;
        }
    }

    fn set(&mut self, id: Id, ring: bool) {
        if self.focused != Some(id) {
            self.finish_and_remember_composition();
            self.end_space_press();
            self.reveal = ring.then_some(id);
        }
        self.focused = Some(id);
        self.ring = ring;
        self.resume_after.clear();
    }

    fn clear(&mut self) {
        self.finish_and_remember_composition();
        self.focused = None;
        self.ring = false;
        self.reveal = None;
        self.end_space_press();
        self.resume_after.clear();
    }

    fn position(&self, id: Id) -> Option<usize> {
        self.order.iter().position(|other| *other == id)
    }

    fn advance(&mut self, backward: bool) {
        let count = self.order.len();
        if count == 0 {
            return;
        }
        let index = match self.focused.and_then(|id| self.position(id)) {
            Some(current) if backward => (current + count - 1) % count,
            Some(current) => (current + 1) % count,
            None => {
                let next = self
                    .resume_after
                    .iter()
                    .rev()
                    .find_map(|id| self.position(*id))
                    .map_or(0, |index| index + 1);
                if backward {
                    (next + count - 1) % count
                } else {
                    next % count
                }
            }
        };
        self.set(self.order[index], true);
        self.reveal = self.focused;
    }
}
