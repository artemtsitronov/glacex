use std::ops::{Deref, DerefMut, Range};
use std::sync::Arc;

use glyphon::cosmic_text::LineEnding;
use glyphon::{AttrsList, Buffer, BufferLine, FontSystem, LayoutGlyph, LayoutLine, Shaping, Wrap};
use unicode_segmentation::UnicodeSegmentation;

use crate::geometry::{Point, Rect, Size};
use crate::text::TextStyle;
use crate::text_edit::{CaretSide, HorizontalDirection, TextLines};

const SELECTED_LINE_BREAK_WIDTH: f32 = 0.3;
const BULLET: &str = "\u{2022}";

#[derive(Clone, Debug, PartialEq)]
struct Cell {
    range: Range<usize>,
    left: f32,
    right: f32,
    right_to_left: bool,
}

impl Cell {
    fn edge(&self, side: CaretSide) -> f32 {
        if self.is_right_edge(side) {
            self.right
        } else {
            self.left
        }
    }

    fn is_right_edge(&self, side: CaretSide) -> bool {
        (side == CaretSide::Previous) != self.right_to_left
    }

    fn position_on(&self, direction: HorizontalDirection) -> (usize, CaretSide) {
        if (direction == HorizontalDirection::Right) == self.right_to_left {
            (self.range.start, CaretSide::Next)
        } else {
            (self.range.end, CaretSide::Previous)
        }
    }

    fn distance(&self, horizontal_offset: f32) -> f32 {
        (self.left - horizontal_offset)
            .max(horizontal_offset - self.right)
            .max(0.0)
    }

    fn nearest_position(&self, horizontal_offset: f32) -> (usize, CaretSide) {
        self.position_on(if horizontal_offset < (self.left + self.right) / 2.0 {
            HorizontalDirection::Left
        } else {
            HorizontalDirection::Right
        })
    }
}

struct Line {
    range: Range<usize>,
    width: f32,
    cells: Vec<Cell>,
}

impl Line {
    fn cell_beside(&self, position: usize, side: CaretSide) -> Option<(&Cell, CaretSide)> {
        let before = self.cells.iter().find(|cell| cell.range.end == position);
        let after = self.cells.iter().find(|cell| cell.range.end > position);
        let before = before.map(|cell| (cell, CaretSide::Previous));
        let after = after.map(|cell| (cell, CaretSide::Next));
        match side {
            CaretSide::Previous => before.or(after),
            CaretSide::Next => after.or(before),
        }
    }

    fn cells_from_the_left(&self) -> Vec<&Cell> {
        let mut cells: Vec<&Cell> = self.cells.iter().collect();
        cells.sort_by(|first, second| {
            let middle = |cell: &Cell| cell.left + cell.right;
            let in_text_order = first.range.start.cmp(&second.range.start);
            middle(first)
                .total_cmp(&middle(second))
                .then(if first.right_to_left {
                    in_text_order.reverse()
                } else {
                    in_text_order
                })
        });
        cells
    }
}

struct Paragraph {
    start: usize,
    right_to_left: bool,
    first_line: usize,
    lines: Vec<Line>,
}

struct SharedBuffer(Arc<Buffer>);

impl Deref for SharedBuffer {
    type Target = Buffer;

    fn deref(&self) -> &Buffer {
        &self.0
    }
}

impl DerefMut for SharedBuffer {
    fn deref_mut(&mut self) -> &mut Buffer {
        Arc::make_mut(&mut self.0)
    }
}

#[cfg(feature = "accessibility")]
#[derive(Clone, Debug)]
pub(crate) struct LaidOutCharacter {
    pub(crate) start: usize,
    pub(crate) left: f32,
    pub(crate) right: f32,
    pub(crate) right_to_left: bool,
}

pub(crate) struct TextLayout {
    buffer: SharedBuffer,
    style: TextStyle,
    paragraphs: Vec<Paragraph>,
    page_height: f32,
    masked: bool,
    #[cfg(feature = "accessibility")]
    revision: u64,
}

