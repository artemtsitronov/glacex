use std::rc::Rc;

use accesskit::{Affine, Node, NodeId, Role, TextDirection, TextPosition, TextSelection};

use crate::geometry::{Point, Rect};
use crate::id::Id;
use crate::render::{LaidOutCharacter, TextLayout, masked};
use crate::text_edit::{CaretSide, TextLines, word_starts};

const LONGEST_RUN: usize = u8::MAX as usize;
const LONGEST_CHARACTER: usize = u8::MAX as usize;

struct TextRun {
    start: usize,
    character_starts: Vec<usize>,
    end: usize,
    ends_with_line_break: bool,
    node: Node,
}

#[derive(Clone)]
struct RunCharacter {
    laid_out: LaidOutCharacter,
    end: usize,
}

pub(crate) struct TextRuns {
    runs: Vec<TextRun>,
}

impl TextRuns {
    pub(crate) fn new(text: &str, layout: &TextLayout, is_masked: bool) -> TextRuns {
        let words = if is_masked {
            Vec::new()
        } else {
            word_starts(text)
        };
        let mut runs = Vec::new();
        let line_count = if text.is_empty() { 1 } else { layout.count() };
        for line in 0..line_count {
            let first = runs.len();
            let start = if text.is_empty() {
                0
            } else {
                layout.range(line).start
            };
            let characters = if text.is_empty() {
                Vec::new()
            } else {
                characters_of(text, layout, line, is_masked)
            };
            let same_direction = |first: &RunCharacter, second: &RunCharacter| {
                first.laid_out.right_to_left == second.laid_out.right_to_left
            };
            let pieces = characters
                .chunk_by(same_direction)
                .flat_map(|piece| piece.chunks(LONGEST_RUN));
            runs.extend(pieces.map(|piece| text_run(text, layout, line, piece, &words, is_masked)));
            if characters.is_empty() {
                runs.push(empty_run(layout, line, start));
            }
            link(&mut runs, first);
        }
        TextRuns { runs }
    }

    fn position(&self, field: Id, position: usize, side: CaretSide) -> TextPosition {
        let after = self.runs.partition_point(|run| run.start <= position);
        let mut index = after.saturating_sub(1);
        if side == CaretSide::Previous
            && index > 0
            && self.runs[index].start == position
            && !self.runs[index - 1].ends_with_line_break
        {
            index -= 1;
        }
        let starts = &self.runs[index].character_starts;
        TextPosition {
            node: run_id(field, index),
            character_index: starts.partition_point(|start| *start < position),
        }
    }

    pub(super) fn run_start(&self, field: Id, run: NodeId) -> Option<usize> {
        let index = (0..self.runs.len()).find(|index| run_id(field, *index) == run)?;
        Some(self.runs[index].start)
    }

    pub(super) fn place(&self, field: Id, position: TextPosition) -> Option<(usize, CaretSide)> {
        let mut runs = self.runs.iter().enumerate();
        let (_, run) = runs.find(|(index, _)| run_id(field, *index) == position.node)?;
        let start = run.character_starts.get(position.character_index);
        Some(match start {
            Some(start) => (*start, CaretSide::Next),
            None if run.ends_with_line_break || run.start == run.end => (run.end, CaretSide::Next),
            None => (run.end, CaretSide::Previous),
        })
    }

    pub(super) fn ids(&self, field: Id) -> Vec<NodeId> {
        (0..self.runs.len())
            .map(|index| run_id(field, index))
            .collect()
    }

    pub(super) fn nodes(&self, field: Id) -> impl Iterator<Item = (NodeId, Node)> {
        self.runs.iter().enumerate().map(move |(index, run)| {
            let mut node = run.node.clone();
            if node.previous_on_line().is_some() {
                node.set_previous_on_line(run_id(field, index - 1));
            }
            if node.next_on_line().is_some() {
                node.set_next_on_line(run_id(field, index + 1));
            }
            (run_id(field, index), node)
        })
    }
}

#[derive(Clone)]
pub(crate) struct SpokenText {
    pub(crate) runs: Rc<TextRuns>,
    pub(crate) anchor: (usize, CaretSide),
    pub(crate) focus: (usize, CaretSide),
    pub(crate) origin: Point,
}

