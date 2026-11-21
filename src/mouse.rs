use crate::geometry::Point;
use std::time::{Duration, Instant};

const DOUBLE_CLICK_TIME: Duration = Duration::from_millis(400);
const DOUBLE_CLICK_DISTANCE: f32 = 5.0;

/// One button state this frame
#[derive(Clone, Copy, Debug, Default)]
pub struct ButtonState {
    pub held: bool,
    pub pressed: bool,
    pub released: bool,
}

impl ButtonState {
    fn set(&mut self, held: bool) -> bool {
        let went_down = held && !self.held;
        if went_down {
            self.pressed = true;
        }
        if !held && self.held {
            self.released = true;
        }
        self.held = held;
        went_down
    }
}

#[derive(Default)]
pub struct Mouse {
    pub position: Point,
    pub left: ButtonState,
    pub middle: ButtonState,
    pub right: ButtonState,
    pub click_count: u32,
    last_press: Option<(Instant, Point)>,
}

impl Mouse {
    pub fn move_to(&mut self, position: Point) {
        self.position = position;
    }

    /// Window layer calls this on button events (left). Also responsible for click_count
    pub fn set_button_left(&mut self, held: bool, now: Instant) {
        if self.left.set(held) {
            let is_repeat = match self.last_press {
                Some((last_time, last_position)) => {
                    let dx = self.position.x - last_position.x;
                    let dy = self.position.y - last_position.y;
                    now.duration_since(last_time) < DOUBLE_CLICK_TIME
                        && dx * dx + dy * dy < DOUBLE_CLICK_DISTANCE * DOUBLE_CLICK_DISTANCE
                }
                None => false,
            };
            self.click_count = if is_repeat { self.click_count + 1 } else { 1 };
            self.last_press = Some((now, self.position));
        }
    }

    /// Window layer calls this on button events (middle)
    pub fn set_middle(&mut self, held: bool) -> bool {
        self.middle.set(held)
    }

    /// Window layer calls this on button events (right)
    pub fn set_right(&mut self, held: bool) -> bool {
        self.right.set(held)
    }

    /// Clears pressed and released, keeps held
    pub fn end_frame(&mut self) {
        for button in [&mut self.left, &mut self.middle, &mut self.right] {
            button.pressed = false;
            button.released = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Full click
    fn click(mouse: &mut Mouse, at: Point, when: Instant) {
        mouse.move_to(at);
        mouse.set_button_left(true, when);
        mouse.set_button_left(false, when);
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
    fn quick_click_survives_until_end_frame() {
        let mut mouse = Mouse::default();
        let now = Instant::now();
        mouse.set_button_left(true, now);
        mouse.set_button_left(false, now);

        assert!(mouse.left.pressed && mouse.left.released && !mouse.left.held);

        mouse.end_frame();
        assert!(!mouse.left.pressed && !mouse.left.released);
    }
}