impl TextLayout {
    pub(crate) fn new(style: &TextStyle) -> TextLayout {
        TextLayout {
            buffer: SharedBuffer(Arc::new(Buffer::new_empty(style.to_metrics()))),
            style: *style,
            paragraphs: Vec::new(),
            page_height: 0.0,
            masked: false,
            #[cfg(feature = "accessibility")]
            revision: 0,
        }
    }

    pub(crate) fn set_masked(&mut self, masked: bool) {
        if self.masked != masked {
            self.masked = masked;
            self.buffer.lines.clear();
            self.paragraphs.clear();
        }
    }

    pub(crate) fn set_page_height(&mut self, page_height: f32) {
        self.page_height = page_height;
    }

    pub(crate) fn refresh(&mut self, font_system: &mut FontSystem, text: &str) {
        let style = self.style;
        let (width, _) = self.buffer.size();
        self.update(font_system, text, &style, width);
    }

    pub(crate) fn update(
        &mut self,
        font_system: &mut FontSystem,
        text: &str,
        style: &TextStyle,
        width: Option<f32>,
    ) {
        if !self.style.has_same_shape(style) {
            self.buffer.lines.clear();
            self.paragraphs.clear();
            self.buffer.set_metrics(style.to_metrics());
        }
        self.style = *style;

        let bullets = self.masked.then(|| masked(text));
        let texts: Vec<&str> = match &bullets {
            Some(bullets) => vec![bullets],
            None => text.split('\n').collect(),
        };
        let lines = &mut self.buffer.lines;
        let shorter = lines.len().min(texts.len());
        let same = |(line, text): &(&BufferLine, &&str)| line.text() == **text;
        let before = lines.iter().zip(&texts).take_while(same).count();
        let after = lines.iter().rev().zip(texts.iter().rev());
        let after = after.take_while(same).count().min(shorter - before);
        let replaced = before..lines.len() - after;
        let inserted = before..texts.len() - after;

        #[cfg(feature = "accessibility")]
        let is_changed = !(replaced.is_empty() && inserted.is_empty());
        let attributes = AttrsList::new(&style.to_attributes());
        lines.splice(
            replaced.clone(),
            texts[inserted.clone()].iter().map(|text| {
                BufferLine::new(*text, LineEnding::Lf, attributes.clone(), Shaping::Advanced)
            }),
        );
        let old_width = self.buffer.size().0;
        self.buffer.set_size(width, None);
        let rewrapped = self.buffer.size().0 != old_width;
        #[cfg(feature = "accessibility")]
        {
            self.revision += u64::from(is_changed || rewrapped);
        }
        self.buffer.shape_until_scroll(font_system, false);
        for line in inserted.clone() {
            self.buffer.line_layout(font_system, line);
        }

        let laid_out = if rewrapped {
            0..self.buffer.lines.len()
        } else {
            inserted.clone()
        };
        for line in laid_out {
            self.restore_lost_glyphs(font_system, line);
        }

        let lines = &self.buffer.lines;
        if rewrapped || self.masked {
            self.paragraphs = lines.iter().map(paragraph).collect();
        } else {
            self.paragraphs
                .splice(replaced, lines[inserted].iter().map(paragraph));
        }
        let mut start = 0;
        let mut first_line = 0;
        let lines = &self.buffer.lines;
        let mut right_to_left = lines.iter().find_map(own_direction).unwrap_or(false);
        for ((paragraph, line), text) in self.paragraphs.iter_mut().zip(lines).zip(texts) {
            right_to_left = own_direction(line).unwrap_or(right_to_left);
            paragraph.right_to_left = right_to_left;
            paragraph.start = start;
            paragraph.first_line = first_line;
            start += text.len() + 1;
            first_line += paragraph.lines.len();
        }
        if self.masked {
            self.map_bullets_to(text);
        }
    }

    fn map_bullets_to(&mut self, text: &str) {
        let mut starts: Vec<usize> = text
            .grapheme_indices(true)
            .map(|(start, _)| start)
            .collect();
        starts.push(text.len());
        let mapped = |range: &Range<usize>| {
            starts[range.start / BULLET.len()]..starts[range.end / BULLET.len()]
        };
        let lines = self.paragraphs.iter_mut().flat_map(|part| &mut part.lines);
        for line in lines {
            line.range = mapped(&line.range);
            for cell in &mut line.cells {
                cell.range = mapped(&cell.range);
            }
        }
    }

