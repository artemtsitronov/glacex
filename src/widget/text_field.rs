use glyphon::FontSystem;

use crate::advanced::KeyPress;
use crate::clipboard::Clipboard;
use crate::input::{EditCommand, Key, KeyCommand, Platform, arrow_command, key_command};
use crate::render::TextLayout;
use crate::text::TextStyle;
use crate::text_edit::{HorizontalDirection, TextEdit, TextLines};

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
}

impl Default for TextField {
    fn default() -> TextField {
        TextField {
            edit: TextEdit::default(),
            layout: TextLayout::new(&TextStyle::new()),
            changed: false,
            submitted: false,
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

    pub(crate) fn clear_events(&mut self) {
        self.changed = false;
        self.submitted = false;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Modifiers;
    use crate::test_util::FakeText;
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
}