impl SpokenText {
    pub(super) fn describe(&self, node: &mut Node, field: Id, bounds: Rect, scale_factor: f64) {
        let (x, y) = (f64::from(self.origin.x), f64::from(self.origin.y));
        node.set_transform(Affine::new([
            scale_factor,
            0.0,
            0.0,
            scale_factor,
            x * scale_factor,
            y * scale_factor,
        ]));
        node.set_bounds(accesskit::Rect {
            x0: f64::from(bounds.x()) - x,
            y0: f64::from(bounds.y()) - y,
            x1: f64::from(bounds.right()) - x,
            y1: f64::from(bounds.bottom()) - y,
        });
        node.set_children(self.runs.ids(field));
        let position = |(position, side)| self.runs.position(field, position, side);
        node.set_text_selection(TextSelection {
            anchor: position(self.anchor),
            focus: position(self.focus),
        });
    }
}

fn run_id(field: Id, index: usize) -> NodeId {
    NodeId(field.child(index).to_hash())
}

fn characters_of(
    text: &str,
    layout: &TextLayout,
    line: usize,
    is_masked: bool,
) -> Vec<RunCharacter> {
    let range = layout.range(line);
    let laid_out: Vec<LaidOutCharacter> = layout.characters_on(line).collect();
    let mut characters = Vec::with_capacity(laid_out.len() + 1);
    for (index, character) in laid_out.iter().enumerate() {
        let next = laid_out.get(index + 1);
        let end = next.map_or(range.end, |next| next.start);
        let mut part = character.clone();
        while !is_masked && end - part.start > LONGEST_CHARACTER {
            let mut cut = part.start + LONGEST_CHARACTER;
            while !text.is_char_boundary(cut) {
                cut -= 1;
            }
            characters.push(RunCharacter {
                laid_out: part.clone(),
                end: cut,
            });
            part.start = cut;
            let edge = if part.right_to_left {
                part.left
            } else {
                part.right
            };
            (part.left, part.right) = (edge, edge);
        }
        characters.push(RunCharacter {
            laid_out: part,
            end,
        });
    }
    if text[range.end..].starts_with('\n') {
        let edge = laid_out.last().map(|last| {
            let edge = if last.right_to_left {
                last.left
            } else {
                last.right
            };
            (edge, last.right_to_left)
        });
        let (edge, right_to_left) = edge.unwrap_or((
            layout.horizontal_offset(line, range.end, CaretSide::Next),
            layout.is_right_to_left(line),
        ));
        characters.push(RunCharacter {
            laid_out: LaidOutCharacter {
                start: range.end,
                left: edge,
                right: edge,
                right_to_left,
            },
            end: range.end + 1,
        });
    }
    characters
}

fn text_run(
    text: &str,
    layout: &TextLayout,
    line: usize,
    characters: &[RunCharacter],
    words: &[usize],
    is_masked: bool,
) -> TextRun {
    let laid_out = characters.iter().map(|character| &character.laid_out);
    let left = laid_out.clone().map(|character| character.left);
    let left = left.fold(f32::MAX, f32::min);
    let right = laid_out.clone().map(|character| character.right);
    let right = right.fold(f32::MIN, f32::max);
    let right_to_left = characters[0].laid_out.right_to_left;
    let positions = laid_out.clone().map(|character| {
        if right_to_left {
            right - character.right
        } else {
            character.left - left
        }
    });
    let widths = laid_out
        .clone()
        .map(|character| character.right - character.left);
    let character_starts: Vec<usize> = laid_out.clone().map(|character| character.start).collect();
    let start = character_starts[0];
    let end = characters.last().map_or(start, |character| character.end);

    let mut node = run_node(layout, line, left, right, right_to_left);
    node.set_character_positions(positions.collect::<Vec<f32>>());
    node.set_character_widths(widths.collect::<Vec<f32>>());
    if is_masked {
        let value = masked(&text[start..end]);
        let length = (value.len() / characters.len()) as u8;
        node.set_character_lengths(vec![length; characters.len()]);
        node.set_value(value);
    } else {
        let lengths = characters
            .iter()
            .map(|character| (character.end - character.laid_out.start) as u8);
        node.set_character_lengths(lengths.collect::<Vec<u8>>());
        node.set_value(&text[start..end]);
    }
    let first_word = words.partition_point(|word| *word < start);
    let starts = words[first_word..]
        .iter()
        .take_while(|word| **word < end)
        .filter_map(|word| character_starts.binary_search(word).ok())
        .map(|index| index as u8);
    node.set_word_starts(starts.collect::<Vec<u8>>());
    TextRun {
        start,
        character_starts,
        end,
        ends_with_line_break: text[start..end].ends_with('\n'),
        node,
    }
}