    fn restore_lost_glyphs(&mut self, font_system: &mut FontSystem, line: usize) {
        let (width, _) = self.buffer.size();
        let (ellipsize, monospace_width) = (self.buffer.ellipsize(), self.buffer.monospace_width());
        let (tab_width, hinting) = (self.buffer.tab_width(), self.buffer.hinting());
        let line = &mut self.buffer.lines[line];
        let is_lost = |part: &LayoutLine| part.glyphs.is_empty() && part.w > 0.0;
        if line
            .layout_opt()
            .is_some_and(|parts| parts.iter().any(is_lost))
        {
            line.reset_layout();
            line.layout(
                font_system,
                self.style.font_size,
                width,
                Wrap::Word,
                ellipsize,
                monospace_width,
                tab_width,
                hinting,
            );
        }
    }

    pub(crate) fn size(&self) -> Size {
        let lines = self.paragraphs.iter().flat_map(|part| &part.lines);
        Size {
            width: lines.map(|line| line.width).fold(0.0, f32::max),
            height: self.count() as f32 * self.style.line_height,
        }
    }

    #[cfg(feature = "accessibility")]
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    #[cfg(feature = "accessibility")]
    pub(crate) fn line_height(&self) -> f32 {
        self.style.line_height
    }

    #[cfg(feature = "accessibility")]
    pub(crate) fn characters_on(&self, line: usize) -> impl Iterator<Item = LaidOutCharacter> {
        self.line(line).into_iter().flat_map(|(paragraph, line)| {
            line.cells.iter().map(|cell| LaidOutCharacter {
                start: paragraph.start + cell.range.start,
                left: cell.left,
                right: cell.right,
                right_to_left: cell.right_to_left,
            })
        })
    }

    pub(crate) fn buffer(&self) -> Arc<Buffer> {
        self.buffer.0.clone()
    }

    pub(crate) fn font_size(&self) -> f32 {
        self.style.font_size
    }

    pub(crate) fn baseline(&self) -> f32 {
        let line = self.buffer.layout_runs().next();
        line.map_or(self.style.line_height, |line| line.line_y)
    }

    pub(crate) fn hit(&self, point: Point) -> (usize, CaretSide) {
        let last = self.count().saturating_sub(1);
        let line = ((point.y / self.style.line_height).max(0.0) as usize).min(last);
        self.position_at(line, point.x)
    }

    pub(crate) fn selection_rects(&self, selection: Range<usize>) -> Vec<Rect> {
        self.selection_rects_on(selection, 0..self.count())
    }

    pub(crate) fn selection_rects_on(
        &self,
        selection: Range<usize>,
        shown: Range<usize>,
    ) -> Vec<Rect> {
        let mut rects = Vec::new();
        let first = self.paragraphs.partition_point(|paragraph| {
            let next_line = paragraph.first_line + paragraph.lines.len();
            next_line <= shown.start
        });
        let paragraphs = self.paragraphs[first..]
            .iter()
            .take_while(|paragraph| paragraph.first_line < shown.end);
        for paragraph in paragraphs {
            for (index, line) in paragraph.lines.iter().enumerate() {
                if !shown.contains(&(paragraph.first_line + index)) {
                    continue;
                }
                let start = paragraph.start + line.range.start;
                let end = paragraph.start + line.range.end;
                if selection.end <= start || selection.start > end {
                    continue;
                }
                let mut spans: Vec<(f32, f32)> = line
                    .cells
                    .iter()
                    .filter(|cell| {
                        paragraph.start + cell.range.start < selection.end
                            && paragraph.start + cell.range.end > selection.start
                    })
                    .map(|cell| (cell.left, cell.right))
                    .collect();
                if index + 1 == paragraph.lines.len() && selection.end > end {
                    let width = self.style.font_size * SELECTED_LINE_BREAK_WIDTH;
                    spans.push(match line.cells.last() {
                        Some(cell) if cell.right_to_left => (cell.left - width, cell.left),
                        Some(cell) => (cell.right, cell.right + width),
                        None => {
                            let edge = self.empty_line_edge(paragraph);
                            let left = (edge - width).max(0.0);
                            (left, left + width)
                        }
                    });
                }
                let top = (paragraph.first_line + index) as f32 * self.style.line_height;
                rects.extend(joined(spans).map(|(left, right)| Rect {
                    origin: Point { x: left, y: top },
                    size: Size {
                        width: right - left,
                        height: self.style.line_height,
                    },
                }));
            }
        }
        rects
    }

