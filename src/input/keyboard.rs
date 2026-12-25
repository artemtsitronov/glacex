use std::ops::Range;

use super::key_bindings::Platform;
use winit::event::Ime;
use winit::keyboard::{Key as WindowKey, KeyCode, ModifiersState, NamedKey, PhysicalKey};

const FUNCTION_KEYS: [NamedKey; 35] = [
    NamedKey::F1,
    NamedKey::F2,
    NamedKey::F3,
    NamedKey::F4,
    NamedKey::F5,
    NamedKey::F6,
    NamedKey::F7,
    NamedKey::F8,
    NamedKey::F9,
    NamedKey::F10,
    NamedKey::F11,
    NamedKey::F12,
    NamedKey::F13,
    NamedKey::F14,
    NamedKey::F15,
    NamedKey::F16,
    NamedKey::F17,
    NamedKey::F18,
    NamedKey::F19,
    NamedKey::F20,
    NamedKey::F21,
    NamedKey::F22,
    NamedKey::F23,
    NamedKey::F24,
    NamedKey::F25,
    NamedKey::F26,
    NamedKey::F27,
    NamedKey::F28,
    NamedKey::F29,
    NamedKey::F30,
    NamedKey::F31,
    NamedKey::F32,
    NamedKey::F33,
    NamedKey::F34,
    NamedKey::F35,
];

#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Character(char),
    Enter,
    Tab,
    Space,
    Escape,
    Backspace,
    Delete,
    Insert,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    Home,
    End,
    PageUp,
    PageDown,
    Function(u8),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub(super) shift: bool,
    pub(super) control: bool,
    pub(super) alt: bool,
    pub(super) super_key: bool,
}

impl Modifiers {
    pub(crate) fn from_window(state: ModifiersState) -> Modifiers {
        Modifiers {
            shift: state.shift_key(),
            control: state.control_key(),
            alt: state.alt_key(),
            super_key: state.super_key(),
        }
    }

    pub fn shift(&self) -> bool {
        self.shift
    }

    pub fn control(&self) -> bool {
        self.control
    }

    pub fn alt(&self) -> bool {
        self.alt
    }

    pub fn super_key(&self) -> bool {
        self.super_key
    }

    pub fn command(&self) -> bool {
        if cfg!(target_os = "macos") {
            self.super_key
        } else {
            self.control
        }
    }

