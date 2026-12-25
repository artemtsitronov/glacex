use std::ops::Range;

use super::text_field::TextField;
use crate::advanced::derive_support::mark_changed;

pub struct TextInputState {
    field: TextField,
}

impl Default for TextInputState {
    fn default() -> TextInputState {
        TextInputState::new("")
    }
}

impl TextInputState {
    fn new(text: &str) -> TextInputState {
        TextInputState {
            field: TextField::new(text, true),
        }
    }

    pub fn text(&self) -> &str {
        self.field.text()
    }

    pub fn set_text(&mut self, text: impl Into<String>) {
        if self.field.set_text(&text.into()) {
            mark_changed();
        }
    }

    pub fn caret(&self) -> usize {
        self.field.caret()
    }

    pub fn set_caret(&mut self, caret: usize) {
        self.set_selection(caret..caret);
    }

    pub fn selection(&self) -> Range<usize> {
        self.field.selection()
    }

    pub fn set_selection(&mut self, selection: Range<usize>) {
        if self.field.select(selection) {
            mark_changed();
        }
    }

    pub fn changed(&self) -> bool {
        self.field.changed()
    }

    pub fn submitted(&self) -> bool {
        self.field.submitted()
    }

    pub fn cancelled(&self) -> bool {
        self.field.cancelled()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::advanced::take_pending_change;

    #[test]
    fn setters_snap_to_characters_and_never_count_as_a_user_change() {
        let _ = take_pending_change();
        let mut state = TextInputState::new("ab");
        state.set_text("a\u{1f44d}\u{1f3fd}\nb");
        assert_eq!((state.text(), state.caret()), ("a\u{1f44d}\u{1f3fd} b", 11));
        assert!(take_pending_change());

        state.set_caret(4);
        assert_eq!(state.caret(), 1);
        state.set_selection(4..usize::MAX);
        assert_eq!((state.selection(), state.caret()), (1..11, 11));
        let _ = take_pending_change();

        state.set_text("a\u{1f44d}\u{1f3fd} b");
        state.set_selection(1..11);
        assert_eq!(state.selection(), 1..11);
        assert!(!take_pending_change());
        assert!(!state.changed() && !state.submitted() && !state.cancelled());
    }
}
