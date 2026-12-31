use crate::geometry::Point;
use crate::id::Id;
use crate::input::Activation;
use crate::input::HitMap;
use crate::input::Mouse;
use crate::input::{MouseButton, MouseEvent};
use crate::input::{ScrollTargets, Target};
use std::collections::HashSet;

const DRAG_THRESHOLD: f32 = 4.0;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Interaction {
    hovered: bool,
    held: bool,
    pressed: bool,
    released: bool,
    clicked: bool,
    double_clicked: bool,
    right_clicked: bool,
    dragging: bool,
    drag_delta: Point,
}

impl Interaction {
    pub fn hovered(&self) -> bool {
        self.hovered
    }

    pub fn held(&self) -> bool {
        self.held
    }

    pub fn pressed(&self) -> bool {
        self.pressed
    }

    pub fn released(&self) -> bool {
        self.released
    }

    pub fn clicked(&self) -> bool {
        self.clicked
    }

    pub fn double_clicked(&self) -> bool {
        self.double_clicked
    }

    pub fn right_clicked(&self) -> bool {
        self.right_clicked
    }

    pub fn dragging(&self) -> bool {
        self.dragging
    }

    pub fn drag_delta(&self) -> Point {
        self.drag_delta
    }

    pub(crate) fn as_disabled(self) -> Interaction {
        Interaction {
            hovered: self.hovered,
            released: self.released,
            ..Interaction::default()
        }
    }

    pub(crate) fn with_activation(self, activation: Activation) -> Interaction {
        Interaction {
            held: self.held || activation.held,
            pressed: self.pressed || activation.pressed,
            released: self.released || activation.released,
            clicked: self.clicked || activation.clicked,
            ..self
        }
    }
}

struct Click {
    target: Target,
    is_double: bool,
}

#[derive(Default)]
pub(crate) struct Pointer {
    hovered: Target,
    active: Target,
    right_active: Target,
    press_origin: Point,
    last_position: Point,
    dragging: bool,
    drag_delta: Point,
    clicked: Vec<Click>,
    right_clicked: Vec<Target>,
    pressed_on: Vec<(Target, Point)>,
    pressed: Vec<Target>,
    released: Vec<Target>,
    press_count: u32,
    scroll_targets: ScrollTargets,
    hovered_scroll: ScrollTargets,
    wheel: Point,
    precise_wheel: Point,
    shift_held: bool,
    wheel_turned: bool,
    disabled: HashSet<Id>,
    outside: bool,
}

impl Pointer {
    pub(crate) fn set_disabled(&mut self, disabled: HashSet<Id>) {
        self.disabled = disabled;
    }

    pub(crate) fn is_disabled(&self, id: Id) -> bool {
        self.disabled.contains(&id)
    }

    fn target(&self, hits: &HitMap, position: Point) -> Target {
        hits.target(position).without(&self.disabled)
    }

    pub(crate) fn has_disabled_press(&self) -> bool {
        self.active.within(&self.disabled).is_some()
    }

    fn release_disabled(&mut self) {
        self.right_active = self.right_active.without(&self.disabled);
        self.released.push(self.active.within(&self.disabled));
        self.active = self.active.without(&self.disabled);
        self.dragging &= self.active.is_some();
    }

    fn hovered_in(&self, hits: &HitMap, mouse: &Mouse) -> Target {
        if self.outside {
            return Target::default();
        }
        let under_pointer = hits.target(mouse.position());
        if self.active.is_some() {
            self.active.common(under_pointer)
        } else {
            under_pointer
        }
    }

    pub(crate) fn hover_is_outdated(&self, hits: &HitMap, mouse: &Mouse) -> bool {
        self.hovered != self.hovered_in(hits, mouse)
    }

    pub(crate) fn cursor_target(&self, hits: &HitMap, mouse: &Mouse) -> Target {
        let hovered = self.hovered_in(hits, mouse);
        if hovered.is_some() {
            hovered
        } else {
            self.active
        }
    }

    pub(crate) fn wheel(&self) -> Point {
        self.wheel
    }

    pub(crate) fn scroll_delta(&self, id: Id) -> Point {
        self.taken_by(id, self.wheel)
    }

    pub(crate) fn precise_scroll_delta(&self, id: Id) -> Point {
        self.taken_by(id, self.precise_wheel)
    }

    fn taken_by(&self, id: Id, wheel: Point) -> Point {
        let along = |target: Option<Id>, wheel: f32| if target == Some(id) { wheel } else { 0.0 };
        Point {
            x: along(self.scroll_targets.horizontal, wheel.x),
            y: along(self.scroll_targets.vertical, wheel.y),
        }
    }