    pub(crate) fn only_shift_or_none(&self) -> bool {
        !self.control && !self.alt && !self.super_key
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeyState {
    Pressed,
    Released,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct KeyEvent {
    pub(crate) physical_key: PhysicalKey,
    pub(crate) logical_key: Option<Key>,
    pub(crate) text: Option<String>,
    pub(crate) state: KeyState,
    pub(crate) repeat: bool,
    pub(crate) modifiers: Modifiers,
}

impl KeyEvent {
    pub(super) fn to_press(&self) -> KeyPress {
        let text = self.text.as_ref().filter(|text| {
            types_text(self.modifiers, Platform::CURRENT) && !text.contains(char::is_control)
        });
        KeyPress {
            key: self.logical_key,
            text: text.cloned(),
            modifiers: self.modifiers,
            repeat: self.repeat,
        }
    }
}

fn types_text(modifiers: Modifiers, platform: Platform) -> bool {
    let allowed = match (modifiers.control, modifiers.alt) {
        (false, false) => true,
        (false, true) => platform == Platform::MacOs,
        (true, true) => platform == Platform::Windows,
        (true, false) => false,
    };
    allowed && !modifiers.super_key
}

#[derive(Clone, Debug, PartialEq)]
pub struct KeyPress {
    key: Option<Key>,
    text: Option<String>,
    modifiers: Modifiers,
    repeat: bool,
}

impl KeyPress {
    #[cfg(test)]
    pub(crate) fn new(key: Key, text: Option<String>, modifiers: Modifiers) -> KeyPress {
        KeyPress {
            key: Some(key),
            text,
            modifiers,
            repeat: false,
        }
    }

    #[cfg(test)]
    pub(crate) fn repeated(self) -> KeyPress {
        KeyPress {
            repeat: true,
            ..self
        }
    }

    pub fn key(&self) -> Option<Key> {
        self.key
    }

    pub fn text(&self) -> Option<&str> {
        self.text.as_deref()
    }

    pub fn modifiers(&self) -> Modifiers {
        self.modifiers
    }

    pub fn repeat(&self) -> bool {
        self.repeat
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum InputMethodEvent {
    Enabled,
    Preedit(String),
    PreeditRange(Option<Range<usize>>),
    Commit(String),
    Disabled,
    WindowDeactivated,
}

impl InputMethodEvent {
    pub(crate) fn from_window(event: Ime) -> Vec<InputMethodEvent> {
        match event {
            Ime::Enabled => vec![InputMethodEvent::Enabled],
            Ime::Preedit(text, range) => vec![
                InputMethodEvent::Preedit(text),
                InputMethodEvent::PreeditRange(range.map(|(start, end)| start..end)),
            ],
            Ime::Commit(text) => vec![InputMethodEvent::Commit(text)],
            Ime::Disabled => vec![InputMethodEvent::Disabled],
        }
    }
}

pub(crate) enum TypedEvent<'a> {
    Keyboard(&'a KeyboardEvent),
    InputMethod(&'a InputMethodEvent),
}

struct QueuedInputMethodEvent {
    event: InputMethodEvent,
    keyboard_events_before: usize,
    mouse_events_before: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum KeyboardEvent {
    Key(KeyEvent),
    Cancelled,
}

#[derive(Default)]
pub(crate) struct Keyboard {
    modifiers: Modifiers,
    held: Vec<(PhysicalKey, Option<Key>)>,
    events: Vec<KeyboardEvent>,
    mouse_events: usize,
    mouse_events_before: Vec<usize>,
    input_method: Vec<QueuedInputMethodEvent>,
}

impl Keyboard {
    pub(crate) fn set_mouse_events(&mut self, count: usize) {
        self.mouse_events = count;
    }

    fn push(&mut self, event: KeyboardEvent) {
        self.events.push(event);
        self.mouse_events_before.push(self.mouse_events);
    }

    pub(crate) fn push_input_method(&mut self, event: InputMethodEvent) {
        self.input_method.push(QueuedInputMethodEvent {
            event,
            keyboard_events_before: self.events.len(),
            mouse_events_before: self.mouse_events,
        });
    }

    pub(crate) fn has_events(&self) -> bool {
        !self.events().is_empty() || !self.input_method.is_empty()
    }

    pub(crate) fn events_in_order(&self) -> Vec<(usize, TypedEvent<'_>)> {
        let mut composed = self.input_method.iter().peekable();
        let mut ordered = Vec::new();
        for index in 0..=self.events.len() {
            while let Some(queued) =
                composed.next_if(|queued| queued.keyboard_events_before <= index)
            {
                let event = TypedEvent::InputMethod(&queued.event);
                ordered.push((queued.mouse_events_before, event));
            }
            if let Some(event) = self.events.get(index) {
                let before = self.mouse_events_before[index];
                ordered.push((before, TypedEvent::Keyboard(event)));
            }
        }
        ordered
    }

    pub(crate) fn set_modifiers(&mut self, modifiers: Modifiers) {
        self.modifiers = modifiers;
    }

    pub(crate) fn modifiers(&self) -> Modifiers {
        self.modifiers
    }

    pub(crate) fn press(
        &mut self,
        physical_key: PhysicalKey,
        window_key: &WindowKey,
        text: Option<&str>,
        repeat: bool,
    ) {
        let logical_key = logical_key(window_key, physical_key, self.modifiers);
        self.held.retain(|(held, _)| *held != physical_key);
        self.held.push((physical_key, logical_key));
        self.push(KeyboardEvent::Key(KeyEvent {
            physical_key,
            logical_key,
            text: text.map(str::to_owned),
            state: KeyState::Pressed,
            repeat,
            modifiers: self.modifiers,
        }));
    }

    pub(crate) fn release(&mut self, physical_key: PhysicalKey) {
        let Some(index) = self.held.iter().position(|(held, _)| *held == physical_key) else {
            return;
        };
        let (_, logical_key) = self.held.remove(index);
        self.push(KeyboardEvent::Key(KeyEvent {
            physical_key,
            logical_key,
            text: None,
            state: KeyState::Released,
            repeat: false,
            modifiers: self.modifiers,
        }));
    }

    pub(crate) fn cancel(&mut self) {
        self.modifiers = Modifiers::default();
        if !self.held.is_empty() {
            self.held.clear();
            self.push(KeyboardEvent::Cancelled);
        }
    }

    pub(crate) fn events(&self) -> &[KeyboardEvent] {
        &self.events
    }

    pub(crate) fn held_keys(&self) -> impl Iterator<Item = Key> + '_ {
        self.held.iter().filter_map(|(_, key)| *key)
    }

    pub(crate) fn end_frame(&mut self) {
        self.events.clear();
        self.mouse_events_before.clear();
        self.input_method.clear();
        self.mouse_events = 0;
    }
}

fn logical_key(
    window_key: &WindowKey,
    physical_key: PhysicalKey,
    modifiers: Modifiers,
) -> Option<Key> {
    match window_key {
        WindowKey::Named(named) => named_key(*named),
        WindowKey::Character(text) => {
            let character = single(text.chars())?;
            let is_shortcut = (modifiers.control || modifiers.super_key) && !modifiers.alt;
            let character = if is_shortcut && !character.is_ascii() {
                latin_letter(physical_key).unwrap_or(character)
            } else {
                character
            };
            if character == ' ' {
                return Some(Key::Space);
            }
            Some(Key::Character(
                single(character.to_lowercase()).unwrap_or(character),
            ))
        }
        WindowKey::Unidentified(_) | WindowKey::Dead(_) => None,
    }
}

fn single(mut characters: impl Iterator<Item = char>) -> Option<char> {
    let first = characters.next()?;
    characters.next().is_none().then_some(first)
}

fn named_key(named: NamedKey) -> Option<Key> {
    Some(match named {
        NamedKey::Enter => Key::Enter,
        NamedKey::Tab => Key::Tab,
        NamedKey::Space => Key::Space,
        NamedKey::Escape => Key::Escape,
        NamedKey::Backspace => Key::Backspace,
        NamedKey::Delete => Key::Delete,
        NamedKey::Insert => Key::Insert,
        NamedKey::ArrowUp => Key::ArrowUp,
        NamedKey::ArrowDown => Key::ArrowDown,
        NamedKey::ArrowLeft => Key::ArrowLeft,
        NamedKey::ArrowRight => Key::ArrowRight,
        NamedKey::Home => Key::Home,
        NamedKey::End => Key::End,
        NamedKey::PageUp => Key::PageUp,
        NamedKey::PageDown => Key::PageDown,
        other => {
            let index = FUNCTION_KEYS.iter().position(|key| *key == other)?;
            Key::Function(index as u8 + 1)
        }
    })
}

fn latin_letter(physical_key: PhysicalKey) -> Option<char> {
    let PhysicalKey::Code(code) = physical_key else {
        return None;
    };
    Some(match code {
        KeyCode::KeyA => 'a',
        KeyCode::KeyB => 'b',
        KeyCode::KeyC => 'c',
        KeyCode::KeyD => 'd',
        KeyCode::KeyE => 'e',
        KeyCode::KeyF => 'f',
        KeyCode::KeyG => 'g',
        KeyCode::KeyH => 'h',
        KeyCode::KeyI => 'i',
        KeyCode::KeyJ => 'j',
        KeyCode::KeyK => 'k',
        KeyCode::KeyL => 'l',
        KeyCode::KeyM => 'm',
        KeyCode::KeyN => 'n',
        KeyCode::KeyO => 'o',
        KeyCode::KeyP => 'p',
        KeyCode::KeyQ => 'q',
        KeyCode::KeyR => 'r',
        KeyCode::KeyS => 's',
        KeyCode::KeyT => 't',
        KeyCode::KeyU => 'u',
        KeyCode::KeyV => 'v',
        KeyCode::KeyW => 'w',
        KeyCode::KeyX => 'x',
        KeyCode::KeyY => 'y',
        KeyCode::KeyZ => 'z',
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(character: &str, code: KeyCode, modifiers: Modifiers) -> Option<Key> {
        logical_key(
            &WindowKey::Character(character.into()),
            PhysicalKey::Code(code),
            modifiers,
        )
    }

    #[test]
    fn a_shortcut_on_a_non_latin_layout_uses_the_latin_letter_of_that_position() {
        let none = Modifiers::default();
        let control = Modifiers {
            control: true,
            ..none
        };
        let alt_graph = Modifiers {
            alt: true,
            ..control
        };
        assert_eq!(typed("ы", KeyCode::KeyS, none), Some(Key::Character('ы')));
        assert_eq!(
            typed("ы", KeyCode::KeyS, control),
            Some(Key::Character('s'))
        );
        assert_eq!(
            typed("a", KeyCode::KeyQ, control),
            Some(Key::Character('a'))
        );
        assert_eq!(
            typed("ó", KeyCode::KeyO, alt_graph),
            Some(Key::Character('ó'))
        );
    }

    #[test]
    fn characters_are_lowercase_and_space_is_never_a_character() {
        let none = Modifiers::default();
        assert_eq!(typed("S", KeyCode::KeyS, none), Some(Key::Character('s')));
        assert_eq!(typed(" ", KeyCode::Space, none), Some(Key::Space));
        assert_eq!(named_key(NamedKey::Space), Some(Key::Space));
    }

    #[test]
    fn a_key_released_under_another_modifier_is_no_longer_held() {
        let mut keyboard = Keyboard::default();
        let code = PhysicalKey::Code(KeyCode::Digit1);
        keyboard.press(code, &WindowKey::Character("1".into()), None, false);
        assert_eq!(
            keyboard.held_keys().collect::<Vec<_>>(),
            [Key::Character('1')]
        );
        keyboard.set_modifiers(Modifiers {
            shift: true,
            ..Modifiers::default()
        });
        keyboard.release(code);
        assert_eq!(keyboard.held_keys().count(), 0);
    }

    #[test]
    fn a_release_that_arrives_after_a_cancel_is_ignored() {
        let mut keyboard = Keyboard::default();
        let code = PhysicalKey::Code(KeyCode::Space);
        keyboard.press(code, &WindowKey::Named(NamedKey::Space), None, false);
        keyboard.cancel();
        keyboard.end_frame();
        keyboard.release(code);
        assert!(keyboard.events().is_empty());
    }

    #[test]
    fn a_shortcut_or_a_control_character_is_not_typed_text() {
        let modifiers = |control, alt, super_key| Modifiers {
            control,
            alt,
            super_key,
            shift: false,
        };
        for (modifiers, windows, linux, mac) in [
            (modifiers(false, false, false), true, true, true),
            (modifiers(true, false, false), false, false, false),
            (modifiers(false, true, false), false, false, true),
            (modifiers(true, true, false), true, false, false),
            (modifiers(false, false, true), false, false, false),
        ] {
            assert_eq!(types_text(modifiers, Platform::Windows), windows);
            assert_eq!(types_text(modifiers, Platform::Linux), linux);
            assert_eq!(types_text(modifiers, Platform::MacOs), mac);
        }

        let mut keyboard = Keyboard::default();
        for (named, code, text) in [
            (NamedKey::Enter, KeyCode::Enter, "\r"),
            (NamedKey::Space, KeyCode::Space, " "),
        ] {
            let code = PhysicalKey::Code(code);
            keyboard.press(code, &WindowKey::Named(named), Some(text), false);
        }
        let texts: Vec<Option<String>> = keyboard
            .events()
            .iter()
            .map(|event| match event {
                KeyboardEvent::Key(event) => event.to_press().text,
                KeyboardEvent::Cancelled => None,
            })
            .collect();
        assert_eq!(texts, [None, Some(" ".to_string())]);
    }
}
