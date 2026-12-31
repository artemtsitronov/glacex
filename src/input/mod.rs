mod focus;
mod hit_map;
mod interaction;
mod key_bindings;
mod keyboard;
mod mouse;

#[cfg(feature = "accessibility")]
pub(crate) use focus::TextRequest;
pub(crate) use focus::{
    Activation, CompositionEvent, FieldEvent, FieldInput, Focus, FocusFrame, FocusRequest, Movement,
};
pub(crate) use hit_map::{HitEntry, HitMap, ScrollRoom, ScrollTargets, Target};
pub use interaction::Interaction;
pub(crate) use interaction::Pointer;
#[cfg(test)]
pub(crate) use key_bindings::keys_for;
pub(crate) use key_bindings::{EditCommand, KeyCommand, Platform, arrow_command, key_command};
pub(crate) use keyboard::{InputMethodEvent, Keyboard, KeyboardEvent, TypedEvent};
pub use keyboard::{Key, KeyPress, Modifiers};
pub(crate) use mouse::{Mouse, MouseButton, MouseEvent};

use crate::id::Id;

#[derive(Default)]
pub(crate) struct InputSnapshot {
    pub(crate) focused: Option<Id>,
    pub(crate) modifiers: Modifiers,
    pub(crate) pressed: Vec<Key>,
    pub(crate) released: Vec<Key>,
    pub(crate) held: Vec<Key>,
}
