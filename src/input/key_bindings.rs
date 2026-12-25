use super::{Key, Modifiers};
use crate::text_edit::{CaretMovement, HorizontalDirection, LineMovement};

use CaretMovement::*;
use EditCommand::*;
use Key::Character;
use LineMovement as Line;
use Platform::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Platform {
    Windows,
    Linux,
    MacOs,
}

impl Platform {
    pub(crate) const CURRENT: Platform = if cfg!(target_os = "macos") {
        MacOs
    } else if cfg!(target_os = "windows") {
        Windows
    } else {
        Linux
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EditCommand {
    Move(CaretMovement),
    MoveBeside(HorizontalDirection),
    MoveByLines(LineMovement),
    Delete(CaretMovement),
    DeleteByLines(LineMovement),
    SelectAll,
    Cut,
    Copy,
    Paste,
    Undo,
    Redo,
}

impl EditCommand {
    pub(crate) fn changes_text(self) -> bool {
        matches!(
            self,
            Delete(_) | DeleteByLines(_) | Cut | Paste | Undo | Redo
        )
    }

    fn is_movement(self) -> bool {
        matches!(self, Move(_) | MoveByLines(_))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct KeyCommand {
    pub(crate) command: EditCommand,
    pub(crate) extend: bool,
}

type Binding = (&'static [Platform], Modifiers, Key, EditCommand);

const ALL: &[Platform] = &[Windows, Linux, MacOs];
const PC: &[Platform] = &[Windows, Linux];
const WINDOWS: &[Platform] = &[Windows];
const LINUX: &[Platform] = &[Linux];
const MAC: &[Platform] = &[MacOs];

const NONE: Modifiers = Modifiers {
    shift: false,
    control: false,
    alt: false,
    super_key: false,
};
const SHIFT: Modifiers = Modifiers {
    shift: true,
    ..NONE
};
const CONTROL: Modifiers = Modifiers {
    control: true,
    ..NONE
};
const CONTROL_SHIFT: Modifiers = Modifiers {
    shift: true,
    ..CONTROL
};
const OPTION: Modifiers = Modifiers { alt: true, ..NONE };
const COMMAND: Modifiers = Modifiers {
    super_key: true,
    ..NONE
};
const COMMAND_SHIFT: Modifiers = Modifiers {
    shift: true,
    ..COMMAND
};

const BINDINGS: &[Binding] = &[
    (ALL, NONE, Key::ArrowLeft, Move(PreviousCharacter)),
    (ALL, NONE, Key::ArrowRight, Move(NextCharacter)),
    (MAC, CONTROL, Character('b'), Move(PreviousCharacter)),
    (MAC, CONTROL, Character('f'), Move(NextCharacter)),
    (PC, CONTROL, Key::ArrowLeft, Move(PreviousWordStart)),
    (WINDOWS, CONTROL, Key::ArrowRight, Move(NextWordStart)),
    (LINUX, CONTROL, Key::ArrowRight, Move(NextWordEnd)),
    (MAC, OPTION, Key::ArrowLeft, Move(PreviousWordStart)),
    (MAC, OPTION, Key::ArrowRight, Move(NextWordEnd)),
    (PC, NONE, Key::Home, MoveByLines(Line::Start)),
    (PC, NONE, Key::End, MoveByLines(Line::End)),
    (MAC, COMMAND, Key::ArrowLeft, MoveByLines(Line::Start)),
    (MAC, COMMAND, Key::ArrowRight, MoveByLines(Line::End)),
    (MAC, CONTROL, Character('a'), MoveByLines(Line::Start)),
    (MAC, CONTROL, Character('e'), MoveByLines(Line::End)),
    (PC, CONTROL, Key::Home, Move(TextStart)),
    (PC, CONTROL, Key::End, Move(TextEnd)),
    (MAC, COMMAND, Key::ArrowUp, Move(TextStart)),
    (MAC, COMMAND, Key::ArrowDown, Move(TextEnd)),
    (ALL, NONE, Key::ArrowUp, MoveByLines(Line::Up)),
    (ALL, NONE, Key::ArrowDown, MoveByLines(Line::Down)),
    (MAC, CONTROL, Character('p'), MoveByLines(Line::Up)),
    (MAC, CONTROL, Character('n'), MoveByLines(Line::Down)),
    (MAC, OPTION, Key::ArrowUp, Move(ParagraphStart)),
    (MAC, OPTION, Key::ArrowDown, Move(ParagraphEnd)),
    (ALL, NONE, Key::PageUp, MoveByLines(Line::PageUp)),
    (ALL, NONE, Key::PageDown, MoveByLines(Line::PageDown)),
    (PC, CONTROL, Character('a'), SelectAll),
    (MAC, COMMAND, Character('a'), SelectAll),
    (ALL, NONE, Key::Backspace, Delete(PreviousCharacter)),
    (ALL, SHIFT, Key::Backspace, Delete(PreviousCharacter)),
    (ALL, NONE, Key::Delete, Delete(NextCharacter)),
    (MAC, CONTROL, Character('h'), Delete(PreviousCharacter)),
    (MAC, CONTROL, Character('d'), Delete(NextCharacter)),
    (PC, CONTROL, Key::Backspace, Delete(PreviousWordStart)),
    (WINDOWS, CONTROL, Key::Delete, Delete(NextWordStart)),
    (LINUX, CONTROL, Key::Delete, Delete(NextWordEnd)),
    (MAC, OPTION, Key::Backspace, Delete(PreviousWordStart)),
    (MAC, OPTION, Key::Delete, Delete(NextWordEnd)),
    (MAC, COMMAND, Key::Backspace, DeleteByLines(Line::Start)),
    (MAC, CONTROL, Character('k'), DeleteByLines(Line::End)),
    (PC, CONTROL, Character('x'), Cut),
    (PC, CONTROL, Character('c'), Copy),
    (PC, CONTROL, Character('v'), Paste),
    (PC, SHIFT, Key::Delete, Cut),
    (PC, CONTROL, Key::Insert, Copy),
    (PC, SHIFT, Key::Insert, Paste),
    (MAC, COMMAND, Character('x'), Cut),
    (MAC, COMMAND, Character('c'), Copy),
    (MAC, COMMAND, Character('v'), Paste),
    (PC, CONTROL, Character('z'), Undo),
    (PC, CONTROL_SHIFT, Character('z'), Redo),
    (PC, CONTROL, Character('y'), Redo),
    (MAC, COMMAND, Character('z'), Undo),
    (MAC, COMMAND_SHIFT, Character('z'), Redo),
];

#[cfg(test)]
pub(crate) fn keys_for(command: EditCommand) -> Vec<(Platform, Modifiers, Key)> {
    let bound = BINDINGS.iter().filter(|(.., bound)| *bound == command);
    bound
        .flat_map(|(platforms, modifiers, key, _)| {
            platforms
                .iter()
                .map(|platform| (*platform, *modifiers, *key))
        })
        .collect()
}

pub(crate) fn key_command(
    platform: Platform,
    modifiers: Modifiers,
    key: Key,
) -> Option<KeyCommand> {
    let without_shift = Modifiers {
        shift: false,
        ..modifiers
    };
    BINDINGS
        .iter()
        .find(|(platforms, required, bound, command)| {
            let held = if command.is_movement() {
                without_shift
            } else {
                modifiers
            };
            *bound == key && *required == held && platforms.contains(&platform)
        })
        .map(|(_, _, _, command)| KeyCommand {
            command: *command,
            extend: command.is_movement() && modifiers.shift,
        })
}

pub(crate) fn arrow_command(
    platform: Platform,
    modifiers: Modifiers,
    direction: HorizontalDirection,
    right_to_left: bool,
) -> Option<KeyCommand> {
    let key = if (direction == HorizontalDirection::Right) == right_to_left {
        Key::ArrowLeft
    } else {
        Key::ArrowRight
    };
    let found = key_command(platform, modifiers, key)?;
    let command = match found.command {
        Move(PreviousCharacter | NextCharacter) => MoveBeside(direction),
        command => command,
    };
    Some(KeyCommand { command, ..found })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::{Keyboard, KeyboardEvent};
    use winit::keyboard::{Key as WindowKey, KeyCode, PhysicalKey};

    fn command(platform: Platform, modifiers: Modifiers, key: Key) -> Option<EditCommand> {
        key_command(platform, modifiers, key).map(|found| found.command)
    }

    #[test]
    fn no_key_has_two_meanings_on_one_platform() {
        for platform in [Windows, Linux, MacOs] {
            let here = BINDINGS
                .iter()
                .filter(|(platforms, ..)| platforms.contains(&platform));
            for (_, modifiers, key, expected) in here {
                assert_eq!(command(platform, *modifiers, *key), Some(*expected));
            }
        }
    }

    #[test]
    fn the_same_keys_follow_each_platform() {
        let a = Character('a');
        for (modifiers, key, expected) in [
            (
                CONTROL,
                Key::ArrowRight,
                [Some(Move(NextWordStart)), Some(Move(NextWordEnd)), None],
            ),
            (
                OPTION,
                Key::ArrowRight,
                [None, None, Some(Move(NextWordEnd))],
            ),
            (
                CONTROL,
                a,
                [
                    Some(SelectAll),
                    Some(SelectAll),
                    Some(MoveByLines(Line::Start)),
                ],
            ),
            (COMMAND, a, [None, None, Some(SelectAll)]),
            (SHIFT, Key::Delete, [Some(Cut), Some(Cut), None]),
        ] {
            assert_eq!(
                [Windows, Linux, MacOs].map(|platform| command(platform, modifiers, key)),
                expected
            );
        }
    }

    #[test]
    fn shift_extends_movements_and_other_extra_modifiers_never_match() {
        let shifted = key_command(Platform::CURRENT, SHIFT, Key::ArrowLeft);
        assert_eq!(
            shifted,
            Some(KeyCommand {
                command: Move(PreviousCharacter),
                extend: true
            })
        );
        let plain = key_command(Linux, CONTROL, Key::ArrowLeft).unwrap();
        assert!(!plain.extend);
        let alt_graph = Modifiers {
            alt: true,
            ..CONTROL
        };
        assert_eq!(command(Windows, alt_graph, Character('a')), None);
        assert_eq!(command(Linux, CONTROL_SHIFT, Character('c')), None);
        assert_eq!(command(Linux, NONE, Character('a')), None);
    }

    #[test]
    fn a_shifted_letter_from_the_keyboard_finds_its_binding() {
        let mut keyboard = Keyboard::default();
        keyboard.set_modifiers(CONTROL_SHIFT);
        let code = PhysicalKey::Code(KeyCode::KeyZ);
        keyboard.press(code, &WindowKey::Character("Z".into()), None, false);
        let KeyboardEvent::Key(event) = &keyboard.events()[0] else {
            panic!("expected a key");
        };
        let found = key_command(Linux, event.modifiers, event.logical_key.unwrap());
        assert_eq!(found.map(|found| found.command), Some(Redo));
    }

    #[test]
    fn arrows_with_modifiers_are_mirrored_in_a_right_to_left_paragraph() {
        let left = HorizontalDirection::Left;
        let right = HorizontalDirection::Right;
        for (platform, modifiers, direction, right_to_left, expected) in [
            (Windows, CONTROL, left, false, Move(PreviousWordStart)),
            (Windows, CONTROL, left, true, Move(NextWordStart)),
            (Linux, CONTROL, left, true, Move(NextWordEnd)),
            (Linux, CONTROL, right, true, Move(PreviousWordStart)),
            (MacOs, COMMAND, left, true, MoveByLines(Line::End)),
            (MacOs, NONE, left, false, MoveBeside(left)),
            (MacOs, NONE, left, true, MoveBeside(left)),
        ] {
            let found = arrow_command(platform, modifiers, direction, right_to_left);
            assert_eq!(found.map(|found| found.command), Some(expected));
        }
        assert!(arrow_command(Linux, SHIFT, left, true).unwrap().extend);
    }
}
