use std::ops::Range;

use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CaretMovement {
    PreviousCharacter,
    NextCharacter,
    PreviousWordStart,
    NextWordStart,
    NextWordEnd,
    ParagraphStart,
    ParagraphEnd,
    TextStart,
    TextEnd,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct TextEdit {
    text: String,
    caret: usize,
    anchor: usize,
    masked: bool,
}

impl TextEdit {
    pub(crate) fn new(text: &str) -> TextEdit {
        let mut edit = TextEdit::default();
        edit.set_text(text);
        edit
    }

    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    pub(crate) fn set_text(&mut self, text: &str) {
        self.text = text.replace("\r\n", "\n").replace('\r', "\n");
        self.select(self.text.len(), self.text.len());
    }

    pub(crate) fn set_masked(&mut self, masked: bool) {
        self.masked = masked;
    }

    pub(crate) fn caret(&self) -> usize {
        self.caret
    }

    pub(crate) fn anchor(&self) -> usize {
        self.anchor
    }

    pub(crate) fn selection(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }

    pub(crate) fn selected_text(&self) -> &str {
        &self.text[self.selection()]
    }

    pub(crate) fn select(&mut self, anchor: usize, caret: usize) {
        self.anchor = grapheme_boundary(&self.text, anchor);
        self.caret = grapheme_boundary(&self.text, caret);
    }

    pub(crate) fn select_all(&mut self) {
        self.select(0, self.text.len());
    }

    pub(crate) fn move_caret(&mut self, movement: CaretMovement, extend: bool) {
        let selection = self.selection();
        let collapses = !extend && !selection.is_empty();
        let position = self.caret;
        let text = self.text.as_str();
        let target = match movement {
            CaretMovement::PreviousCharacter if collapses => selection.start,
            CaretMovement::NextCharacter if collapses => selection.end,
            CaretMovement::PreviousCharacter => previous_grapheme(text, position),
            CaretMovement::NextCharacter => next_grapheme(text, position),
            CaretMovement::PreviousWordStart if self.masked => 0,
            CaretMovement::NextWordStart | CaretMovement::NextWordEnd if self.masked => text.len(),
            CaretMovement::PreviousWordStart => previous_word_start(text, position),
            CaretMovement::NextWordStart => next_word_start(text, position),
            CaretMovement::NextWordEnd => next_word_end(text, position),
            CaretMovement::ParagraphStart => paragraph_start(text, position),
            CaretMovement::ParagraphEnd => paragraph_end(text, position),
            CaretMovement::TextStart => 0,
            CaretMovement::TextEnd => text.len(),
        };
        self.select(if extend { self.anchor } else { target }, target);
    }
}

fn grapheme_boundary(text: &str, position: usize) -> usize {
    let position = (0..=position.min(text.len()))
        .rev()
        .find(|index| text.is_char_boundary(*index))
        .unwrap_or(0);
    let mut cursor = GraphemeCursor::new(position, text.len(), true);
    if cursor.is_boundary(text, 0) == Ok(true) {
        position
    } else {
        previous_grapheme(text, position)
    }
}

fn previous_grapheme(text: &str, position: usize) -> usize {
    GraphemeCursor::new(position, text.len(), true)
        .prev_boundary(text, 0)
        .ok()
        .flatten()
        .unwrap_or(0)
}

fn next_grapheme(text: &str, position: usize) -> usize {
    GraphemeCursor::new(position, text.len(), true)
        .next_boundary(text, 0)
        .ok()
        .flatten()
        .unwrap_or(text.len())
}

fn is_word(segment: &str) -> bool {
    segment
        .chars()
        .any(|character| character.is_alphanumeric() || character == '_')
}

fn previous_word_start(text: &str, position: usize) -> usize {
    text[..position]
        .split_word_bound_indices()
        .rev()
        .find(|(_, segment)| is_word(segment))
        .map_or(0, |(start, _)| start)
}

fn words_from(text: &str, position: usize) -> impl Iterator<Item = Range<usize>> {
    let start = text[..position].rfind('\n').map_or(0, |index| index + 1);
    text[start..]
        .split_word_bound_indices()
        .filter(|(_, segment)| is_word(segment))
        .map(move |(offset, segment)| start + offset..start + offset + segment.len())
}

fn next_word_start(text: &str, position: usize) -> usize {
    words_from(text, position)
        .find(|word| word.start > position)
        .map_or(text.len(), |word| word.start)
}

fn next_word_end(text: &str, position: usize) -> usize {
    words_from(text, position)
        .find(|word| word.end > position)
        .map_or(text.len(), |word| word.end)
}

fn paragraph_start(text: &str, position: usize) -> usize {
    let before = &text[..position];
    let before = before.strip_suffix('\n').unwrap_or(before);
    before.rfind('\n').map_or(0, |index| index + 1)
}

fn paragraph_end(text: &str, position: usize) -> usize {
    let after = &text[position..];
    let skipped = usize::from(after.starts_with('\n'));
    after[skipped..]
        .find('\n')
        .map_or(text.len(), |index| position + skipped + index)
}

#[cfg(test)]
mod tests {
    use super::CaretMovement::*;
    use super::*;

    fn stops(text: &str, start: usize, movement: CaretMovement) -> Vec<usize> {
        let mut edit = TextEdit::new(text);
        edit.select(start, start);
        let mut stops = Vec::new();
        loop {
            let before = edit.caret();
            edit.move_caret(movement, false);
            if edit.caret() == before {
                return stops;
            }
            stops.push(edit.caret());
        }
    }

    #[test]
    fn characters_are_whole_graphemes() {
        let combining = "e\u{301}x";
        let family = "👨‍👩‍👧x";
        let flags = "🇩🇪🇫🇷";
        let hangul = "\u{1112}\u{1161}\u{11ab}글";
        for (text, expected) in [
            (combining, vec![3, 4]),
            (family, vec![18, 19]),
            (flags, vec![8, 16]),
            (hangul, vec![9, 12]),
        ] {
            assert_eq!(stops(text, 0, NextCharacter), expected);
            let mut back = expected;
            back.pop();
            back.reverse();
            back.push(0);
            assert_eq!(stops(text, text.len(), PreviousCharacter), back);
        }
    }

    #[test]
    fn positions_inside_a_grapheme_snap_back_to_its_start() {
        let mut edit = TextEdit::new("a👨‍👩‍👧b🇩🇪🇫🇷");
        for (position, expected) in [(3, 1), (8, 1), (19, 19), (24, 20), (28, 28), (33, 28)] {
            edit.select(position, position);
            assert_eq!(edit.caret(), expected);
        }
        edit.select(5, 900);
        assert_eq!(edit.selection(), 1..36);
    }

    #[test]
    fn windows_and_old_mac_line_breaks_become_one_character() {
        let edit = TextEdit::new("a\r\nb\rc");
        assert_eq!(edit.text(), "a\nb\nc");
        assert_eq!(stops(edit.text(), 0, NextCharacter), [1, 2, 3, 4, 5]);
    }

    #[test]
    fn words_keep_underscores_and_apostrophes_and_skip_punctuation() {
        let text = "foo_bar, can't -- 1.5\nend.";
        assert_eq!(stops(text, 0, NextWordEnd), [7, 14, 21, 25, 26]);
        assert_eq!(stops(text, 0, NextWordStart), [9, 18, 22, 26]);
        assert_eq!(stops(text, text.len(), PreviousWordStart), [22, 18, 9, 0]);
        let inside = text.find("'t").unwrap();
        assert_eq!(stops(text, inside, NextWordEnd)[0], 14);
        assert_eq!(stops(text, inside, NextWordStart)[0], 18);
        assert_eq!(stops(text, inside, PreviousWordStart)[0], 9);
    }

    #[test]
    fn word_movement_in_a_masked_text_reveals_nothing() {
        let text = "my secret words";
        let mut edit = TextEdit::new(text);
        edit.set_masked(true);
        for (movement, expected) in [
            (PreviousWordStart, 0),
            (NextWordEnd, text.len()),
            (PreviousWordStart, 0),
            (NextWordStart, text.len()),
        ] {
            edit.move_caret(movement, false);
            assert_eq!(edit.caret(), expected);
        }
    }

    #[test]
    fn paragraph_movement_continues_into_the_next_paragraph() {
        let text = "one\n\ntwo three\nfour";
        assert_eq!(stops(text, 9, ParagraphStart), [5, 4, 0]);
        assert_eq!(stops(text, 1, ParagraphEnd), [3, 4, 14, 19]);
    }

    #[test]
    fn extending_keeps_the_anchor_and_moving_collapses_to_the_side_moved_to() {
        let text = "hello world";
        let mut edit = TextEdit::new(text);
        edit.select(8, 8);
        edit.move_caret(PreviousWordStart, true);
        edit.move_caret(PreviousCharacter, true);
        assert_eq!((edit.anchor(), edit.caret()), (8, 5));
        assert_eq!(edit.selected_text(), " wo");

        let mut right = edit.clone();
        edit.move_caret(PreviousCharacter, false);
        assert_eq!(edit.selection(), 5..5);
        right.move_caret(NextCharacter, false);
        assert_eq!(right.selection(), 8..8);
        right.move_caret(TextStart, false);
        right.move_caret(TextEnd, true);
        assert_eq!((right.anchor(), right.caret()), (0, text.len()));
        right.select(3, 3);
        right.select_all();
        assert_eq!(right.selected_text(), text);
    }
}