fn empty_run(layout: &TextLayout, line: usize, start: usize) -> TextRun {
    let edge = layout.horizontal_offset(line, start, CaretSide::Next);
    let mut node = run_node(layout, line, edge, edge, layout.is_right_to_left(line));
    node.set_value("");
    node.set_character_lengths([]);
    node.set_character_positions([]);
    node.set_character_widths([]);
    TextRun {
        start,
        character_starts: Vec::new(),
        end: start,
        ends_with_line_break: false,
        node,
    }
}

fn run_node(layout: &TextLayout, line: usize, left: f32, right: f32, right_to_left: bool) -> Node {
    let mut node = Node::new(Role::TextRun);
    let line_height = f64::from(layout.line_height());
    let top = line as f64 * line_height;
    node.set_bounds(accesskit::Rect {
        x0: f64::from(left),
        y0: top,
        x1: f64::from(right),
        y1: top + line_height,
    });
    node.set_text_direction(if right_to_left {
        TextDirection::RightToLeft
    } else {
        TextDirection::LeftToRight
    });
    node
}

fn link(runs: &mut [TextRun], first: usize) {
    let last = runs.len() - 1;
    for (index, run) in runs.iter_mut().enumerate().skip(first) {
        if index > first {
            run.node.set_previous_on_line(NodeId(0));
        }
        if index < last {
            run.node.set_next_on_line(NodeId(0));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ops::Range;

    use accesskit::{TreeId, TreeInfo, TreeUpdate};
    use accesskit_consumer::Tree;

    use super::*;
    use crate::test_util::FakeText;
    use crate::text::TextMeasurer;
    use crate::text::TextStyle;
    use unicode_segmentation::UnicodeSegmentation;

    const FIELD: Id = Id::new("field");
    const MIXED: &str = "ab \u{5d0}\u{5d1}\u{5d2} cd ef gh\n\n\u{5d0}\u{5d1} 12 \u{5d2}\n";

    fn laid_out(text: &str, width: Option<f32>, is_masked: bool) -> TextLayout {
        let style = TextStyle::new();
        let mut layout = TextLayout::new(&style);
        layout.set_masked(is_masked);
        layout.update(FakeText::new().font_system(), text, &style, width);
        layout
    }

    fn read(runs: &Rc<TextRuns>, role: Role, ends: [(usize, CaretSide); 2]) -> Tree {
        let mut node = Node::new(role);
        let spoken = SpokenText {
            runs: runs.clone(),
            anchor: ends[0],
            focus: ends[1],
            origin: Point { x: 0.0, y: 0.0 },
        };
        let bounds = Rect::new(0.0, 0.0, 500.0, 500.0);
        spoken.describe(&mut node, FIELD, bounds, 1.0);
        let root = NodeId(1);
        let mut nodes = vec![(root, node)];
        nodes.extend(spoken.runs.nodes(FIELD));
        let update = TreeUpdate {
            nodes,
            tree: Some(TreeInfo::new(root)),
            tree_id: TreeId::ROOT,
            focus: root,
        };
        Tree::new(update, true)
    }

    fn read_at(text: &str, width: Option<f32>, position: usize, side: CaretSide) -> Tree {
        let layout = laid_out(text, width, false);
        let runs = Rc::new(TextRuns::new(text, &layout, false));
        read(&runs, Role::MultilineTextInput, [(position, side); 2])
    }

    #[test]
    fn a_reader_gets_the_whole_text_and_every_caret_position() {
        let long_word = "x".repeat(600);
        let marks = format!("a{}b", "\u{301}".repeat(300));
        for (text, width) in [
            ("", None),
            ("\n", None),
            (MIXED, None),
            (MIXED, Some(60.0)),
            ("a\u{1f44d}\u{1f3fd}b\ne\u{301}", None),
            (long_word.as_str(), None),
            (long_word.as_str(), Some(100.0)),
            (marks.as_str(), None),
        ] {
            let mut positions: Vec<usize> = text.grapheme_indices(true).map(|(at, _)| at).collect();
            positions.push(text.len());
            let layout = laid_out(text, width, false);
            let runs = Rc::new(TextRuns::new(text, &layout, false));
            for position in positions {
                for side in [CaretSide::Next, CaretSide::Previous] {
                    let ends = [(position, side); 2];
                    let tree = read(&runs, Role::MultilineTextInput, ends);
                    let field = tree.state().root();
                    assert_eq!(field.document_range().text(), text);
                    let caret = field.text_selection_focus().unwrap();
                    let before = text[..position].chars().count();
                    assert_eq!(caret.to_global_usv_index(), before, "{text:?} {position}");
                }
            }
        }
    }

    #[test]
    fn a_wrapped_position_is_on_the_line_the_caret_is_drawn_on() {
        let text = "aaaa bbbb cccc";
        let layout = laid_out(text, Some(60.0), false);
        assert!(layout.count() > 1);
        let wrap = layout.range(0).end;
        for (side, line) in [(CaretSide::Previous, 0), (CaretSide::Next, 1)] {
            let tree = read_at(text, Some(60.0), wrap, side);
            let field = tree.state().root();
            let caret = field.text_selection_focus().unwrap();
            assert_eq!(caret.is_line_end(), line == 0);
            assert_eq!(caret.is_line_start(), line == 1);
            assert!(!caret.is_paragraph_start());
        }
    }

    #[test]
    fn lines_words_and_paragraphs_match_the_field() {
        let tree = read_at("one two\nthree", None, 0, CaretSide::Next);
        let field = tree.state().root();
        let start = field.document_start();
        let index = |position: accesskit_consumer::TextPosition<'_>| position.to_global_usv_index();
        assert_eq!(index(start.forward_to_word_start()), 4);
        assert_eq!(index(start.forward_to_line_end()), 8);
        assert_eq!(index(start.forward_to_paragraph_start()), 8);

        let long_line = "word ".repeat(100);
        let tree = read_at(&long_line, None, 0, CaretSide::Next);
        let mut word = tree.state().root().document_start();
        for number in 1..100 {
            word = word.forward_to_word_start();
            assert_eq!(index(word), number * 5);
        }

        let tree = read_at(MIXED, None, 0, CaretSide::Next);
        let field = tree.state().root();
        let line_end = field.document_start().forward_to_line_end();
        assert_eq!(index(line_end), 16);
    }

    #[test]
    fn characters_are_where_they_are_drawn_in_both_directions() {
        for width in [None, Some(60.0)] {
            let layout = laid_out(MIXED, width, false);
            let runs = TextRuns::new(MIXED, &layout, false);
            for run in &runs.runs {
                let bounds = run.node.bounds().unwrap();
                let line = (bounds.y0 / f64::from(layout.line_height())).round() as usize;
                let positions = run.node.character_positions().unwrap();
                let right_to_left = run.node.text_direction() == Some(TextDirection::RightToLeft);
                for (start, offset) in run.character_starts.iter().zip(positions) {
                    let side = if MIXED[*start..].starts_with('\n') {
                        CaretSide::Previous
                    } else {
                        CaretSide::Next
                    };
                    let drawn = f64::from(layout.horizontal_offset(line, *start, side));
                    let told = if right_to_left {
                        bounds.x1 - f64::from(*offset)
                    } else {
                        bounds.x0 + f64::from(*offset)
                    };
                    assert!((drawn - told).abs() < 0.01, "{start} {drawn} {told}");
                }
            }
        }
    }

    #[test]
    fn a_password_run_has_only_bullets_and_no_words() {
        let text = "a\u{1f44d}\u{1f3fd} hunter2";
        let layout = laid_out(text, None, true);
        let runs = Rc::new(TextRuns::new(text, &layout, true));
        let node = &runs.runs[0].node;
        assert_eq!(node.value(), Some("\u{2022}".repeat(10).as_str()));
        assert!(node.word_starts().is_empty());
        let ends = [(1, CaretSide::Next), (9, CaretSide::Next)];
        let tree = read(&runs, Role::PasswordInput, ends);
        let field = tree.state().root();
        let selected: Range<usize> = field.text_selection_anchor().unwrap().to_global_usv_index()
            ..field.text_selection_focus().unwrap().to_global_usv_index();
        assert_eq!(selected, 1..2);
    }
}
