use std::ops::Range;

use glyphon::cosmic_text::LineEnding;
use glyphon::{AttrsList, Buffer, BufferLine, FontSystem, LayoutGlyph, LayoutLine, Shaping};
use unicode_segmentation::UnicodeSegmentation;

use crate::geometry::{Point, Size};
use crate::text::TextStyle;
use crate::text_edit::{CaretSide, TextLines};

#[derive(Clone, Debug, PartialEq)]
struct Cell {
    range: Range<usize>,
    left: f32,
    right: f32,
    right_to_left: bool,
}

impl Cell {
    fn leading_edge(&self) -> f32 {
        if self.right_to_left {
            self.right
        } else {
            self.left
        }
    }

    fn trailing_edge(&self) -> f32 {
        if self.right_to_left {
            self.left
        } else {
            self.right
        }
    }

    fn distance(&self, horizontal_offset: f32) -> f32 {
        (self.left - horizontal_offset)
            .max(horizontal_offset - self.right)
            .max(0.0)
    }

    fn nearest_position(&self, horizontal_offset: f32) -> usize {
        let in_left_half = horizontal_offset < (self.left + self.right) / 2.0;
        if in_left_half == self.right_to_left {
            self.range.end
        } else {
            self.range.start
        }
    }
}

struct Line {
    range: Range<usize>,
    width: f32,
    cells: Vec<Cell>,
}

struct Paragraph {
    start: usize,
    first_line: usize,
    lines: Vec<Line>,
}

pub(crate) struct TextLayout {
    buffer: Buffer,
    style: TextStyle,
    paragraphs: Vec<Paragraph>,
    page_height: f32,
}

impl TextLayout {
    pub(crate) fn new(style: &TextStyle) -> TextLayout {
        TextLayout {
            buffer: Buffer::new_empty(style.to_metrics()),
            style: *style,
            paragraphs: Vec::new(),
            page_height: 0.0,
        }
    }

    pub(crate) fn set_page_height(&mut self, page_height: f32) {
        self.page_height = page_height;
    }

    pub(crate) fn update(
        &mut self,
        font_system: &mut FontSystem,
        text: &str,
        style: &TextStyle,
        width: Option<f32>,
    ) {
        self.style = *style;
        self.buffer.set_metrics(style.to_metrics());
        self.buffer.set_size(width, None);
        let texts: Vec<&str> = text.split('\n').collect();
        let attributes = AttrsList::new(&style.to_attributes());
        let new_line = |text: &&str| {
            BufferLine::new(*text, LineEnding::Lf, attributes.clone(), Shaping::Advanced)
        };
        self.buffer.lines = texts.iter().map(new_line).collect();
        for line in 0..texts.len() {
            self.buffer.line_layout(font_system, line);
        }
        self.paragraphs = self.buffer.lines.iter().map(paragraph).collect();

        let mut start = 0;
        let mut first_line = 0;
        for (paragraph, text) in self.paragraphs.iter_mut().zip(texts) {
            paragraph.start = start;
            paragraph.first_line = first_line;
            start += text.len() + 1;
            first_line += paragraph.lines.len();
        }
    }

    pub(crate) fn size(&self) -> Size {
        let lines = self.paragraphs.iter().flat_map(|part| &part.lines);
        Size {
            width: lines.map(|line| line.width).fold(0.0, f32::max),
            height: self.count() as f32 * self.style.line_height,
        }
    }

    pub(crate) fn hit(&self, point: Point) -> (usize, CaretSide) {
        let last = self.count().saturating_sub(1);
        let line = ((point.y / self.style.line_height).max(0.0) as usize).min(last);
        let position = self.position_at(line, point.x);
        let range = self.range(line);
        let side = if position == range.end && !range.is_empty() {
            CaretSide::LineEnd
        } else {
            CaretSide::LineStart
        };
        (position, side)
    }

    fn line(&self, line: usize) -> Option<(&Paragraph, &Line)> {
        let after = self
            .paragraphs
            .partition_point(|paragraph| paragraph.first_line <= line);
        let paragraph = self.paragraphs.get(after.checked_sub(1)?)?;
        let line = paragraph.lines.get(line - paragraph.first_line)?;
        Some((paragraph, line))
    }
}