    pub(crate) fn unturned_scroll_delta(&self, id: Id) -> Point {
        let delta = self.scroll_delta(id);
        if self.wheel_turned {
            Point {
                x: delta.y,
                y: delta.x,
            }
        } else {
            delta
        }
    }

    pub(crate) fn hovered_scroll(&self) -> ScrollTargets {
        self.hovered_scroll
    }

    pub(crate) fn pressed_at(&self, id: Id) -> Option<Point> {
        let mut presses = self.pressed_on.iter().rev();
        let press = presses.find(|(target, _)| target.contains(id));
        press.map(|(_, position)| *position)
    }

    fn is_past_threshold(&self, position: Point) -> bool {
        let delta_x = position.x - self.press_origin.x;
        let delta_y = position.y - self.press_origin.y;
        delta_x * delta_x + delta_y * delta_y > DRAG_THRESHOLD * DRAG_THRESHOLD
    }

    pub(crate) fn set_shift_held(&mut self, held: bool) {
        self.shift_held = held;
    }

    /// Once per frame, before update
    pub(crate) fn update(&mut self, mouse: &Mouse, hits: &HitMap) {
        self.pressed_on.clear();
        self.pressed.clear();
        self.released.clear();
        self.release_disabled();
        self.clicked.clear();
        self.right_clicked.clear();
        self.wheel = mouse.wheel();
        self.precise_wheel = mouse.precise_wheel();
        self.wheel_turned = self.shift_held && self.wheel.x == 0.0;
        if self.wheel_turned {
            for wheel in [&mut self.wheel, &mut self.precise_wheel] {
                *wheel = Point { x: wheel.y, y: 0.0 };
            }
        }

        let still_held = mouse.is_held(MouseButton::Left)
            && !mouse.events().iter().any(|event| {
                matches!(
                    event,
                    MouseEvent::Released {
                        button: MouseButton::Left,
                        ..
                    }
                )
            });
        if self.active.is_some() && still_held && !self.dragging {
            self.dragging = self.is_past_threshold(mouse.position());
        }

        for event in mouse.events() {
            match *event {
                MouseEvent::Pressed {
                    button: MouseButton::Left,
                    position,
                    click_count,
                } => {
                    self.active = self.target(hits, position);
                    self.press_origin = position;
                    self.press_count = click_count;
                    self.dragging = false;
                    self.pressed_on.push((self.active, position));
                    self.pressed.push(self.active);
                }
                MouseEvent::Released {
                    button: MouseButton::Left,
                    position,
                } => {
                    if !self.outside && !self.dragging && !self.is_past_threshold(position) {
                        self.clicked.push(Click {
                            target: self.active.common(hits.target(position)),
                            is_double: self.press_count >= 2,
                        });
                    }
                    self.released.push(std::mem::take(&mut self.active));
                    self.dragging = false;
                }
                MouseEvent::Pressed {
                    button: MouseButton::Right,
                    position,
                    ..
                } => {
                    self.right_active = self.target(hits, position);
                }
                MouseEvent::Released {
                    button: MouseButton::Right,
                    position,
                } => {
                    if !self.outside {
                        let target = self.right_active.common(hits.target(position));
                        self.right_clicked.push(target);
                    }
                    self.right_active = Target::default();
                }
                MouseEvent::Entered => self.outside = false,
                MouseEvent::Left => self.outside = true,
                MouseEvent::Cancelled { .. } => {
                    self.released.push(std::mem::take(&mut self.active));
                    self.right_active = Target::default();
                    self.pressed_on.clear();
                    self.dragging = false;
                }
                _ => {}
            }
        }

        self.hovered = self.hovered_in(hits, mouse);
        if self.outside {
            self.scroll_targets = ScrollTargets::default();
            self.hovered_scroll = ScrollTargets::default();
        } else {
            self.scroll_targets = hits.scroll_targets(mouse.position(), self.wheel);
            self.hovered_scroll = hits.hovered_scroll(mouse.position());
        }

        self.drag_delta = if self.dragging {
            Point {
                x: mouse.position().x - self.last_position.x,
                y: mouse.position().y - self.last_position.y,
            }
        } else {
            Point::default()
        };

        self.last_position = mouse.position();
    }

