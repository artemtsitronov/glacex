use std::time::Instant;

use glyphon::FontSystem;

use crate::advanced::KeyPress;
use crate::clipboard::Clipboard;
use crate::input::{EditCommand, Key, KeyCommand, Platform, arrow_command, key_command};
use crate::render::TextLayout;
use crate::text::TextStyle;
use crate::text_edit::{HorizontalDirection, LineMovement, TextEdit, TextLines};

pub(crate) struct EditContext<'a> {
    pub(crate) platform: Platform,
    pub(crate) font_system: &'a mut FontSystem,
    pub(crate) clipboard: &'a mut dyn Clipboard,
}

pub(crate) struct TextField {
    edit: TextEdit,
    layout: TextLayout,
    changed: bool,
    submitted: bool,
    cancelled: bool,
}

impl Default for TextField {
    fn default() -> TextField {
        TextField {
            edit: TextEdit::default(),
            layout: TextLayout::new(&TextStyle::new()),
            changed: false,
            submitted: false,
            cancelled: false,
        }
    }
}

impl TextField {
    pub(crate) fn changed(&self) -> bool {
        self.changed
    }

    pub(crate) fn submitted(&self) -> bool {
        self.submitted
    }

    pub(crate) fn cancelled(&self) -> bool {
        self.cancelled
    }

    pub(crate) fn cancel(&mut self) {
        self.cancelled = true;
    }

    pub(crate) fn clear_events(&mut self) {
        self.changed = false;
        self.submitted = false;
        self.cancelled = false;
    }

    pub(crate) fn set_time(&mut self, now: Instant) {
        self.edit.set_time(now);
    }

    pub(crate) fn press(&mut self, press: &KeyPress, context: &mut EditContext<'_>) {
        let revision = self.edit.revision();
        if let Some(key) = press.key()
            && let Some(command) = self.command(key, press, context)
        {
            self.run(command, context);
        } else if is_plain_enter(press) {
            if !self.edit.is_single_line() {
                self.edit.type_text("\n");
            } else if !press.repeat() {
                self.submitted = true;
            }
        } else if let Some(text) = press.text() {
            self.edit.type_text(text);
        }
        self.changed |= self.edit.revision() != revision;
    }

    fn command(
        &mut self,
        key: Key,
        press: &KeyPress,
        context: &mut EditContext<'_>,
    ) -> Option<KeyCommand> {
        let direction = match key {
            Key::ArrowLeft => HorizontalDirection::Left,
            Key::ArrowRight => HorizontalDirection::Right,
            _ => return key_command(context.platform, press.modifiers(), key),
        };
        self.layout.refresh(context.font_system, self.edit.text());
        let line = self.edit.line(&self.layout);
        let right_to_left = self.layout.is_right_to_left(line);
        arrow_command(
            context.platform,
            press.modifiers(),
            direction,
            right_to_left,
        )
    }

    fn run(&mut self, KeyCommand { command, extend }: KeyCommand, context: &mut EditContext<'_>) {
        let edit = &mut self.edit;
        match command {
            EditCommand::Move(movement) => edit.move_caret(movement, extend),
            EditCommand::MoveBeside(direction) => {
                self.layout.refresh(context.font_system, edit.text());
                edit.move_beside(direction, extend, &self.layout);
            }
            EditCommand::MoveByLines(movement) => {
                self.layout.refresh(context.font_system, edit.text());
                edit.move_by_lines(movement, extend, &self.layout);
            }
            EditCommand::Delete(movement) => edit.delete(movement),
            EditCommand::DeleteByLines(movement) => {
                self.layout.refresh(context.font_system, edit.text());
                edit.delete_by_lines(movement, &self.layout);
            }
            EditCommand::SelectAll => edit.select_all(),
            EditCommand::Cut => {
                if let Some(text) = edit.cut() {
                    context.clipboard.write(&text);
                }
            }
            EditCommand::Copy => {
                if let Some(text) = edit.copy() {
                    context.clipboard.write(&text);
                }
            }
            EditCommand::Paste => {
                if let Some(text) = context.clipboard.read() {
                    edit.insert(&text);
                }
            }
            EditCommand::Undo => {
                edit.undo();
            }
            EditCommand::Redo => {
                edit.redo();
            }
        }
    }
}

fn is_plain_enter(press: &KeyPress) -> bool {
    press.key() == Some(Key::Enter) && press.modifiers().only_shift_or_none()
}

