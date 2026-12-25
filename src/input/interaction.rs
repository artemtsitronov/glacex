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
    pressed: bool,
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

    pub fn pressed(&self) -> bool {
        self.pressed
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
            ..Interaction::default()
        }
    }

    pub(crate) fn with_activation(self, activation: Activation) -> Interaction {
        Interaction {
            pressed: self.pressed || activation.pressed,
            clicked: self.clicked || activation.clicked,
            ..self
        }
    }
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
    clicked: Target,
    double_clicked: bool,
    right_clicked: Target,
    pressed_on: Target,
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

    pub(crate) fn cursor_target(&self, hits: &HitMap, mouse: &Mouse) -> Target {
        if self.dragging {
            self.active
        } else if self.outside {
            Target::default()
        } else {
            hits.target(mouse.position())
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
        self.pressed_on.contains(id).then_some(self.press_origin)
    }

    pub(crate) fn set_shift_held(&mut self, held: bool) {
        self.shift_held = held;
    }

    /// Once per frame, before update
    pub(crate) fn update(&mut self, mouse: &Mouse, hits: &HitMap) {
        self.pressed_on = Target::default();
        self.clicked = Target::default();
        self.right_clicked = Target::default();
        self.double_clicked = false;
        self.wheel = mouse.wheel();
        self.precise_wheel = mouse.precise_wheel();
        self.wheel_turned = self.shift_held && self.wheel.x == 0.0;
        if self.wheel_turned {
            for wheel in [&mut self.wheel, &mut self.precise_wheel] {
                *wheel = Point { x: wheel.y, y: 0.0 };
            }
        }

        if self.active.is_some() && mouse.is_held(MouseButton::Left) && !self.dragging {
            let delta_x = mouse.position().x - self.press_origin.x;
            let delta_y = mouse.position().y - self.press_origin.y;
            if delta_x * delta_x + delta_y * delta_y > DRAG_THRESHOLD * DRAG_THRESHOLD {
                self.dragging = true;
            }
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
                    self.pressed_on = self.active;
                }
                MouseEvent::Released {
                    button: MouseButton::Left,
                    position,
                } => {
                    if !self.outside && !self.dragging {
                        self.clicked = self.active.common(hits.target(position));
                        self.double_clicked = self.press_count >= 2;
                    }
                    self.active = Target::default();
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
                        self.right_clicked = self.right_active.common(hits.target(position));
                    }
                    self.right_active = Target::default();
                }
                MouseEvent::Entered => self.outside = false,
                MouseEvent::Left => self.outside = true,
                MouseEvent::Cancelled { .. } => {
                    self.active = Target::default();
                    self.right_active = Target::default();
                    self.pressed_on = Target::default();
                    self.dragging = false;
                }
                _ => {}
            }
        }

        if self.outside {
            self.hovered = Target::default();
            self.scroll_targets = ScrollTargets::default();
            self.hovered_scroll = ScrollTargets::default();
        } else {
            self.hovered = hits.target(mouse.position());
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
        let clicked = self.clicked.contains(id);

        Interaction {
            hovered: self.hovered.contains(id),
            pressed: (self.active.contains(id) && mouse.is_held(MouseButton::Left))
                || self.pressed_on.contains(id),
            clicked,
            double_clicked: clicked && self.double_clicked,
            right_clicked: self.right_clicked.contains(id),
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
        assert!(pointer.interaction(a, &mouse).pressed);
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
        assert!(tap.pressed && tap.clicked);
        mouse.end_frame();

        pointer.update(&mouse, &hits);
        assert!(!pointer.interaction(a, &mouse).pressed);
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
}