    /// Widget interaction
    pub(crate) fn interaction(&self, id: Id, mouse: &Mouse) -> Interaction {
        let is_dragging = self.active.contains(id) && self.dragging;
        let clicks = self.clicked.iter();
        let mut clicks = clicks.filter(|click| click.target.contains(id)).peekable();

        Interaction {
            hovered: self.hovered.contains(id),
            held: (self.active.contains(id) && mouse.is_held(MouseButton::Left))
                || self.pressed_at(id).is_some(),
            pressed: self.pressed.iter().any(|target| target.contains(id)),
            released: self.released.iter().any(|target| target.contains(id)),
            clicked: clicks.peek().is_some(),
            double_clicked: clicks.any(|click| click.is_double),
            right_clicked: self.right_clicked.iter().any(|target| target.contains(id)),
            dragging: is_dragging,
            drag_delta: if is_dragging {
                self.drag_delta
            } else {
                Point::default()
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Rect;
    use std::time::Instant;

    fn at(x: f32, y: f32) -> Point {
        Point { x, y }
    }

    fn setup() -> (Pointer, Mouse, HitMap) {
        let mut hits = HitMap::new();
        hits.add(Id::new("a"), Rect::new(0.0, 0.0, 50.0, 50.0));
        hits.add(Id::new("b"), Rect::new(100.0, 0.0, 50.0, 50.0));
        (Pointer::default(), Mouse::default(), hits)
    }

    #[test]
    fn press_and_release_on_the_same_widget_clicks() {
        let (mut pointer, mut mouse, hits) = setup();
        let now = Instant::now();
        let a = Id::new("a");

        mouse.move_to(at(10.0, 10.0));
        mouse.set_left(true, now);
        pointer.update(&mouse, &hits);
        assert!(pointer.interaction(a, &mouse).held);
        mouse.end_frame();

        mouse.set_left(false, now);
        pointer.update(&mouse, &hits);
        assert!(pointer.interaction(a, &mouse).clicked);
    }

    #[test]
    fn press_on_one_release_on_another_does_not_click() {
        let (mut pointer, mut mouse, hits) = setup();
        let now = Instant::now();

        mouse.move_to(at(10.0, 10.0));
        mouse.set_left(true, now);
        pointer.update(&mouse, &hits);
        mouse.end_frame();

        mouse.move_to(at(110.0, 10.0));
        mouse.set_left(false, now);
        pointer.update(&mouse, &hits);
        assert!(!pointer.interaction(Id::new("a"), &mouse).clicked);
        assert!(!pointer.interaction(Id::new("b"), &mouse).clicked);
    }

    #[test]
    fn drag_past_threshold_is_not_a_click() {
        let (mut pointer, mut mouse, hits) = setup();
        let now = Instant::now();
        let a = Id::new("a");

        mouse.move_to(at(10.0, 10.0));
        mouse.set_left(true, now);
        pointer.update(&mouse, &hits);
        mouse.end_frame();

        mouse.move_to(at(30.0, 10.0));
        pointer.update(&mouse, &hits);
        let during = pointer.interaction(a, &mouse);
        assert!(during.dragging);
        assert_eq!(during.drag_delta.x, 20.0);
        mouse.end_frame();

        mouse.move_to(at(10.0, 10.0));
        mouse.set_left(false, now);
        pointer.update(&mouse, &hits);
        assert!(!pointer.interaction(a, &mouse).clicked);
    }

    #[test]
    fn a_tap_is_pressed_and_clicked_in_the_same_frame() {
        let (mut pointer, mut mouse, hits) = setup();
        let now = Instant::now();
        let a = Id::new("a");

        mouse.move_to(at(10.0, 10.0));
        mouse.set_left(true, now);
        mouse.set_left(false, now);
        pointer.update(&mouse, &hits);
        let tap = pointer.interaction(a, &mouse);
        assert!(tap.held && tap.clicked);
        mouse.end_frame();

        pointer.update(&mouse, &hits);
        assert!(!pointer.interaction(a, &mouse).held);
    }

    #[test]
    fn two_fast_clicks_in_one_frame_are_a_double_click() {
        let (mut pointer, mut mouse, hits) = setup();
        let now = Instant::now();
        let a = Id::new("a");

        mouse.move_to(at(10.0, 10.0));
        for _ in 0..2 {
            mouse.set_left(true, now);
            mouse.set_left(false, now);
        }
        pointer.update(&mouse, &hits);

        let result = pointer.interaction(a, &mouse);
        assert!(result.clicked && result.double_clicked);
    }

    #[test]
    fn every_widget_clicked_in_one_frame_reports_its_own_click() {
        let (mut pointer, mut mouse, hits) = setup();
        let now = Instant::now();
        let [a, b] = [Id::new("a"), Id::new("b")];
        for (x, clicks) in [(10.0, 2), (110.0, 1), (75.0, 1)] {
            mouse.move_to(at(x, 10.0));
            mouse.set_right(true);
            mouse.set_right(false);
            for _ in 0..clicks {
                mouse.set_left(true, now);
                mouse.set_left(false, now);
            }
        }
        pointer.update(&mouse, &hits);
        for (id, is_double) in [(a, true), (b, false)] {
            let result = pointer.interaction(id, &mouse);
            assert!(result.clicked && result.right_clicked && result.pressed);
            assert_eq!(result.double_clicked, is_double);
            assert!(pointer.pressed_at(id).is_some());
        }
        mouse.end_frame();

        pointer.update(&mouse, &hits);
        for id in [a, b] {
            let mut later = pointer.interaction(id, &mouse);
            later.hovered = false;
            assert_eq!(later, Interaction::default());
            assert_eq!(pointer.pressed_at(id), None);
        }
    }

    #[test]
    fn a_click_that_ends_in_the_frame_of_the_next_press_is_not_a_drag() {
        for (moved_first, clicks) in [(false, true), (true, false)] {
            let (mut pointer, mut mouse, hits) = setup();
            let now = Instant::now();
            let [a, b] = [Id::new("a"), Id::new("b")];
            mouse.move_to(at(10.0, 10.0));
            mouse.set_left(true, now);
            pointer.update(&mouse, &hits);
            mouse.end_frame();
            if moved_first {
                mouse.move_to(at(20.0, 10.0));
                pointer.update(&mouse, &hits);
                mouse.end_frame();
            }

            mouse.set_left(false, now);
            mouse.move_to(at(110.0, 10.0));
            mouse.set_left(true, now);
            pointer.update(&mouse, &hits);
            assert_eq!(pointer.interaction(a, &mouse).clicked, clicks);
            let second = pointer.interaction(b, &mouse);
            assert!(second.pressed && !second.clicked && !second.dragging);
        }
    }

    #[test]
    fn a_drag_that_ends_within_one_frame_is_not_a_click() {
        for (release_x, clicks) in [(14.0, true), (15.0, false)] {
            for pressed_again in [false, true] {
                let (mut pointer, mut mouse, hits) = setup();
                let now = Instant::now();
                mouse.move_to(at(10.0, 10.0));
                mouse.set_left(true, now);
                pointer.update(&mouse, &hits);
                mouse.end_frame();

                mouse.move_to(at(release_x, 10.0));
                mouse.set_left(false, now);
                if pressed_again {
                    mouse.move_to(at(110.0, 10.0));
                    mouse.set_left(true, now);
                }
                pointer.update(&mouse, &hits);
                let result = pointer.interaction(Id::new("a"), &mouse);
                assert_eq!(result.clicked, clicks, "{release_x} {pressed_again}");
            }
        }
    }

    #[test]
    fn a_press_starts_once_and_ends_once_only_for_the_widget_it_began_on() {
        let (mut pointer, mut mouse, hits) = setup();
        let now = Instant::now();
        let mut frame = |change: &dyn Fn(&mut Mouse)| {
            change(&mut mouse);
            pointer.update(&mouse, &hits);
            let seen = ["a", "b"].map(|id| {
                let seen = pointer.interaction(Id::new(id), &mouse);
                [seen.pressed, seen.held, seen.released, seen.clicked]
            });
            mouse.end_frame();
            seen
        };
        let nothing = [false; 4];
        let press = |mouse: &mut Mouse| {
            mouse.move_to(at(10.0, 10.0));
            mouse.set_left(true, now);
        };
        let ends: [&dyn Fn(&mut Mouse); 3] = [
            &|mouse| {
                mouse.move_to(at(110.0, 10.0));
                mouse.set_left(false, now);
            },
            &|mouse| {
                mouse.leave();
                mouse.set_left(false, now);
            },
            &|mouse| mouse.cancel(),
        ];
        for end in ends {
            assert_eq!(frame(&press), [[true, true, false, false], nothing]);
            assert_eq!(frame(&|_| {}), [[false, true, false, false], nothing]);
            assert_eq!(frame(end), [[false, false, true, false], nothing]);
            assert_eq!(frame(&|mouse| mouse.set_left(false, now)), [nothing; 2]);
        }
        let interrupted_at_once = frame(&|mouse| {
            press(mouse);
            mouse.cancel();
        });
        assert_eq!(interrupted_at_once, [[true, false, true, false], nothing]);
    }

    #[test]
    fn a_drag_ends_when_its_widget_is_disabled() {
        let (mut pointer, mut mouse, hits) = setup();
        let [a, b] = [Id::new("a"), Id::new("b")];
        mouse.move_to(at(10.0, 10.0));
        mouse.set_left(true, Instant::now());
        pointer.update(&mouse, &hits);
        mouse.end_frame();
        mouse.move_to(at(110.0, 10.0));
        pointer.update(&mouse, &hits);
        assert!(pointer.interaction(a, &mouse).dragging);
        assert!(pointer.cursor_target(&hits, &mouse).contains(a));

        pointer.set_disabled(HashSet::from([a]));
        pointer.update(&mouse, &hits);
        assert!(!pointer.interaction(a, &mouse).dragging);
        assert!(pointer.cursor_target(&hits, &mouse).contains(b));
    }
}
