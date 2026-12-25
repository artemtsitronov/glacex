use crate::geometry::Point;
use std::time::{Duration, Instant};

const DOUBLE_CLICK_TIME: Duration = Duration::from_millis(400);
const DOUBLE_CLICK_DISTANCE: f32 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MouseButton {
    Left,
    Middle,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum MouseEvent {
    Pressed {
        button: MouseButton,
        position: Point,
        click_count: u32,
    },
    Released {
        button: MouseButton,
        position: Point,
    },
    Entered,
    Left,
    Cancelled {
        position: Point,
    },
}

#[derive(Default)]
pub(crate) struct Mouse {
    position: Point,
    held: [bool; 3], // Indexed by MouseButton: Left, Middle, Right
    click_count: u32,
    last_press: Option<(Instant, Point)>,
    events: Vec<MouseEvent>,
    wheel: Point,
    precise_wheel: Point,
    outside: bool,
}

impl Mouse {
    pub(crate) fn move_to(&mut self, position: Point) {
        self.position = position;
        if std::mem::take(&mut self.outside) {
            self.events.push(MouseEvent::Entered);
        }
    }

    pub(crate) fn enter(&mut self) {
        if !self.outside {
            self.cancel();
        }
    }

    pub(crate) fn leave(&mut self) {
        if !self.outside {
            self.outside = true;
            self.events.push(MouseEvent::Left);
        }
    }

    pub(crate) fn cancel(&mut self) {
        if self.held.contains(&true) {
            self.held = [false; 3];
            let position = self.position;
            self.events.push(MouseEvent::Cancelled { position });
        }
    }

    pub(crate) fn position(&self) -> Point {
        self.position
    }

    pub(crate) fn is_held(&self, button: MouseButton) -> bool {
        self.held[button as usize]
    }

    fn set_button(&mut self, button: MouseButton, held: bool, click_count: u32) {
        if held && self.is_held(button) {
            self.cancel();
        }
        let was_held = std::mem::replace(&mut self.held[button as usize], held);
        let position = self.position;
        if held && !was_held {
            self.events.push(MouseEvent::Pressed {
                button,
                position,
                click_count,
            });
        } else if !held && was_held {
            self.events.push(MouseEvent::Released { button, position })
        }
    }

    /// Window layer calls this on button events (left). Also responsible for click_count
    pub(crate) fn set_left(&mut self, held: bool, now: Instant) {
        if held {
            let is_repeat = match self.last_press {
                Some((last_time, last_position)) => {
                    let delta_x = self.position.x - last_position.x;
                    let delta_y = self.position.y - last_position.y;
                    now.duration_since(last_time) < DOUBLE_CLICK_TIME
                        && delta_x * delta_x + delta_y * delta_y
                            < DOUBLE_CLICK_DISTANCE * DOUBLE_CLICK_DISTANCE
                }
                None => false,
            };
            self.click_count = if is_repeat { self.click_count + 1 } else { 1 };
            self.last_press = Some((now, self.position));
        }
        self.set_button(MouseButton::Left, held, self.click_count);
    }

    /// Window layer calls this on button events (middle)
    pub(crate) fn set_middle(&mut self, held: bool) {
        self.set_button(MouseButton::Middle, held, 1);
    }

    /// Window layer calls this on button events (right)
    pub(crate) fn set_right(&mut self, held: bool) {
        self.set_button(MouseButton::Right, held, 1);
    }

    /// Clears the event list, held state stays.
    pub(crate) fn end_frame(&mut self) {
        self.events.clear();
        self.wheel = Point::default();
        self.precise_wheel = Point::default();
    }

    pub(crate) fn events(&self) -> &[MouseEvent] {
        &self.events
    }

    pub(crate) fn precise_wheel(&self) -> Point {
        self.precise_wheel
    }

    pub(crate) fn add_wheel(&mut self, delta: Point) {
        self.add_wheel_notches(delta);
        self.precise_wheel = Point {
            x: self.precise_wheel.x + delta.x,
            y: self.precise_wheel.y + delta.y,
        };
    }

    pub(crate) fn add_wheel_notches(&mut self, delta: Point) {
        self.wheel = Point {
            x: self.wheel.x + delta.x,
            y: self.wheel.y + delta.y,
        };
    }

    pub(crate) fn wheel(&self) -> Point {
        self.wheel
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Full click
    fn click(mouse: &mut Mouse, at: Point, when: Instant) {
        mouse.move_to(at);
        mouse.set_left(true, when);
        mouse.set_left(false, when);
    }

    #[test]
    fn double_click_rules() {
        let start = Instant::now();
        let here = Point { x: 100.0, y: 100.0 };
        let mut mouse = Mouse::default();

        click(&mut mouse, here, start);
        assert_eq!(mouse.click_count, 1);

        click(
            &mut mouse,
            Point { x: 103.0, y: 100.0 },
            start + Duration::from_millis(300),
        );
        assert_eq!(mouse.click_count, 2);

        click(&mut mouse, here, start + Duration::from_millis(800));
        assert_eq!(mouse.click_count, 1);

        click(
            &mut mouse,
            Point { x: 130.0, y: 100.0 },
            start + Duration::from_millis(900),
        );
        assert_eq!(mouse.click_count, 1);
    }

    #[test]
    fn two_clicks_in_one_frame_keep_every_event_in_order() {
        let mut mouse = Mouse::default();
        let now = Instant::now();
        let at = mouse.position;

        mouse.set_left(true, now);
        mouse.set_left(false, now);
        mouse.set_left(true, now);
        mouse.set_left(false, now);

        assert_eq!(
            mouse.events(),
            &[
                MouseEvent::Pressed {
                    button: MouseButton::Left,
                    position: at,
                    click_count: 1
                },
                MouseEvent::Released {
                    button: MouseButton::Left,
                    position: at
                },
                MouseEvent::Pressed {
                    button: MouseButton::Left,
                    position: at,
                    click_count: 2
                },
                MouseEvent::Released {
                    button: MouseButton::Left,
                    position: at
                },
            ]
        );
    }

    #[test]
    fn a_release_that_never_arrived_ends_when_the_pointer_enters_or_presses_again() {
        let now = Instant::now();
        let pressed = || {
            let mut mouse = Mouse::default();
            mouse.set_left(true, now);
            mouse.end_frame();
            mouse
        };
        let mut mouse = pressed();
        mouse.enter();
        assert!(!mouse.is_held(MouseButton::Left));
        assert!(matches!(mouse.events(), [MouseEvent::Cancelled { .. }]));

        let mut mouse = pressed();
        mouse.set_left(true, now);
        assert!(mouse.is_held(MouseButton::Left));
        assert!(matches!(
            mouse.events(),
            [MouseEvent::Cancelled { .. }, MouseEvent::Pressed { .. }]
        ));

        let mut mouse = pressed();
        mouse.leave();
        mouse.enter();
        mouse.move_to(Point { x: 5.0, y: 5.0 });
        assert!(mouse.is_held(MouseButton::Left));
    }
}
