mod history;

use std::ops::Range;
use std::time::Instant;

use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation};

use history::{EditKind, Ends, History, Step};

const CHARACTERS_JOINED_BY_AN_INSERTION: usize = 2;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LineMovement {
    Start,
    End,
    Up,
    Down,
    PageUp,
    PageDown,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum CaretSide {
    #[default]
    Next,
    Previous,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HorizontalDirection {
    Left,
    Right,
}

pub(crate) trait TextLines {
    fn count(&self) -> usize;
    fn range(&self, line: usize) -> Range<usize>;
    fn is_right_to_left(&self, line: usize) -> bool;
    fn horizontal_offset(&self, line: usize, position: usize, side: CaretSide) -> f32;
    fn position_at(&self, line: usize, horizontal_offset: f32) -> (usize, CaretSide);
    fn position_beside(
        &self,
        line: usize,
        position: usize,
        side: CaretSide,
        direction: HorizontalDirection,
    ) -> (usize, CaretSide);
    fn lines_per_page(&self) -> usize;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SelectionUnit {
    Character,
    Word,
    Paragraph,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct TextEdit {
    text: String,
    caret: usize,
    anchor: usize,
    side: CaretSide,
    goal_offset: Option<f32>,
    masked: bool,
    single_line: bool,
    read_only: bool,
    max_length: Option<usize>,
    revision: u64,
    history: History,
}

impl TextEdit {
    #[cfg(test)]
    pub(crate) fn new(text: &str) -> TextEdit {
        let mut edit = TextEdit::default();
        edit.set_text(text);
        edit
    }

    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    pub(crate) fn set_text(&mut self, text: &str) {
        self.text = cleaned(text, self.single_line);
        self.history.clear();
        self.revision += 1;
        self.select(self.text.len(), self.text.len());
    }

    pub(crate) fn set_masked(&mut self, masked: bool) {
        self.masked = masked;
    }

    pub(crate) fn set_read_only(&mut self, read_only: bool) {
        self.read_only = read_only;
    }

    pub(crate) fn is_read_only(&self) -> bool {
        self.read_only
    }

    pub(crate) fn set_max_length(&mut self, max_length: Option<usize>) {
        self.max_length = max_length;
    }

    pub(crate) fn is_masked(&self) -> bool {
        self.masked
    }

    pub(crate) fn set_single_line(&mut self, single_line: bool) {
        if single_line && !self.single_line {
            self.text = cleaned(&self.text, true);
            self.history.clear();
            self.select(self.anchor, self.caret);
        }
        self.single_line = single_line;
    }

    pub(crate) fn is_single_line(&self) -> bool {
        self.single_line
    }

    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    pub(crate) fn set_time(&mut self, now: Instant) {
        self.history.set_time(now);
    }

    pub(crate) fn type_text(&mut self, typed: &str) {
        self.insert_as(EditKind::Typing, typed);
    }

    pub(crate) fn insert(&mut self, inserted: &str) {
        self.insert_as(EditKind::Separate, inserted);
    }

    pub(crate) fn insert_at(&mut self, position: usize, inserted: &str) {
        let (anchor, caret) = (self.anchor, self.caret);
        let (side, goal_offset) = (self.side, self.goal_offset);
        let revision = self.revision;
        let group = self.history.take_group();
        self.select(position, position);
        self.insert(inserted);
        if self.revision == revision {
            self.select(anchor, caret);
            (self.side, self.goal_offset) = (side, goal_offset);
            self.history.resume_group(group);
        }
    }

    #[cfg(feature = "accessibility")]
    pub(crate) fn replace_selection(&mut self, text: &str) {
        let replacement = cleaned(text, self.single_line);
        if !replacement.is_empty() || text.is_empty() {
            self.edit(EditKind::Separate, &replacement, |_| {});
        }
    }

    #[cfg(feature = "accessibility")]
    pub(crate) fn replace_all(&mut self, text: &str) {
        let (anchor, caret) = (self.anchor, self.caret);
        let (side, goal_offset) = (self.side, self.goal_offset);
        let group = self.history.take_group();
        self.select_all();
        let replacement = cleaned(text, self.single_line);
        let revision = self.revision;
        if self.fitting(&replacement) != self.text {
            self.replace_selection(text);
        }
        if self.revision == revision {
            self.select(anchor, caret);
            (self.side, self.goal_offset) = (side, goal_offset);
            self.history.resume_group(group);
        }
    }

    fn insert_as(&mut self, kind: EditKind, inserted: &str) {
        let inserted = cleaned(inserted, self.single_line);
        if !inserted.is_empty() {
            self.edit(kind, &inserted, |_| {});
        }
    }

    pub(crate) fn delete(&mut self, movement: CaretMovement) {
        let kind = match movement {
            CaretMovement::PreviousCharacter => EditKind::DeletingBackward,
            CaretMovement::NextCharacter => EditKind::DeletingForward,
            _ => EditKind::Separate,
        };
        self.edit(kind, "", |edit| edit.move_caret(movement, true));
    }

    pub(crate) fn delete_by_lines(&mut self, movement: LineMovement, lines: &dyn TextLines) {
        let neighbour = match movement {
            LineMovement::Start | LineMovement::Up | LineMovement::PageUp => {
                CaretMovement::PreviousCharacter
            }
            LineMovement::End | LineMovement::Down | LineMovement::PageDown => {
                CaretMovement::NextCharacter
            }
        };
        self.edit(EditKind::Separate, "", |edit| {
            edit.move_by_lines(movement, true, lines);
            if edit.selection().is_empty() {
                edit.move_caret(neighbour, true);
            }
        });
    }

    pub(crate) fn undo(&mut self) -> bool {
        if self.read_only {
            return false;
        }
        let Some(step) = self.history.undo() else {
            return false;
        };
        let end = step.position + step.inserted.len();
        self.text.replace_range(step.position..end, &step.removed);
        self.revision += 1;
        self.select(step.before.anchor, step.before.caret);
        true
    }

    pub(crate) fn redo(&mut self) -> bool {
        if self.read_only {
            return false;
        }
        let Some(step) = self.history.redo() else {
            return false;
        };
        let end = step.position + step.removed.len();
        self.text.replace_range(step.position..end, &step.inserted);
        self.revision += 1;
        self.select(step.after.anchor, step.after.caret);
        true
    }

    pub(crate) fn copy(&self) -> Option<String> {
        let selected = self.selected_text();
        (!self.masked && !selected.is_empty()).then(|| selected.to_owned())
    }

    pub(crate) fn cut(&mut self) -> Option<String> {
        if self.read_only {
            return None;
        }
        let copied = self.copy()?;
        self.edit(EditKind::Separate, "", |_| {});
        Some(copied)
    }

    fn edit(&mut self, kind: EditKind, inserted: &str, reach: impl FnOnce(&mut TextEdit)) {
        if self.read_only {
            return;
        }
        let before = self.ends();
        let group = self.history.take_group();
        let replaces_selection = !self.selection().is_empty();
        if !replaces_selection {
            reach(self);
        }
        let selection = self.selection();
        let fitting = self.fitting(inserted);
        let nothing_fits = fitting.is_empty() && !inserted.is_empty();
        let inserted = fitting;
        if nothing_fits || (selection.is_empty() && inserted.is_empty()) {
            self.history.resume_group(group);
            return;
        }

        let position = selection.start;
        let end = position + inserted.len();
        let removed = self.text[selection.clone()].to_owned();
        self.text.replace_range(selection, inserted);
        self.revision += 1;
        let caret = if inserted.is_empty() || grapheme_boundary(&self.text, end) == end {
            end
        } else {
            next_grapheme(&self.text, end)
        };
        self.select(caret, caret);
        if kind != EditKind::DeletingForward {
            self.side = CaretSide::Previous;
        }

        let step = Step {
            position,
            removed,
            inserted: inserted.to_owned(),
            before,
            after: self.ends(),
        };
        let kind = if replaces_selection && kind != EditKind::Typing {
            EditKind::Separate
        } else {
            kind
        };
        self.history.record(step, kind, group);
    }

    fn fitting<'a>(&self, inserted: &'a str) -> &'a str {
        let Some(max_length) = self.max_length else {
            return inserted;
        };
        let selection = self.selection();
        let (before, after) = (&self.text[..selection.start], &self.text[selection.end..]);
        let length_with = |part: &str| [before, part, after].concat().graphemes(true).count();
        let room = max_length.saturating_sub(length_with(""));
        let most = room + CHARACTERS_JOINED_BY_AN_INSERTION;
        let ends = inserted
            .grapheme_indices(true)
            .map(|(start, character)| start + character.len());
        let ends: Vec<usize> = ends.take(most).collect();
        let fits = |end: &usize| length_with(&inserted[..*end]) <= max_length;
        let end = ends.into_iter().rev().find(fits).unwrap_or(0);
        &inserted[..end]
    }

    fn ends(&self) -> Ends {
        Ends {
            anchor: self.anchor,
            caret: self.caret,
        }
    }

    pub(crate) fn caret(&self) -> usize {
        self.caret
    }

    pub(crate) fn side(&self) -> CaretSide {
        self.side
    }

    pub(crate) fn anchor(&self) -> usize {
        self.anchor
    }

    pub(crate) fn selection(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }

    fn selected_text(&self) -> &str {
        &self.text[self.selection()]
    }

    pub(crate) fn select(&mut self, anchor: usize, caret: usize) {
        self.anchor = grapheme_boundary(&self.text, anchor);
        self.caret = grapheme_boundary(&self.text, caret);
        self.side = CaretSide::default();
        self.goal_offset = None;
        self.history.take_group();
    }

    #[cfg(feature = "accessibility")]
    pub(crate) fn select_to(&mut self, anchor: usize, (caret, side): (usize, CaretSide)) {
        self.select(anchor, caret);
        if self.caret == caret {
            self.side = side;
        }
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
        self.place(target, extend);
    }

    pub(crate) fn move_beside(
        &mut self,
        direction: HorizontalDirection,
        extend: bool,
        lines: &dyn TextLines,
    ) {
        let selection = self.selection();
        let (position, side) = if extend || selection.is_empty() {
            lines.position_beside(self.line(lines), self.caret, self.side, direction)
        } else {
            let start = (selection.start, CaretSide::Next);
            let end = (selection.end, CaretSide::Previous);
            let start_line = line_of(start, lines);
            let ends_on_the_right = if line_of(end, lines) == start_line {
                lines.horizontal_offset(start_line, end.0, end.1)
                    > lines.horizontal_offset(start_line, start.0, start.1)
            } else {
                !lines.is_right_to_left(self.line(lines))
            };
            if ends_on_the_right == (direction == HorizontalDirection::Right) {
                end
            } else {
                start
            }
        };
        self.place(position, extend);
        self.side = side;
    }

    pub(crate) fn line(&self, lines: &dyn TextLines) -> usize {
        line_of((self.caret, self.side), lines)
    }

    pub(crate) fn move_by_lines(
        &mut self,
        movement: LineMovement,
        extend: bool,
        lines: &dyn TextLines,
    ) {
        let line = self.line(lines);
        let page = lines.lines_per_page().max(1);
        let last = lines.count().saturating_sub(1);
        let target = match movement {
            LineMovement::Start => return self.place(lines.range(line).start, extend),
            LineMovement::End => {
                self.place(lines.range(line).end, extend);
                self.side = CaretSide::Previous;
                return;
            }
            LineMovement::Up => line.saturating_sub(1),
            LineMovement::Down => line.saturating_add(1).min(last),
            LineMovement::PageUp => line.saturating_sub(page),
            LineMovement::PageDown => line.saturating_add(page).min(last),
        };
        let goal = self
            .goal_offset
            .unwrap_or_else(|| lines.horizontal_offset(line, self.caret, self.side));
        if target != line {
            let (position, side) = lines.position_at(target, goal);
            self.place(position, extend);
            self.side = side;
        } else if !extend {
            self.anchor = self.caret;
        }
        self.goal_offset = Some(goal);
    }

    pub(crate) fn unit_at(
        &self,
        (position, side): (usize, CaretSide),
        unit: SelectionUnit,
    ) -> Range<usize> {
        let position = grapheme_boundary(&self.text, position);
        let character = match side {
            CaretSide::Next => position,
            CaretSide::Previous => previous_grapheme(&self.text, position),
        };
        match unit {
            SelectionUnit::Character => position..position,
            SelectionUnit::Word if self.masked => 0..self.text.len(),
            SelectionUnit::Word => segment_at(&self.text, character),
            SelectionUnit::Paragraph => line_break_bounds(&self.text, character),
        }
    }

    pub(crate) fn select_units(
        &mut self,
        origin: Range<usize>,
        target: (usize, CaretSide),
        unit: SelectionUnit,
    ) {
        let reached = self.unit_at(target, unit);
        if reached.start < origin.start {
            self.select(origin.end, reached.start);
        } else {
            self.select(origin.start, reached.end.max(origin.end));
        }
        if unit == SelectionUnit::Character {
            self.side = target.1;
        }
    }

    fn place(&mut self, position: usize, extend: bool) {
        self.select(if extend { self.anchor } else { position }, position);
    }
}

pub(crate) fn line_of((position, side): (usize, CaretSide), lines: &dyn TextLines) -> usize {
    let mut found = 0;
    for line in 0..lines.count() {
        let range = lines.range(line);
        if range.start > position {
            break;
        }
        found = line;
        if side == CaretSide::Previous && position <= range.end {
            break;
        }
    }
    found
}

pub(crate) fn cleaned(text: &str, single_line: bool) -> String {
    let text = text.replace("\r\n", "\n");
    let text = if single_line {
        text.trim_end_matches(is_line_break)
    } else {
        text.as_str()
    };
    text.chars()
        .filter_map(|character| match character {
            _ if is_line_break(character) => Some(if single_line { ' ' } else { '\n' }),
            '\t' if single_line => Some(' '),
            '\t' => Some('\t'),
            _ if character.is_control() => None,
            _ => Some(character),
        })
        .collect()
}

fn is_line_break(character: char) -> bool {
    matches!(character, '\n' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}')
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

#[cfg(feature = "accessibility")]
pub(crate) fn word_starts(text: &str) -> Vec<usize> {
    words_from(text, 0).map(|word| word.start).collect()
}

fn line_break_bounds(text: &str, position: usize) -> Range<usize> {
    let start = text[..position].rfind('\n').map_or(0, |index| index + 1);
    let end = text[position..].find('\n');
    start..end.map_or(text.len(), |index| position + index)
}

fn segment_at(text: &str, position: usize) -> Range<usize> {
    let line = line_break_bounds(text, position);
    text[line.clone()]
        .split_word_bound_indices()
        .map(|(offset, segment)| line.start + offset..line.start + offset + segment.len())
        .find(|segment| segment.end > position)
        .unwrap_or(line.end..line.end)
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
    use std::time::Duration;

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

    struct FakeLines {
        text: &'static str,
        ranges: Vec<Range<usize>>,
    }

    impl FakeLines {
        fn wrapped_at(text: &'static str, length: usize) -> FakeLines {
            let mut ranges = Vec::new();
            let mut start = 0;
            for paragraph in text.split('\n') {
                let end = start + paragraph.len();
                while end - start > length {
                    ranges.push(start..start + length);
                    start += length;
                }
                ranges.push(start..end);
                start = end + 1;
            }
            FakeLines { text, ranges }
        }
    }

    impl TextLines for FakeLines {
        fn count(&self) -> usize {
            self.ranges.len()
        }
        fn range(&self, line: usize) -> Range<usize> {
            self.ranges[line].clone()
        }
        fn is_right_to_left(&self, _line: usize) -> bool {
            false
        }
        fn horizontal_offset(&self, line: usize, position: usize, _side: CaretSide) -> f32 {
            self.text[self.ranges[line].start..position]
                .chars()
                .map(|character| if character == 'i' { 4.0 } else { 10.0 })
                .sum()
        }
        fn position_at(&self, line: usize, horizontal_offset: f32) -> (usize, CaretSide) {
            let distance = |position: &usize| {
                (self.horizontal_offset(line, *position, CaretSide::Next) - horizontal_offset).abs()
            };
            let range = self.range(line);
            let position = (range.start..=range.end)
                .min_by(|first, second| distance(first).total_cmp(&distance(second)))
                .unwrap();
            let at_end = position == range.end;
            let side = if at_end {
                CaretSide::Previous
            } else {
                CaretSide::Next
            };
            (position, side)
        }
        fn position_beside(
            &self,
            _line: usize,
            _position: usize,
            _side: CaretSide,
            _direction: HorizontalDirection,
        ) -> (usize, CaretSide) {
            unreachable!()
        }
        fn lines_per_page(&self) -> usize {
            3
        }
    }

    #[test]
    fn vertical_movement_remembers_the_pixel_offset_it_started_from() {
        let text = "iiiiiiiiii\nab\nabcdef";
        let lines = FakeLines::wrapped_at(text, usize::MAX);
        let mut edit = TextEdit::new(text);
        edit.select(10, 10);
        for (movement, expected) in [
            (LineMovement::Down, 13),
            (LineMovement::Down, 18),
            (LineMovement::Down, 18),
            (LineMovement::Up, 13),
            (LineMovement::PageDown, 18),
            (LineMovement::PageUp, 10),
            (LineMovement::Up, 10),
        ] {
            edit.move_by_lines(movement, false, &lines);
            assert_eq!(edit.caret(), expected);
        }

        edit.move_by_lines(LineMovement::Down, false, &lines);
        edit.move_caret(PreviousCharacter, false);
        edit.move_by_lines(LineMovement::Down, true, &lines);
        assert_eq!(edit.selection(), 12..15);
        edit.move_by_lines(LineMovement::Down, false, &lines);
        assert_eq!(edit.selection(), 15..15);
    }

    #[test]
    fn the_end_of_a_wrapped_line_stays_on_that_line() {
        let text = "abcdefgh";
        let lines = FakeLines::wrapped_at(text, 3);
        let mut edit = TextEdit::new(text);
        edit.select(1, 1);
        for (movement, expected) in [
            (LineMovement::End, (3, 0)),
            (LineMovement::End, (3, 0)),
            (LineMovement::Down, (6, 1)),
            (LineMovement::Start, (3, 1)),
            (LineMovement::Up, (0, 0)),
        ] {
            edit.move_by_lines(movement, false, &lines);
            assert_eq!((edit.caret(), edit.line(&lines)), expected);
        }
    }

    fn edited(text: &str, anchor: usize, caret: usize, edit: impl Fn(&mut TextEdit)) -> TextEdit {
        let mut result = TextEdit::new(text);
        result.select(anchor, caret);
        edit(&mut result);
        assert!(result.selection().is_empty());
        result
    }

    #[test]
    fn inserting_replaces_the_selection_and_drops_control_characters() {
        let result = edited("hello world", 11, 6, |edit| edit.insert("t\u{7}he\u{1b}re"));
        assert_eq!((result.text(), result.caret()), ("hello there", 11));
        let mut unchanged = TextEdit::new("keep");
        unchanged.select_all();
        unchanged.insert("\u{8}");
        assert_eq!(unchanged.selected_text(), "keep");
    }

    #[test]
    fn a_single_line_turns_line_breaks_and_tabs_into_spaces() {
        let pasted = "one\r\ntwo\tthree\u{2028}four\r\n";
        let mut edit = TextEdit::new("");
        edit.insert(pasted);
        assert_eq!(edit.text(), "one\ntwo\tthree\nfour\n");
        edit.set_single_line(true);
        assert_eq!(edit.text(), "one two three four");
        edit.set_text(pasted);
        edit.insert("\n");
        assert_eq!(edit.text(), "one two three four");
    }

    #[test]
    fn the_caret_never_ends_up_inside_a_grapheme_that_an_edit_joined() {
        let flag = "🇩🇪";
        let joined = edited("🇪", 0, 0, |edit| edit.insert("🇩"));
        assert_eq!((joined.text(), joined.caret()), (flag, 8));
        let joined = edited("🇩-🇪", 4, 5, |edit| edit.delete(NextCharacter));
        assert_eq!((joined.text(), joined.caret()), (flag, 0));
    }

    #[test]
    fn deleting_removes_the_selection_or_what_the_movement_covers() {
        let text = "can't stop 👨‍👩‍👧";
        for (anchor, caret, movement, expected) in [
            (29, 29, PreviousCharacter, "can't stop "),
            (11, 11, NextCharacter, "can't stop "),
            (5, 5, PreviousWordStart, " stop 👨‍👩‍👧"),
            (0, 0, NextWordEnd, " stop 👨‍👩‍👧"),
            (0, 0, NextWordStart, "stop 👨‍👩‍👧"),
            (6, 11, PreviousWordStart, "can't 👨‍👩‍👧"),
            (0, 0, PreviousCharacter, text),
        ] {
            let result = edited(text, anchor, caret, |edit| edit.delete(movement));
            assert_eq!(result.text(), expected);
        }
    }

    #[test]
    fn deleting_to_the_end_of_a_line_joins_lines_when_already_there() {
        let text = "ab\ncdefg";
        let lines = FakeLines::wrapped_at(text, 3);
        for (caret, movement, expected) in [
            (1, LineMovement::End, "a\ncdefg"),
            (2, LineMovement::End, "abcdefg"),
            (7, LineMovement::Start, "ab\ncdeg"),
            (3, LineMovement::Start, "abcdefg"),
        ] {
            let result = edited(text, caret, caret, |edit| {
                edit.delete_by_lines(movement, &lines);
            });
            assert_eq!(result.text(), expected);
        }
    }

    #[test]
    fn masked_text_cannot_be_copied_or_cut() {
        let mut edit = TextEdit::new("secret");
        assert_eq!(edit.cut(), None);
        edit.select(0, 3);
        edit.set_masked(true);
        assert_eq!((edit.copy(), edit.cut()), (None, None));
        assert_eq!(edit.text(), "secret");
        edit.set_masked(false);
        assert_eq!(edit.cut().as_deref(), Some("sec"));
        assert_eq!((edit.text(), edit.caret()), ("ret", 0));
    }

    fn undone(edit: &mut TextEdit) -> Vec<String> {
        let mut texts = Vec::new();
        while edit.undo() {
            texts.push(edit.text().to_owned());
        }
        texts
    }

    fn type_each(edit: &mut TextEdit, typed: &str) {
        for character in typed.chars() {
            edit.type_text(character.encode_utf8(&mut [0; 4]));
        }
    }

    #[test]
    fn typing_is_undone_word_by_word_and_after_a_pause_or_a_caret_move() {
        let mut edit = TextEdit::new("");
        type_each(&mut edit, "one  two");
        assert_eq!(undone(&mut edit), ["one  ", ""]);

        let start = Instant::now();
        for (typed, milliseconds) in [("a", 0), ("b", 999), ("c", 1998), ("d", 2998)] {
            edit.set_time(start + Duration::from_millis(milliseconds));
            edit.type_text(typed);
        }
        assert_eq!(undone(&mut edit), ["abc", ""]);

        type_each(&mut edit, "ab");
        edit.move_caret(PreviousCharacter, false);
        edit.move_caret(NextCharacter, false);
        type_each(&mut edit, "cd");
        assert_eq!(undone(&mut edit), ["ab", ""]);
    }

    #[test]
    fn typing_over_a_selection_is_undone_in_one_step() {
        for (anchor, caret) in [(4, 7), (7, 4)] {
            let mut edit = TextEdit::new("one two");
            edit.type_text("!");
            edit.select(anchor, caret);
            type_each(&mut edit, "new");
            assert_eq!(edit.text(), "one new!");

            assert!(edit.undo());
            assert_eq!(edit.text(), "one two!");
            assert_eq!((edit.anchor(), edit.caret()), (anchor, caret));

            assert!(edit.redo());
            assert_eq!(edit.text(), "one new!");
            assert_eq!((edit.anchor(), edit.caret()), (7, 7));
            assert_eq!(undone(&mut edit), ["one two!", "one two"]);
        }
    }

    #[test]
    fn deleted_characters_are_undone_together_but_apart_from_typing() {
        let mut edit = TextEdit::new("abcdef");
        edit.select(3, 3);
        type_each(&mut edit, "xy");
        for movement in [
            PreviousCharacter,
            PreviousCharacter,
            PreviousCharacter,
            NextCharacter,
            NextCharacter,
        ] {
            edit.delete(movement);
        }
        assert_eq!(edit.text(), "abf");
        assert_eq!(undone(&mut edit), ["abdef", "abcxydef", "abcdef"]);
        assert_eq!(edit.selection(), 3..3);
        while edit.redo() {}
        assert_eq!((edit.text(), edit.caret()), ("abf", 2));
    }

    #[test]
    fn paste_cut_and_a_replaced_selection_are_single_steps() {
        let mut edit = TextEdit::new("hello");
        edit.insert("!");
        edit.insert("one two");
        edit.insert("?");
        edit.select(5, 0);
        edit.insert("J");
        edit.insert("o");
        edit.select(3, 10);
        assert_eq!(edit.cut().as_deref(), Some("one two"));
        assert_eq!(edit.text(), "Jo!?");

        let ends = |edit: &TextEdit| (edit.anchor(), edit.caret());
        for (text, selection) in [
            ("Jo!one two?", (3, 10)),
            ("J!one two?", (1, 1)),
            ("hello!one two?", (5, 0)),
            ("hello!one two", (13, 13)),
            ("hello!", (6, 6)),
            ("hello", (5, 5)),
        ] {
            assert!(edit.undo());
            assert_eq!((edit.text(), ends(&edit)), (text, selection));
        }
        assert!(!edit.undo());
    }

    #[test]
    fn typing_never_joins_a_paste_a_cut_or_the_text_before_a_selection() {
        let mut edit = TextEdit::new("");
        type_each(&mut edit, "ab");
        edit.insert("P");
        type_each(&mut edit, "cd");
        edit.select(0, 1);
        type_each(&mut edit, "ef");
        edit.select(3, 4);
        edit.cut();
        type_each(&mut edit, "gh");
        assert_eq!(edit.text(), "efbghcd");
        assert_eq!(
            undone(&mut edit),
            ["efbcd", "efbPcd", "abPcd", "abP", "ab", ""]
        );
    }

    #[test]
    fn a_new_edit_drops_redo_and_setting_the_text_drops_all_history() {
        let mut edit = TextEdit::new("a");
        edit.insert("b");
        edit.undo();
        edit.insert("c");
        assert!(!edit.redo());
        assert_eq!(edit.text(), "ac");
        edit.undo();
        edit.set_text("new");
        assert!(!edit.undo() && !edit.redo());
        assert_eq!(edit.text(), "new");
    }

    #[test]
    fn only_the_last_200_steps_are_kept() {
        let mut edit = TextEdit::new("");
        for _ in 0..203 {
            edit.insert("x");
        }
        assert_eq!(undone(&mut edit).len(), 200);
        assert_eq!(edit.text(), "xxx");
    }

    const FAMILY: &str = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}";
    const ACCENTED: &str = "e\u{301}";

    #[test]
    fn a_paste_is_cut_to_the_characters_that_fit_and_never_inside_one() {
        let pasted = format!("{FAMILY}{ACCENTED}b");
        for (max_length, expected) in [
            (0, "a".to_owned()),
            (1, "a".to_owned()),
            (2, format!("a{FAMILY}")),
            (3, format!("a{FAMILY}{ACCENTED}")),
            (4, format!("a{pasted}")),
            (9, format!("a{pasted}")),
        ] {
            let mut edit = TextEdit::new("a");
            edit.set_max_length(Some(max_length));
            edit.insert(&pasted);
            assert_eq!(edit.text(), expected);
        }

        let mut full = TextEdit::new("abe");
        full.set_max_length(Some(3));
        full.type_text("\u{301}");
        assert_eq!(full.text(), format!("ab{ACCENTED}"));
        full.type_text("c");
        assert_eq!(full.text(), format!("ab{ACCENTED}"));
    }

    #[test]
    fn a_cut_paste_over_a_selection_is_one_undo_step_and_redo_keeps_it_cut() {
        let mut edit = TextEdit::new("one two");
        edit.set_max_length(Some(8));
        edit.select(7, 4);
        edit.insert("three four");
        assert_eq!((edit.text(), edit.caret()), ("one thre", 8));
        assert!(edit.undo());
        assert_eq!(
            (edit.text(), edit.anchor(), edit.caret()),
            ("one two", 7, 4)
        );
        assert!(edit.redo());
        assert_eq!(edit.text(), "one thre");
    }

    #[test]
    fn a_paste_without_room_changes_nothing_and_adds_no_undo_step() {
        let mut edit = TextEdit::new("");
        edit.set_max_length(Some(4));
        edit.set_text("too long");
        assert_eq!(edit.text(), "too long");
        edit.select(1, 3);
        let revision = edit.revision();
        edit.insert("x");
        assert_eq!((edit.text(), edit.selection()), ("too long", 1..3));
        assert_eq!(edit.revision(), revision);
        assert!(!edit.undo());

        edit.select(8, 1);
        edit.delete(PreviousCharacter);
        edit.insert("abcdef");
        assert_eq!(edit.text(), "tabc");
        edit.undo();
        edit.undo();
        assert_eq!(edit.text(), "too long");
    }

    #[test]
    fn text_inserted_elsewhere_is_one_undo_step_of_its_own() {
        let mut edit = TextEdit::new("one two");
        edit.type_text("a");
        edit.type_text("b");
        edit.select(0, 3);
        edit.insert_at(4, "XY");
        assert_eq!((edit.text(), edit.caret()), ("one XYtwoab", 6));
        edit.type_text("c");
        for expected in ["one XYtwoab", "one twoab", "one two"] {
            assert!(edit.undo());
            assert_eq!(edit.text(), expected);
        }
        assert!(!edit.undo());
    }

    #[test]
    fn an_insertion_that_does_not_fit_leaves_the_undo_group_open() {
        let mut edit = TextEdit::new("one");
        edit.set_max_length(Some(5));
        edit.type_text("a");
        edit.type_text("b");
        edit.insert_at(0, "XY");
        assert_eq!((edit.text(), edit.caret()), ("oneab", 5));
        edit.set_max_length(None);
        edit.type_text("c");
        assert!(edit.undo());
        assert_eq!(edit.text(), "one");
    }
}
