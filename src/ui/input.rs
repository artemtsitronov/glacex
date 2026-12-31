use super::Ui;
use crate::input::{Key, Modifiers};

impl Ui {
    pub fn key_pressed(&self, key: Key) -> bool {
        self.input.pressed.contains(&key)
    }

    pub fn key_released(&self, key: Key) -> bool {
        self.input.released.contains(&key)
    }

    pub fn key_down(&self, key: Key) -> bool {
        self.input.held.contains(&key)
    }

    pub fn modifiers(&self) -> Modifiers {
        self.input.modifiers
    }
}