pub(crate) fn takes(press: &KeyPress, platform: Platform, single_line: bool) -> bool {
    let command = press
        .key()
        .and_then(|key| key_command(platform, press.modifiers(), key));
    match command.map(|found| found.command) {
        Some(EditCommand::MoveByLines(movement)) if single_line => {
            matches!(movement, LineMovement::Start | LineMovement::End)
        }
        Some(_) => true,
        None => is_plain_enter(press) || press.text().is_some(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Modifiers;
    use crate::test_util::FakeText;
    use crate::text::TextMeasurer;
    use winit::keyboard::ModifiersState;

    fn typed(letter: char) -> KeyPress {
        let key = match letter {
            ' ' => Key::Space,
            letter => Key::Character(letter),
        };
        KeyPress::new(key, Some(letter.to_string()), Modifiers::default())
    }

    fn pressed(key: Key, modifiers: ModifiersState) -> KeyPress {
        KeyPress::new(key, None, Modifiers::from_window(modifiers))
    }

    fn press_all(field: &mut TextField, clipboard: &mut dyn Clipboard, presses: &[KeyPress]) {
        let mut text = FakeText::new();
        for press in presses {
            let mut context = EditContext {
                platform: Platform::Linux,
                font_system: text.font_system(),
                clipboard,
            };
            field.press(press, &mut context);
        }
    }

    fn field(text: &str, single_line: bool) -> TextField {
        let mut field = TextField::default();
        field.edit.set_single_line(single_line);
        field.edit.set_text(text);
        field
    }

    #[test]
    fn keys_edit_the_text_and_only_edits_count_as_a_change() {
        let mut clipboard: Box<dyn Clipboard> = Box::default();
        let mut field = field("one", true);
        assert!(!field.changed());
        for (presses, text, caret, changed) in [
            (vec![typed(' '), typed('2')], "one 2", 5, true),
            (
                vec![
                    pressed(Key::ArrowLeft, ModifiersState::CONTROL),
                    pressed(Key::Home, ModifiersState::SHIFT),
                    pressed(Key::Character('c'), ModifiersState::CONTROL),
                ],
                "one 2",
                0,
                false,
            ),
            (
                vec![
                    pressed(Key::End, ModifiersState::empty()),
                    pressed(Key::Character('v'), ModifiersState::CONTROL),
                ],
                "one 2one ",
                9,
                true,
            ),
            (
                vec![pressed(Key::Character('z'), ModifiersState::CONTROL)],
                "one 2",
                5,
                true,
            ),
            (
                vec![
                    pressed(Key::Character('a'), ModifiersState::CONTROL),
                    pressed(Key::Character('x'), ModifiersState::CONTROL),
                ],
                "",
                0,
                true,
            ),
            (
                vec![pressed(Key::Backspace, ModifiersState::empty())],
                "",
                0,
                false,
            ),
        ] {
            field.clear_events();
            press_all(&mut field, clipboard.as_mut(), &presses);
            assert_eq!((field.edit.text(), field.edit.caret()), (text, caret));
            assert_eq!(field.changed(), changed);
        }
        assert_eq!(clipboard.read().as_deref(), Some("one 2"));
    }

    #[test]
    fn enter_submits_a_single_line_once_and_breaks_a_line_in_several() {
        let enter = pressed(Key::Enter, ModifiersState::empty());
        let mut clipboard: Box<dyn Clipboard> = Box::default();
        let mut input = field("a", true);
        press_all(&mut input, clipboard.as_mut(), std::slice::from_ref(&enter));
        assert!(input.submitted() && !input.changed());
        input.clear_events();
        let repeated = enter.clone().repeated();
        press_all(&mut input, clipboard.as_mut(), &[repeated]);
        assert!(!input.submitted());

        let mut area = field("ab", false);
        let up = pressed(Key::ArrowUp, ModifiersState::empty());
        press_all(
            &mut area,
            clipboard.as_mut(),
            &[enter, typed('c'), up, typed('d')],
        );
        assert_eq!(area.edit.text(), "adb\nc");
        assert!(area.changed() && !area.submitted());
    }

    #[test]
    fn left_moves_forward_and_control_left_jumps_a_word_in_right_to_left_text() {
        let mut clipboard: Box<dyn Clipboard> = Box::default();
        let mut field = field("\u{5d0}\u{5d1} \u{5d2}\u{5d3}", true);
        field.edit.select(0, 0);
        for (modifiers, caret) in [(ModifiersState::empty(), 2), (ModifiersState::CONTROL, 4)] {
            let left = pressed(Key::ArrowLeft, modifiers);
            press_all(&mut field, clipboard.as_mut(), &[left]);
            assert_eq!(field.edit.caret(), caret);
        }
    }

    #[test]
    fn a_field_leaves_keys_it_has_no_use_for() {
        let none = ModifiersState::empty();
        let control = ModifiersState::CONTROL;
        for (press, in_input, in_area) in [
            (typed('a'), true, true),
            (typed(' '), true, true),
            (pressed(Key::Enter, none), true, true),
            (pressed(Key::Enter, control), false, false),
            (pressed(Key::Character('z'), control), true, true),
            (pressed(Key::Character('s'), control), false, false),
            (pressed(Key::Escape, none), false, false),
            (pressed(Key::Tab, none), false, false),
            (pressed(Key::Home, none), true, true),
            (pressed(Key::ArrowDown, none), false, true),
            (pressed(Key::PageUp, none), false, true),
        ] {
            assert_eq!(takes(&press, Platform::Linux, true), in_input, "{press:?}");
            assert_eq!(takes(&press, Platform::Linux, false), in_area, "{press:?}");
        }
    }
}