impl TextLines for TextLayout {
    fn count(&self) -> usize {
        self.paragraphs
            .last()
            .map_or(0, |last| last.first_line + last.lines.len())
    }

    fn range(&self, line: usize) -> Range<usize> {
        self.line(line).map_or(0..0, |(paragraph, line)| {
            paragraph.start + line.range.start..paragraph.start + line.range.end
        })
    }

    fn horizontal_offset(&self, line: usize, position: usize) -> f32 {
        let Some((paragraph, line)) = self.line(line) else {
            return 0.0;
        };
        let position = position.saturating_sub(paragraph.start);
        match line.cells.iter().find(|cell| cell.range.end > position) {
            Some(cell) => cell.leading_edge(),
            None => line.cells.last().map_or(0.0, Cell::trailing_edge),
        }
    }

    fn position_at(&self, line: usize, horizontal_offset: f32) -> usize {
        let Some((paragraph, line)) = self.line(line) else {
            return 0;
        };
        let nearest = line
            .cells
            .iter()
            .filter(|cell| cell.right > cell.left)
            .min_by(|first, second| {
                let distance = |cell: &Cell| cell.distance(horizontal_offset);
                distance(first).total_cmp(&distance(second))
            });
        paragraph.start
            + nearest.map_or(line.range.start, |cell| {
                cell.nearest_position(horizontal_offset)
            })
    }

    fn lines_per_page(&self) -> usize {
        (self.page_height / self.style.line_height) as usize
    }
}

fn paragraph(line: &BufferLine) -> Paragraph {
    let text = line.text();
    let layout = line.layout_opt().map_or(&[][..], Vec::as_slice);
    let starts: Vec<usize> = layout
        .iter()
        .enumerate()
        .map(|(index, line)| {
            let starts = line.glyphs.iter().map(|glyph| glyph.start);
            if index == 0 {
                0
            } else {
                starts.min().unwrap_or(text.len())
            }
        })
        .collect();
    let lines = layout.iter().enumerate().map(|(index, line)| {
        let end = starts.get(index + 1).copied().unwrap_or(text.len());
        laid_out_line(text, starts[index]..end, line)
    });
    Paragraph {
        start: 0,
        first_line: 0,
        lines: lines.collect(),
    }
}

