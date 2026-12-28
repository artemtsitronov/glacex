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