    fn empty_line_edge(&self, paragraph: &Paragraph) -> f32 {
        let (width, _) = self.buffer.size();
        width
            .filter(|_| paragraph.right_to_left)
            .unwrap_or_default()
    }

    fn entry(&self, line: usize, forward: bool) -> Option<(usize, CaretSide)> {
        let (paragraph, line) = self.line(line)?;
        let cells = line.cells_from_the_left();
        let outer = if forward != paragraph.right_to_left {
            let first = cells.first();
            first.map(|cell| cell.position_on(HorizontalDirection::Left))
        } else {
            let last = cells.last();
            last.map(|cell| cell.position_on(HorizontalDirection::Right))
        };
        let (position, side) = outer.unwrap_or((line.range.start, CaretSide::Next));
        Some((paragraph.start + position, side))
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

    fn is_right_to_left(&self, line: usize) -> bool {
        self.line(line)
            .is_some_and(|(paragraph, _)| paragraph.right_to_left)
    }

    fn horizontal_offset(&self, line: usize, position: usize, side: CaretSide) -> f32 {
        let Some((paragraph, line)) = self.line(line) else {
            return 0.0;
        };
        let position = position.saturating_sub(paragraph.start);
        line.cell_beside(position, side)
            .map_or(self.empty_line_edge(paragraph), |(cell, side)| {
                cell.edge(side)
            })
    }

    fn position_at(&self, line: usize, horizontal_offset: f32) -> (usize, CaretSide) {
        let Some((paragraph, line)) = self.line(line) else {
            return (0, CaretSide::Next);
        };
        let nearest = line
            .cells
            .iter()
            .filter(|cell| cell.right > cell.left)
            .min_by(|first, second| {
                let distance = |cell: &Cell| cell.distance(horizontal_offset);
                distance(first).total_cmp(&distance(second))
            });
        let (position, side) = nearest.map_or((line.range.start, CaretSide::Next), |cell| {
            cell.nearest_position(horizontal_offset)
        });
        (paragraph.start + position, side)
    }

    fn position_beside(
        &self,
        line: usize,
        position: usize,
        side: CaretSide,
        direction: HorizontalDirection,
    ) -> (usize, CaretSide) {
        let Some((paragraph, laid_out)) = self.line(line) else {
            return (position, side);
        };
        let to_the_right = direction == HorizontalDirection::Right;
        let forward = to_the_right != paragraph.right_to_left;
        let cells = laid_out.cells_from_the_left();
        let cells_on_the_left = laid_out
            .cell_beside(position - paragraph.start, side)
            .and_then(|(cell, side)| {
                let index = cells.iter().position(|other| other.range == cell.range)?;
                Some(index + usize::from(cell.is_right_edge(side)))
            })
            .unwrap_or(0);
        let crossed = if to_the_right {
            cells.get(cells_on_the_left..).unwrap_or_default()
        } else {
            &cells[..cells_on_the_left]
        };
        let next = if to_the_right {
            crossed.first()
        } else {
            crossed.last()
        };
        if let Some(cell) = next {
            let (reached, side) = cell.position_on(direction);
            let reached = paragraph.start + reached;
            let next_line = if crossed.len() == 1 && forward {
                self.entry(line + 1, true)
            } else {
                None
            };
            return next_line
                .filter(|(entered, _)| *entered == reached)
                .unwrap_or((reached, side));
        }

        let target = if forward {
            Some(line + 1)
        } else {
            line.checked_sub(1)
        };
        let entered = target.and_then(|line| Some((line, self.entry(line, forward)?)));
        match entered {
            Some((line, (reached, side))) if reached == position => {
                self.position_beside(line, reached, side, direction)
            }
            Some((_, entered)) => entered,
            None => (position, side),
        }
    }

    fn lines_per_page(&self) -> usize {
        (self.page_height / self.style.line_height) as usize
    }
}

fn own_direction(line: &BufferLine) -> Option<bool> {
    let has_letters = line.text().contains(char::is_alphabetic);
    line.shape_opt()
        .filter(|_| has_letters)
        .map(|shape| shape.rtl)
}

pub(crate) fn masked(text: &str) -> String {
    BULLET.repeat(text.graphemes(true).count())
}

fn paragraph(line: &BufferLine) -> Paragraph {
    let text = line.text();
    let layout = line.layout_opt().map_or(&[][..], Vec::as_slice);
    let mut starts = vec![0; layout.len()];
    let mut next_start = text.len();
    for (start, line) in starts.iter_mut().zip(layout).skip(1).rev() {
        let first = line.glyphs.iter().map(|glyph| glyph.start).min();
        next_start = first.map_or(next_start, |first| first.min(next_start));
        *start = next_start;
    }
    let lines = layout.iter().enumerate().map(|(index, line)| {
        let end = starts.get(index + 1).copied().unwrap_or(text.len());
        laid_out_line(text, starts[index]..end, line)
    });
    Paragraph {
        start: 0,
        right_to_left: false,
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
    let mut edge = first.map_or(0.0, |cell| cell.edge(CaretSide::Next));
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
            edge = cell.edge(CaretSide::Previous);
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

fn joined(mut spans: Vec<(f32, f32)>) -> impl Iterator<Item = (f32, f32)> {
    spans.sort_by(|first, second| first.0.total_cmp(&second.0));
    let mut joined: Vec<(f32, f32)> = Vec::new();
    for (left, right) in spans {
        match joined.last_mut() {
            Some(last) if left <= last.1 + 0.01 => last.1 = last.1.max(right),
            _ => joined.push((left, right)),
        }
    }
    joined.into_iter().filter(|(left, right)| right > left)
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
    fn an_empty_line_after_right_to_left_text_starts_on_the_right() {
        let layout = layout("\u{5d0}\u{5d1}\n\nab", Some(80.0));
        let edge = |line| layout.horizontal_offset(line, layout.range(line).start, CaretSide::Next);
        assert_eq!((edge(0), edge(1), edge(2)), (80.0, 80.0, 0.0));
    }

    #[test]
    fn a_long_word_against_the_paragraph_direction_keeps_every_letter() {
        let text = "\u{5d0}.W1 longword";
        let mut layout = layout(text, Some(60.0));
        for width in 20..80 {
            layout.update(&mut fonts(), text, &TextStyle::new(), Some(width as f32));
            let lines = layout.paragraphs[0].lines.iter();
            let drawn = lines
                .flat_map(|line| &line.cells)
                .filter(|cell| cell.right > cell.left)
                .map(|cell| &text[cell.range.clone()])
                .filter(|letter| *letter != " ");
            assert_eq!(drawn.collect::<String>(), text.replace(' ', ""));
        }
    }

    #[test]
    fn every_caret_position_can_be_hit_where_it_is_drawn() {
        let text = format!("office e\u{301}t\u{e9} {MIXED}\n\n{MIXED} and more words");
        let layout = layout(&text, Some(90.0));
        for line in 0..layout.count() {
            let range = layout.range(line);
            for (index, _) in text[range.clone()].trim_end().grapheme_indices(true) {
                let position = range.start + index;
                let offset = layout.horizontal_offset(line, position, CaretSide::Next);
                let hits = [-0.1, 0.1].map(|nudge| layout.position_at(line, offset + nudge).0);
                assert!(hits.contains(&position), "{position} was hit as {hits:?}");
            }
        }
    }

    #[test]
    fn right_to_left_letters_run_leftwards_inside_a_left_to_right_line() {
        let layout = layout(MIXED, None);
        let offsets = [0, 1, 3, 5, 7, 10]
            .map(|position| layout.horizontal_offset(0, position, CaretSide::Next));
        let [a, b, first, second, third, c] = offsets;

        assert!(a < b && b < third && third < second && second < first && first < c);
    }

    #[test]
    fn a_click_past_a_wrapped_line_stays_on_that_line() {
        let layout = layout("anextremelylongwordwithoutspaces", Some(80.0));
        let end = layout.range(0).end;

        let after_first = layout.hit(Point { x: 500.0, y: 5.0 });
        let before_second = layout.hit(Point { x: -5.0, y: 25.0 });
        assert_eq!(after_first, (end, CaretSide::Previous));
        assert_eq!(before_second, (end, CaretSide::Next));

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

    #[test]
    fn a_selection_across_a_direction_change_is_drawn_in_pieces() {
        let layout = layout(MIXED, None);
        let rects = layout.selection_rects(1..5);
        let offset = |position| layout.horizontal_offset(0, position, CaretSide::Next);

        assert_eq!(rects.len(), 2);
        assert_eq!(rects[0].x(), offset(1));
        assert_eq!(rects[1].x(), offset(5));
        assert_eq!(rects[1].right(), offset(3));
        assert_eq!(layout.selection_rects(0..MIXED.len()).len(), 1);
    }

    #[test]
    fn a_selected_line_break_is_visible_but_a_wrap_is_not() {
        let text = "one\n\nanextremelylongwordwithoutspaces";
        let layout = layout(text, Some(80.0));
        let rects = layout.selection_rects(3..text.len());

        assert_eq!(rects.len(), layout.count());
        assert!(rects[0].size.width > 0.0);
        assert!((rects[0].size.width - rects[1].size.width).abs() < 0.01);
        assert!(rects[2].right() <= 80.0);
        assert!(layout.selection_rects(3..3).is_empty());
    }

    #[test]
    fn updating_a_layout_gives_the_same_result_as_a_new_one() {
        let mut fonts = fonts();
        let style = TextStyle::new();
        let large = style.font_size(20.0);
        let mut updated = TextLayout::new(&style);
        for (text, style, width) in [
            ("one\ntwo\nthree", style, Some(80.0)),
            ("one\ntwo and a half that wraps\nthree", style, Some(80.0)),
            (
                "one\none\ntwo and a half that wraps\nthree",
                style,
                Some(80.0),
            ),
            ("one\nthree", style, Some(80.0)),
            ("one\nthree and more words", style, Some(50.0)),
            ("one\nthree and more words", large, Some(50.0)),
            ("three and more words", large, None),
            ("", large, None),
        ] {
            updated.update(&mut fonts, text, &style, width);
            let mut fresh = TextLayout::new(&style);
            fresh.update(&mut fonts, text, &style, width);

            assert_eq!(updated.count(), fresh.count());
            assert_eq!(updated.size(), fresh.size());
            for line in 0..fresh.count() {
                assert_eq!(updated.range(line), fresh.range(line));
                let cells = |layout: &TextLayout| layout.line(line).unwrap().1.cells.clone();
                assert_eq!(cells(&updated), cells(&fresh));
            }
        }
    }

    #[test]
    fn typing_in_one_paragraph_keeps_the_layout_of_the_others() {
        let mut fonts = fonts();
        let style = TextStyle::new();
        let mut layout = TextLayout::new(&style);
        layout.update(&mut fonts, "one\ntwo\nthree", &style, Some(80.0));
        for line in &mut layout.buffer.lines {
            line.set_metadata(1);
        }
        layout.update(&mut fonts, "one\ntwo!\nthree", &style, Some(80.0));

        let lines = layout.buffer.lines.iter();
        let kept: Vec<bool> = lines.map(|line| line.metadata().is_some()).collect();
        assert_eq!(kept, [true, false, true]);
    }

    fn walk(text: &str, width: f32, from: usize, direction: HorizontalDirection) -> Vec<usize> {
        let layout = layout(text, Some(width));
        let mut edit = TextEdit::new(text);
        edit.select(from, from);
        let mut positions = vec![edit.caret()];
        for _ in 0..text.len() * 2 {
            edit.move_beside(direction, false, &layout);
            if positions.last() == Some(&edit.caret()) {
                break;
            }
            positions.push(edit.caret());
        }
        positions
    }

    #[test]
    fn left_and_right_visit_every_character_once_across_wraps_and_paragraphs() {
        let english = "several words that wrap\n\nanextremelylongwordwithoutspaces";
        let hebrew = "\u{5d0}\u{5d1}\u{5d2} ".repeat(6);
        let hebrew = format!("\n{hebrew}\n\n{hebrew}");
        let every_position = |text: &str| -> Vec<usize> { (0..=text.len()).collect() };
        let hebrew_positions: Vec<usize> = hebrew
            .char_indices()
            .map(|(index, _)| index)
            .chain([hebrew.len()])
            .collect();
        let reversed =
            |positions: Vec<usize>| -> Vec<usize> { positions.into_iter().rev().collect() };

        for (text, forward, backward, positions) in [
            (
                english,
                HorizontalDirection::Right,
                HorizontalDirection::Left,
                every_position(english),
            ),
            (
                hebrew.as_str(),
                HorizontalDirection::Left,
                HorizontalDirection::Right,
                hebrew_positions,
            ),
        ] {
            assert_eq!(walk(text, 80.0, 0, forward), positions);
            assert_eq!(walk(text, 80.0, text.len(), backward), reversed(positions));
        }
    }

    #[test]
    fn right_moves_right_on_screen_through_mixed_directions() {
        let layout = layout(MIXED, None);
        let mut edit = TextEdit::new(MIXED);
        edit.select(0, 0);
        let mut offsets = Vec::new();
        for _ in 0..9 {
            edit.move_beside(HorizontalDirection::Right, false, &layout);
            offsets.push(layout.horizontal_offset(0, edit.caret(), edit.side()));
        }

        assert!(offsets.is_sorted_by(|first, second| first < second));
        assert_eq!(edit.caret(), MIXED.len());
        assert!((offsets[8] - layout.size().width).abs() < 0.01);
    }

    #[test]
    fn no_character_is_skipped_where_mixed_text_wraps() {
        let text = "ac c 1 c\u{5d2}\u{5d2} 11 .\u{5d1}\na.c bc";
        let layout = layout(text, Some(49.0));
        let mut edit = TextEdit::new(text);
        edit.select(0, 0);
        let mut steps = 0;
        loop {
            let before = (edit.caret(), edit.side());
            edit.move_beside(HorizontalDirection::Right, false, &layout);
            if (edit.caret(), edit.side()) == before {
                break;
            }
            steps += 1;
            assert!(steps < 100);
        }
        assert_eq!(edit.caret(), text.len());
        assert!(steps >= text.chars().count());
    }

    #[test]
    fn collapsing_a_selection_goes_to_the_side_of_the_arrow() {
        let layout = layout(MIXED, None);
        for (direction, expected) in [
            (HorizontalDirection::Left, 9),
            (HorizontalDirection::Right, 3),
        ] {
            let mut edit = TextEdit::new(MIXED);
            edit.select(3, 9);
            edit.move_beside(direction, false, &layout);
            assert_eq!(edit.caret(), expected);
        }
    }

    #[test]
    fn a_letter_typed_before_right_to_left_text_keeps_the_caret_beside_it() {
        let mut edit = TextEdit::new("a\u{5d0}\u{5d1}");
        edit.select(1, 1);
        edit.type_text("b");
        let layout = layout(edit.text(), None);

        let caret = layout.horizontal_offset(0, edit.caret(), edit.side());
        let end_of_line = layout.size().width;
        assert_eq!(edit.caret(), 2);
        assert!(caret > layout.horizontal_offset(0, 1, CaretSide::Next));
        assert!(caret < end_of_line);
        assert_eq!(layout.horizontal_offset(0, 2, CaretSide::Next), end_of_line);
    }
}