fn laid_out_line(text: &str, range: Range<usize>, line: &LayoutLine) -> Line {
    let graphemes = text[range.clone()].grapheme_indices(true);
    let mut cells: Vec<(Range<usize>, Option<Cell>)> = graphemes
        .map(|(index, grapheme)| {
            let start = range.start + index;
            (start..start + grapheme.len(), None)
        })
        .collect();
    let same_cluster = |first: &LayoutGlyph, second: &LayoutGlyph| {
        first.start == second.start && first.end == second.end
    };
    for cluster in line.glyphs.chunk_by(same_cluster) {
        let glyph = &cluster[0];
        let first = cells.partition_point(|(range, _)| range.end <= glyph.start);
        let end = cells.partition_point(|(range, _)| range.start < glyph.end);
        let left = cluster.iter().map(|glyph| glyph.x).fold(f32::MAX, f32::min);
        let right = cluster
            .iter()
            .map(|glyph| glyph.x + glyph.w)
            .fold(f32::MIN, f32::max);
        let right_to_left = glyph.level.is_rtl();
        let count = end.saturating_sub(first);
        let width = (right - left) / count.max(1) as f32;
        for (index, (range, cell)) in cells[first..first + count].iter_mut().enumerate() {
            let column = if right_to_left {
                count - 1 - index
            } else {
                index
            };
            let part_left = left + width * column as f32;
            let part_right = part_left + width;
            let cell = cell.get_or_insert_with(|| Cell {
                range: range.clone(),
                left: part_left,
                right: part_right,
                right_to_left,
            });
            cell.left = cell.left.min(part_left);
            cell.right = cell.right.max(part_right);
        }
    }

    let first = cells.iter().find_map(|(_, cell)| cell.as_ref());
    let mut edge = first.map_or(0.0, Cell::leading_edge);
    let mut right_to_left = first.is_some_and(|cell| cell.right_to_left);
    let cells = cells
        .into_iter()
        .map(|(range, cell)| {
            let cell = cell.unwrap_or(Cell {
                range,
                left: edge,
                right: edge,
                right_to_left,
            });
            edge = cell.trailing_edge();
            right_to_left = cell.right_to_left;
            cell
        })
        .collect();
    Line {
        range,
        width: line.w,
        cells,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text_edit::{LineMovement, TextEdit};

    const MIXED: &str = "ab \u{5d0}\u{5d1}\u{5d2} cd";

    fn fonts() -> FontSystem {
        let mut fonts = glyphon::fontdb::Database::new();
        fonts.load_font_data(include_bytes!("../../assets/fonts/Geist-Regular.ttf").to_vec());
        FontSystem::new_with_locale_and_db(String::from("en-US"), fonts)
    }

    fn layout(text: &str, width: Option<f32>) -> TextLayout {
        let style = TextStyle::new();
        let mut layout = TextLayout::new(&style);
        layout.update(&mut fonts(), text, &style, width);
        layout
    }

    #[test]
    fn wrapped_lines_cover_the_whole_text_without_gaps() {
        let text = "several words that wrap\n\nand anextremelylongwordwithoutspaces";
        let layout = layout(text, Some(80.0));
        let mut expected_start = 0;
        for line in 0..layout.count() {
            let range = layout.range(line);
            assert_eq!(range.start, expected_start);
            let breaks_here = text[range.end..].starts_with('\n');
            expected_start = range.end + usize::from(breaks_here);
        }
        assert_eq!(expected_start, text.len());
        assert!(layout.count() > 6);
        assert!(layout.size().width <= 80.0);
        assert_eq!(layout.size().height, layout.count() as f32 * 20.0);
    }

    #[test]
    fn every_caret_position_can_be_hit_where_it_is_drawn() {
        let text = format!("office e\u{301}t\u{e9} {MIXED}\n\n{MIXED} and more words");
        let layout = layout(&text, Some(90.0));
        for line in 0..layout.count() {
            let range = layout.range(line);
            for (index, _) in text[range.clone()].trim_end().grapheme_indices(true) {
                let position = range.start + index;
                let offset = layout.horizontal_offset(line, position);
                let hits = [-0.1, 0.1].map(|nudge| layout.position_at(line, offset + nudge));
                assert!(hits.contains(&position), "{position} was hit as {hits:?}");
            }
        }
    }

    #[test]
    fn right_to_left_letters_run_leftwards_inside_a_left_to_right_line() {
        let layout = layout(MIXED, None);
        let offsets = [0, 1, 3, 5, 7, 10].map(|position| layout.horizontal_offset(0, position));
        let [a, b, first, second, third, c] = offsets;

        assert!(a < b && b < third && third < second && second < first && first < c);
    }

    #[test]
    fn a_click_past_a_wrapped_line_stays_on_that_line() {
        let layout = layout("anextremelylongwordwithoutspaces", Some(80.0));
        let end = layout.range(0).end;

        let after_first = layout.hit(Point { x: 500.0, y: 5.0 });
        let before_second = layout.hit(Point { x: -5.0, y: 25.0 });
        assert_eq!(after_first, (end, CaretSide::LineEnd));
        assert_eq!(before_second, (end, CaretSide::LineStart));

        let below = layout.hit(Point { x: 500.0, y: 900.0 });
        assert_eq!(below.0, "anextremelylongwordwithoutspaces".len());
    }

    #[test]
    fn line_movement_follows_the_real_wrapping() {
        let text = "several words that wrap here";
        let mut layout = layout(text, Some(80.0));
        layout.set_page_height(45.0);
        let mut edit = TextEdit::new(text);
        edit.select(0, 0);

        edit.move_by_lines(LineMovement::Down, false, &layout);
        assert_eq!(edit.caret(), layout.range(1).start);
        edit.move_by_lines(LineMovement::End, false, &layout);
        assert_eq!(edit.line(&layout), 1);
        edit.move_by_lines(LineMovement::Up, false, &layout);
        assert_eq!(edit.line(&layout), 0);
        edit.move_by_lines(LineMovement::PageDown, false, &layout);
        assert_eq!(edit.line(&layout), 2);
    }
}
