use std::collections::VecDeque;
use std::ops::Range;
#[cfg(feature = "accessibility")]
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use glyphon::{Buffer, FontSystem};

#[cfg(feature = "accessibility")]
use crate::accessibility::{SpokenText, TextRuns};
use crate::advanced::KeyPress;
use crate::animation::{Fade, Motion, animate_towards};
use crate::clipboard::{Clipboard, ClipboardRead};
use crate::draw_queue::{ShapeElement, TextElement};
use crate::geometry::{MeasurablePath, Point, Rect, snap_to_device_pixel};
use crate::id::Id;
#[cfg(feature = "accessibility")]
use crate::input::TextRequest;
use crate::input::{
    CompositionEvent, EditCommand, FieldEvent, FieldInput, Key, KeyCommand, Platform, ScrollRoom,
    arrow_command, key_command,
};
use crate::layout::Edges;
use crate::render::{TextLayout, masked};
use crate::scrolling::offset_showing_with_margin;
use crate::style::{Border, Color, Fill, StateWeights};
use crate::text::TextStyle;
use crate::text_edit::{
    CaretSide, HorizontalDirection, LineMovement, SelectionUnit, TextEdit, TextLines, cleaned,
    line_of,
};
use crate::theme::Theme;

#[cfg(feature = "accessibility")]
use super::FindTextField;
use super::PaintContext;

pub(super) const NATURAL_WIDTH: f32 = 200.0;

const CARET_WIDTH: f32 = 2.0;
const CARET_MARGIN: f32 = 1.5;
const DRAG_SCROLL_RATE: f32 = 15.0;
const LONGEST_DRAG_STEP: f32 = 0.05;
const UNDERLINE_OFFSET: f32 = 0.12;
const UNDERLINE_THICKNESS: f32 = 0.07;
const BLINK_INTERVAL: Duration = Duration::from_millis(500);

pub(crate) struct EditContext<'a> {
    pub(crate) platform: Platform,
    pub(crate) font_system: &'a mut FontSystem,
    pub(crate) clipboard: &'a mut dyn Clipboard,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct FieldWheel {
    pub(crate) sideways: bool,
    pub(crate) delta: f32,
    pub(crate) precise: f32,
}

pub(crate) struct FieldLook {
    pub(crate) area: Rect,
    pub(crate) text_style: TextStyle,
    pub(crate) placeholder: String,
    pub(crate) placeholder_color: Color,
    pub(crate) password: bool,
    pub(crate) read_only: bool,
    pub(crate) max_length: Option<usize>,
    pub(crate) focused: bool,
    pub(crate) window_active: bool,
    pub(crate) wheel: FieldWheel,
    pub(crate) delta_time: f32,
    pub(crate) now: Instant,
    pub(crate) scale_factor: f32,
}

pub(crate) struct FieldView {
    pub(crate) text: TextElement,
    pub(crate) laid_out: Arc<Buffer>,
    pub(crate) selection: Vec<Rect>,
    pub(crate) underlines: Vec<Rect>,
    pub(crate) caret: Option<Rect>,
    pub(crate) composition_area: Rect,
    pub(crate) wake_after: Option<Duration>,
    pub(crate) scrolls: bool,
    pub(crate) room: Option<ScrollRoom>,
}

#[derive(Clone, Copy)]
pub(super) struct FieldColors {
    pub(super) selection: Color,
    pub(super) text: Color,
    pub(super) caret: Color,
}

impl FieldView {
    pub(super) fn draw(
        self,
        context: &mut PaintContext<'_>,
        field: Id,
        colors: FieldColors,
        takes_compositions: bool,
    ) {
        let selection = self.selection.into_iter();
        let underlines = self.underlines.into_iter();
        for (rect, color) in selection
            .map(|rect| (rect, colors.selection))
            .chain(underlines.map(|rect| (rect, colors.text)))
            .chain(self.caret.map(|rect| (rect, colors.caret)))
        {
            let path = MeasurablePath::rect(rect, [0.0; 4]);
            let mut shape = ShapeElement::new(path, Fill::Solid(color));
            shape.clip = Some(self.text.bounds);
            context.draw_shape(shape);
        }
        context.draw_laid_out_text(self.text, self.laid_out);
        if takes_compositions {
            context.set_composition_area(field, self.composition_area);
        }
        if self.scrolls {
            context.request_frame();
        }
        if let Some(delay) = self.wake_after {
            context.request_frame_in(delay);
        }
    }
}

#[cfg(feature = "accessibility")]
pub(super) fn report_text(context: &mut PaintContext<'_>, field: Id, find: FindTextField) {
    if context.accessibility.is_none() {
        return;
    }
    let text = find(context.store, field).and_then(TextField::spoken_text);
    if let Some((list, text)) = context.accessibility.as_mut().zip(text) {
        list.add_text(field, text);
    }
}

#[derive(Default)]
struct FieldMotion {
    hover: Fade,
    focus: Fade,
}

pub(super) fn spoken_name<'a>(label: &'a str, placeholder: &'a str) -> Option<&'a str> {
    [label, placeholder]
        .into_iter()
        .find(|name| !name.trim().is_empty())
}

pub(super) fn padding(theme: Theme) -> Edges {
    Edges {
        top: theme.metrics.control_pad_y,
        right: theme.metrics.field_pad_x,
        bottom: theme.metrics.control_pad_y,
        left: theme.metrics.field_pad_x,
    }
}

pub(super) fn state_weights(context: &mut PaintContext<'_>, rect: Rect) -> StateWeights {
    let interaction = context.interaction(rect);
    let disabled = context.is_disabled();
    let focused = context.is_focused();
    let delta_time = context.delta_time();
    let motion = context.state_or_init(FieldMotion::default);
    let hover = motion
        .hover
        .update(interaction.hovered(), delta_time, Motion::SNAPPY);
    let focus = motion.focus.update(focused, delta_time, Motion::SNAPPY);
    if !(motion.hover.is_settled() && motion.focus.is_settled()) {
        context.request_frame();
    }
    StateWeights::IDLE
        .hovered(hover)
        .focused(focus)
        .disabled(StateWeights::when(disabled))
}

pub(super) fn draw_box(context: &mut PaintContext<'_>, rect: Rect, fill: Fill, border: Border) {
    let radius = [context.theme().metrics.radius_sm; 4];
    context.outline_focus(
        rect.inflate(border.width),
        radius.map(|radius| radius + border.width),
    );
    let mut shape = ShapeElement::new(MeasurablePath::rect(rect, radius), fill);
    shape.border = border;
    context.draw_shape(shape);
}

pub(super) struct ShownText {
    text: String,
    style: TextStyle,
    preedit: Range<usize>,
    is_empty: bool,
}

pub(super) enum Scrolled {
    ToCaret(f32),
    ByDragging(f32),
}

struct ShownCaretSpan {
    line: usize,
    left: f32,
    right: f32,
}

struct Painted {
    area: Rect,
    origin: Point,
    max_scroll: f32,
}

#[derive(PartialEq)]
struct Revealed {
    ends: (usize, usize),
    side: CaretSide,
    revision: u64,
    composition: u64,
    focused: bool,
    sizes: [f32; 3],
}

type EditMark = (usize, usize, u64);

struct Drag {
    origin: Range<usize>,
    unit: SelectionUnit,
    pointer: Point,
    time: Instant,
    follows_wheel: bool,
    left_at: EditMark,
}

#[derive(Clone, Copy, PartialEq)]
struct ShownCaret {
    position: usize,
    side: CaretSide,
    revision: u64,
    composition: u64,
}

#[cfg(feature = "accessibility")]
struct Committed {
    replaced: Range<usize>,
    inserted_end: usize,
    revisions: [u64; 2],
}

#[derive(Clone)]
pub(crate) enum FieldStep {
    Input(FieldInput),
    Press(KeyPress),
}

impl FieldStep {
    fn is_drag(&self) -> bool {
        matches!(
            self,
            FieldStep::Input(FieldInput::Event(FieldEvent::Dragged(_)))
        )
    }

    fn is_paste(&self, platform: Platform) -> bool {
        let press = match self {
            FieldStep::Press(press) => press,
            FieldStep::Input(input) => return matches!(input, FieldInput::PrimaryPaste(_)),
        };
        press
            .key()
            .and_then(|key| key_command(platform, press.modifiers(), key))
            .is_some_and(|found| found.command == EditCommand::Paste)
    }
}

struct Paste {
    primary_at: Option<usize>,
    read: Option<ClipboardRead>,
}

pub(crate) struct TextField {
    edit: TextEdit,
    preedit: String,
    preedit_range: Option<Range<usize>>,
    composition: u64,
    layout: TextLayout,
    scroll: f32,
    scroll_target: f32,
    revealed: Option<Revealed>,
    placed_by_pointer: bool,
    painted: Option<Painted>,
    drag: Option<Drag>,
    drag_scrolls: bool,
    dragged_to: Option<f32>,
    is_selecting: bool,
    published: Option<String>,
    unpublished: Option<String>,
    shown_caret: Option<ShownCaret>,
    caret_solid_since: Option<Instant>,
    changed: bool,
    submitted: bool,
    cancelled: bool,
    #[cfg(feature = "accessibility")]
    spoken: Option<((u64, u64), SpokenText)>,
    #[cfg(feature = "accessibility")]
    committed: Option<Committed>,
    shown_position: Option<usize>,
    time: Option<Instant>,
    paste: Option<Paste>,
    held: VecDeque<FieldStep>,
}

impl Default for TextField {
    fn default() -> TextField {
        TextField {
            edit: TextEdit::default(),
            preedit: String::new(),
            preedit_range: None,
            composition: 0,
            layout: TextLayout::new(&TextStyle::new()),
            scroll: 0.0,
            scroll_target: 0.0,
            revealed: None,
            placed_by_pointer: false,
            painted: None,
            drag: None,
            drag_scrolls: false,
            dragged_to: None,
            is_selecting: false,
            published: None,
            unpublished: None,
            shown_caret: None,
            caret_solid_since: None,
            changed: false,
            submitted: false,
            cancelled: false,
            #[cfg(feature = "accessibility")]
            spoken: None,
            #[cfg(feature = "accessibility")]
            committed: None,
            shown_position: None,
            time: None,
            paste: None,
            held: VecDeque::new(),
        }
    }
}

impl TextField {
    pub(crate) fn new(text: &str, single_line: bool) -> TextField {
        let mut field = TextField::default();
        field.edit.set_single_line(single_line);
        field.edit.set_text(text);
        field
    }

    pub(crate) fn text(&self) -> &str {
        self.edit.text()
    }

    pub(crate) fn set_text(&mut self, text: &str) -> bool {
        self.placed_by_pointer = false;
        let text = cleaned(text, self.edit.is_single_line());
        let differs = text != self.edit.text();
        if differs {
            self.stop_waiting();
            self.edit.set_text(&text);
        }
        differs
    }

    pub(crate) fn caret(&self) -> usize {
        self.edit.caret()
    }

    pub(crate) fn selection(&self) -> Range<usize> {
        self.edit.selection()
    }

    pub(crate) fn select(&mut self, selection: Range<usize>) -> bool {
        self.placed_by_pointer = false;
        let before = (self.edit.anchor(), self.edit.caret());
        self.edit.select(selection.start, selection.end);
        before != (self.edit.anchor(), self.edit.caret())
    }

    fn lay_out(
        &mut self,
        font_system: &mut FontSystem,
        look: &FieldLook,
        width: Option<f32>,
    ) -> ShownText {
        self.edit.set_masked(look.password);
        self.edit.set_read_only(look.read_only);
        if look.read_only {
            self.preedit.clear();
        }
        self.edit.set_max_length(look.max_length);
        let (text, preedit) = self.shown_text();
        let is_empty = text.is_empty();
        let (text, style) = if is_empty {
            let placeholder = cleaned(&look.placeholder, self.edit.is_single_line());
            (placeholder, look.text_style.color(look.placeholder_color))
        } else {
            (text, look.text_style)
        };
        self.layout.set_masked(look.password && !is_empty);
        self.layout.update(font_system, &text, &style, width);
        let text = if look.password && !is_empty {
            masked(&text)
        } else {
            text
        };
        ShownText {
            text,
            style,
            preedit,
            is_empty,
        }
    }

    pub(super) fn lay_out_lines(
        &mut self,
        font_system: &mut FontSystem,
        look: &FieldLook,
        page_height: f32,
    ) -> (ShownText, f32) {
        let width = (look.area.size.width - CARET_WIDTH).max(0.0);
        let shown = self.lay_out(font_system, look, Some(width));
        self.layout.set_page_height(page_height);
        (shown, self.layout.size().height)
    }

    pub(super) fn view_lines(
        &mut self,
        shown: ShownText,
        look: &FieldLook,
        viewport: Rect,
    ) -> FieldView {
        let origin = look.area.origin;
        let line_height = shown.style.line_height;
        let line_at = |y: f32| ((y - origin.y) / line_height).max(0.0);
        let lines = line_at(viewport.y()) as usize..line_at(viewport.bottom()).ceil() as usize;
        let bounds = Rect::new(
            look.area.x(),
            viewport.y(),
            look.area.size.width,
            viewport.size.height,
        );
        self.painted = Some(Painted {
            area: bounds,
            origin,
            max_scroll: 0.0,
        });
        let caret = self.shown_caret_span(shown.preedit.start);
        let view = self.finish_view(shown, look, origin, bounds, lines, caret);
        FieldView {
            scrolls: std::mem::take(&mut self.drag_scrolls),
            ..view
        }
    }

    pub(super) fn set_vertical_scroll(&mut self, scroll: f32, max_scroll: f32) {
        self.jump_to(scroll);
        if let Some(painted) = &mut self.painted {
            painted.max_scroll = max_scroll;
        }
    }

    pub(super) fn follow_wheel(&mut self) {
        if let Some(drag) = &mut self.drag {
            drag.follows_wheel = true;
        }
    }

    pub(super) fn caret_rect(&self, shown: &ShownText, look: &FieldLook, offset: f32) -> Rect {
        let caret = self.revealed_span(shown);
        let line_height = shown.style.line_height;
        let top = look.area.y() + caret.line as f32 * line_height - offset;
        let left = look.area.x() + caret.left;
        Rect::new(left, top, CARET_WIDTH, line_height)
    }

    fn revealed_span(&self, shown: &ShownText) -> ShownCaretSpan {
        let Some(position) = self.shown_position else {
            return self.shown_caret_span(shown.preedit.start);
        };
        let line = line_of((position, CaretSide::Next), &self.layout);
        let offset = self
            .layout
            .horizontal_offset(line, position, CaretSide::Next);
        ShownCaretSpan {
            line,
            left: offset,
            right: offset,
        }
    }

    pub(super) fn finish_showing(&mut self) {
        self.shown_position = None;
    }

    pub(super) fn offset_showing_caret(
        &mut self,
        shown: &ShownText,
        look: &FieldLook,
        viewport: Rect,
        offset: f32,
    ) -> Option<Scrolled> {
        let text_height = self.layout.size().height;
        let padding = viewport.height() - look.area.height();
        let max_scroll = (text_height + padding - viewport.height()).max(0.0);
        let revealed = look.focused.then(|| Revealed {
            ends: (self.edit.anchor(), self.edit.caret()),
            side: self.edit.side(),
            revision: self.edit.revision(),
            composition: self.composition,
            focused: true,
            sizes: [look.area.width(), viewport.height(), text_height],
        });
        let changed = self.revealed != revealed;
        self.revealed = revealed;
        let placed_by_pointer = std::mem::take(&mut self.placed_by_pointer);
        if let Some(dragged_to) = self.dragged_to.take() {
            return Some(Scrolled::ByDragging(dragged_to.min(max_scroll)));
        }
        let follows_caret = look.focused && changed && !placed_by_pointer;
        if !follows_caret && self.shown_position.is_none() {
            return None;
        }
        let line_height = shown.style.line_height;
        let line = self.revealed_span(shown).line;
        let top = look.area.y() - viewport.y() + line as f32 * line_height;
        Some(Scrolled::ToCaret(offset_showing_with_margin(
            top,
            top + line_height,
            offset.clamp(0.0, max_scroll),
            viewport.height(),
            max_scroll,
            line_height.min(look.area.height() / 4.0),
        )))
    }

    pub(crate) fn view(&mut self, font_system: &mut FontSystem, look: &FieldLook) -> FieldView {
        let shown = self.lay_out(font_system, look, None);
        let is_empty = shown.is_empty;
        let area = look.area;
        let text_width = self.layout.size().width + CARET_WIDTH;
        let right_to_left = self.layout.is_right_to_left(0);
        let max_scroll = (text_width - area.size.width).max(0.0);
        let caret_span = self.shown_caret_span(shown.preedit.start);
        let (caret, caret_end) = (caret_span.left, caret_span.right);
        let drag_scrolls = std::mem::take(&mut self.drag_scrolls);
        let revealed = Revealed {
            ends: (self.edit.anchor(), self.edit.caret()),
            side: self.edit.side(),
            revision: self.edit.revision(),
            composition: self.composition,
            focused: look.focused,
            sizes: [area.size.width, text_width, 0.0],
        };
        if drag_scrolls {
            self.jump_to(self.scroll.min(max_scroll));
        } else if !look.focused {
            self.jump_to(if right_to_left { max_scroll } else { 0.0 });
            self.revealed = None;
        } else if self.revealed.as_ref() != Some(&revealed) {
            let end = caret_end + CARET_WIDTH;
            let width = area.size.width;
            let margin = if std::mem::take(&mut self.placed_by_pointer) {
                0.0
            } else {
                CARET_MARGIN * shown.style.font_size
            };
            self.jump_to(offset_showing_with_margin(
                caret,
                end,
                self.scroll,
                width,
                max_scroll,
                margin,
            ));
            self.revealed = Some(revealed);
        } else {
            self.turn_wheel(look, max_scroll, right_to_left);
        }
        let glides = self.scroll != self.scroll_target;
        let room = (look.focused && !is_empty).then(|| {
            let (left, right) = (self.scroll_target > 0.0, self.scroll_target < max_scroll);
            let (up, down) = if right_to_left {
                (right, left)
            } else {
                (left, right)
            };
            ScrollRoom {
                left,
                right,
                up,
                down,
            }
        });

        let start = if right_to_left {
            (area.size.width - text_width).max(0.0)
        } else {
            0.0
        };
        let line_height = shown.style.line_height;
        let snapped = |value: f32| snap_to_device_pixel(value, look.scale_factor);
        let origin = Point {
            x: snapped(area.x() + start - self.scroll),
            y: snapped(area.y() + (area.size.height - line_height) / 2.0),
        };
        self.painted = Some(Painted {
            area,
            origin,
            max_scroll,
        });
        let view = self.finish_view(shown, look, origin, area, 0..1, caret_span);
        FieldView {
            scrolls: drag_scrolls || glides,
            room,
            ..view
        }
    }

    fn finish_view(
        &mut self,
        shown: ShownText,
        look: &FieldLook,
        origin: Point,
        bounds: Rect,
        lines: Range<usize>,
        caret: ShownCaretSpan,
    ) -> FieldView {
        let ShownText {
            text,
            style,
            preedit,
            is_empty,
        } = shown;
        let line_height = style.line_height;
        let snapped = |value: f32| snap_to_device_pixel(value, look.scale_factor);
        let selection = if preedit.is_empty() {
            Some(self.edit.selection())
        } else {
            self.preedit_part(preedit.start)
        };
        let selection_is_empty = selection.as_ref().is_some_and(Range::is_empty);
        let caret_active = look.focused && look.window_active && selection_is_empty;
        let (shows_caret, wake_after) = if look.read_only {
            (caret_active, None)
        } else {
            self.blink(caret_active, look.now)
        };
        let clamped = |offset: f32| {
            let right = (bounds.right() - CARET_WIDTH).max(bounds.x());
            snapped(origin.x + offset).clamp(bounds.x(), right)
        };
        let (left, right) = (clamped(caret.left), clamped(caret.right));
        let mut top = origin.y + caret.line as f32 * line_height;
        let mut caret_left = snapped(origin.x + caret.left);
        if !self.edit.is_single_line() {
            top = snapped(top);
            caret_left = left;
        }
        let caret = Rect::new(caret_left, top, CARET_WIDTH, line_height);
        if !self.edit.is_single_line() {
            let lowest = (bounds.bottom() - line_height).max(bounds.y());
            top = top.clamp(bounds.y(), lowest);
        }
        let composition_area = Rect::new(left, top, right - left + CARET_WIDTH, line_height);
        let underlines = self.underlines(&preedit, look.scale_factor);
        let selection = match selection {
            Some(selection) if look.focused && !is_empty => {
                self.layout.selection_rects_on(selection, lines)
            }
            _ => Vec::new(),
        };
        FieldView {
            text: TextElement {
                text,
                style,
                position: origin,
                bounds,
            },
            laid_out: self.layout.buffer(),
            selection: selection
                .into_iter()
                .map(|rect| rect.translate(origin))
                .collect(),
            underlines: underlines
                .into_iter()
                .map(|rect| rect.translate(origin))
                .collect(),
            caret: shows_caret.then_some(caret),
            composition_area,
            wake_after,
            scrolls: false,
            room: None,
        }
    }

    #[cfg(feature = "accessibility")]
    fn spoken_text(&mut self) -> Option<SpokenText> {
        let origin = self.painted.as_ref()?.origin;
        if self.preedit.is_empty() {
            let revisions = (self.edit.revision(), self.layout.revision());
            let spoken = self.spoken.take();
            let runs = match spoken.filter(|(built_from, _)| *built_from == revisions) {
                Some((_, spoken)) => spoken.runs,
                None => {
                    let text = self.edit.text();
                    Rc::new(TextRuns::new(text, &self.layout, self.edit.is_masked()))
                }
            };
            let focus = (self.edit.caret(), self.edit.side());
            let anchor = if self.edit.anchor() == self.edit.caret() {
                focus
            } else {
                (self.edit.anchor(), CaretSide::Next)
            };
            let spoken = SpokenText {
                runs,
                anchor,
                focus,
                origin,
            };
            self.spoken = Some((revisions, spoken));
        }
        let (_, spoken) = self.spoken.as_ref()?;
        Some(SpokenText {
            origin,
            ..spoken.clone()
        })
    }

    fn shown_text(&self) -> (String, Range<usize>) {
        let mut text = self.edit.text().to_owned();
        let replaced = self.edit.selection();
        let start = replaced.start;
        if !self.preedit.is_empty() {
            text.replace_range(replaced, &self.preedit);
        }
        (text, start..start + self.preedit.len())
    }

    fn preedit_part(&self, start: usize) -> Option<Range<usize>> {
        let part = self.preedit_range.as_ref()?;
        Some(start + part.start..start + part.end)
    }

    fn shown_caret_span(&self, start: usize) -> ShownCaretSpan {
        let place = |position, side| {
            let line = line_of((position, side), &self.layout);
            (line, self.layout.horizontal_offset(line, position, side))
        };
        let at = |(line, offset)| ShownCaretSpan {
            line,
            left: offset,
            right: offset,
        };
        if self.preedit.is_empty() {
            return at(place(self.edit.caret(), self.edit.side()));
        }
        let end = start + self.preedit.len();
        let part = self.preedit_part(start).unwrap_or(end..end);
        let last = place(part.end, CaretSide::Previous);
        if part.is_empty() && part.start > start {
            return at(last);
        }
        let first = place(part.start, CaretSide::Next);
        if part.is_empty() {
            return at(first);
        }
        let (line, offset) = first;
        let other_end = if last.0 == line {
            last.1
        } else {
            let line_end = self.layout.range(line).end;
            self.layout
                .horizontal_offset(line, line_end, CaretSide::Previous)
        };
        ShownCaretSpan {
            line,
            left: offset.min(other_end),
            right: offset.max(other_end),
        }
    }

    fn underlines(&self, preedit: &Range<usize>, scale_factor: f32) -> Vec<Rect> {
        let font_size = self.layout.font_size();
        let pixels = |length: f32| (length * scale_factor).round().max(1.0) / scale_factor;
        let thin = pixels(font_size * UNDERLINE_THICKNESS);
        let top = pixels(self.layout.baseline() + font_size * UNDERLINE_OFFSET);
        let part = self
            .preedit_part(preedit.start)
            .unwrap_or(preedit.end..preedit.end);
        let pieces = [
            (preedit.start..part.start, thin),
            (part.clone(), 2.0 * thin),
            (part.end..preedit.end, thin),
        ];
        let mut underlines = Vec::new();
        for (piece, thickness) in pieces.into_iter().filter(|(piece, _)| !piece.is_empty()) {
            for rect in self.layout.selection_rects(piece) {
                let y = rect.y() + top;
                underlines.push(Rect::new(rect.x(), y, rect.size.width, thickness));
            }
        }
        underlines
    }

    fn jump_to(&mut self, scroll: f32) {
        self.scroll = scroll;
        self.scroll_target = scroll;
    }

    fn turn_wheel(&mut self, look: &FieldLook, max_scroll: f32, right_to_left: bool) {
        let FieldWheel {
            sideways,
            delta,
            precise,
        } = look.wheel;
        let direction = if right_to_left && !sideways {
            1.0
        } else {
            -1.0
        };
        let target = self.scroll_target + delta * direction;
        self.scroll_target = target.clamp(0.0, max_scroll);
        let shown = (self.scroll + precise * direction).clamp(0.0, max_scroll);
        self.scroll = if (shown - self.scroll_target).abs() * look.scale_factor < 0.5 {
            self.scroll_target
        } else {
            animate_towards(shown, self.scroll_target, look.delta_time, Motion::SNAPPY)
        };
    }

    fn blink(&mut self, active: bool, now: Instant) -> (bool, Option<Duration>) {
        let shown = active.then(|| ShownCaret {
            position: self.edit.caret(),
            side: self.edit.side(),
            revision: self.edit.revision(),
            composition: self.composition,
        });
        if self.shown_caret != shown {
            self.shown_caret = shown;
            self.caret_solid_since = Some(now);
        }
        if !active {
            return (false, None);
        }
        let since = *self.caret_solid_since.get_or_insert(now);
        let elapsed = now.saturating_duration_since(since).as_millis();
        let interval = BLINK_INTERVAL.as_millis();
        let left = interval - elapsed % interval;
        let is_visible = (elapsed / interval).is_multiple_of(2);
        (is_visible, Some(Duration::from_millis(left as u64)))
    }

    pub(crate) fn handle_event(
        &mut self,
        event: FieldEvent,
        font_system: &mut FontSystem,
        now: Instant,
    ) {
        self.placed_by_pointer = event != FieldEvent::TabbedInto;
        match event {
            FieldEvent::TabbedInto => {
                if self.edit.is_single_line() {
                    self.edit.select_all();
                }
            }
            FieldEvent::Pressed {
                position,
                click_count,
                extend,
            } => {
                refresh(&mut self.layout, &self.edit, font_system);
                let Some(target) = self.position_under(position) else {
                    return;
                };
                let unit = match click_count {
                    0 | 1 => SelectionUnit::Character,
                    2 => SelectionUnit::Word,
                    _ => SelectionUnit::Paragraph,
                };
                let origin = if extend {
                    self.edit.anchor()..self.edit.anchor()
                } else {
                    self.edit.unit_at(target, unit)
                };
                self.edit.select_units(origin.clone(), target, unit);
                self.is_selecting = true;
                self.drag = Some(Drag {
                    origin,
                    unit,
                    pointer: position,
                    time: now,
                    follows_wheel: false,
                    left_at: self.edit_mark(),
                });
            }
            FieldEvent::ScrollbarPressed => {}
            FieldEvent::Dragged(position) => self.drag_to(position, font_system, now),
        }
    }

    pub(crate) fn compose(&mut self, event: &CompositionEvent) {
        self.placed_by_pointer = false;
        self.composition += 1;
        match event {
            CompositionEvent::Preedit(text) => {
                self.preedit = cleaned(text, self.edit.is_single_line());
                self.preedit_range = Some(self.preedit.len()..self.preedit.len());
            }
            CompositionEvent::PreeditRange(range) => {
                let length = self.preedit.len();
                self.preedit_range = range.as_ref().map(|range| {
                    let end = range.end.min(length);
                    range.start.min(end)..end
                });
            }
            CompositionEvent::Committed(text) => {
                self.preedit.clear();
                self.commit(text);
            }
            CompositionEvent::Finished => {
                let text = std::mem::take(&mut self.preedit);
                self.commit(&text);
            }
        }
    }

    fn commit(&mut self, text: &str) {
        self.insert_with(self.edit.selection(), |edit| edit.type_text(text));
    }

    fn insert_with(&mut self, replaced: Range<usize>, insert: impl FnOnce(&mut TextEdit)) {
        #[cfg(not(feature = "accessibility"))]
        let _ = replaced;
        let revision = self.edit.revision();
        #[cfg(feature = "accessibility")]
        let length = self.edit.text().len();
        insert(&mut self.edit);
        self.changed |= self.edit.revision() != revision;
        #[cfg(feature = "accessibility")]
        if self.edit.revision() != revision {
            self.committed = Some(Committed {
                inserted_end: replaced.end + self.edit.text().len() - length,
                replaced,
                revisions: [revision, self.edit.revision()],
            });
        }
    }

    #[cfg(feature = "accessibility")]
    fn reported_position(&self, position: usize) -> usize {
        let reported = self.spoken.as_ref().map(|((revision, _), _)| *revision);
        let committed = self.committed.as_ref().filter(|committed| {
            reported == Some(committed.revisions[0])
                && self.edit.revision() == committed.revisions[1]
        });
        match committed {
            Some(committed)
                if position >= committed.replaced.end && position > committed.replaced.start =>
            {
                position - committed.replaced.end + committed.inserted_end
            }
            Some(committed) => position.min(committed.replaced.start),
            None => position,
        }
    }

    #[cfg(feature = "accessibility")]
    pub(crate) fn handle_request(&mut self, request: &TextRequest) {
        self.placed_by_pointer = false;
        let revision = self.edit.revision();
        match request {
            TextRequest::SetText(text) => self.edit.replace_all(text),
            TextRequest::ReplaceSelection(text) => self.edit.replace_selection(text),
            TextRequest::Select {
                anchor,
                caret: (caret, side),
            } => {
                let anchor = self.reported_position(*anchor);
                let caret = self.reported_position(*caret);
                self.edit.select_to(anchor, (caret, *side));
            }
            TextRequest::Show(position) => {
                self.shown_position = Some(self.reported_position(*position));
            }
        }
        self.changed |= self.edit.revision() != revision;
    }

    pub(crate) fn paste_primary(
        &mut self,
        pointer: Point,
        is_dragging: bool,
        context: &mut EditContext<'_>,
    ) {
        if self.edit.is_read_only() {
            return;
        }
        self.finish_selecting(is_dragging);
        let just_selected = self.unpublished.clone();
        refresh(&mut self.layout, &self.edit, context.font_system);
        let Some((position, _)) = self.position_under(pointer) else {
            return;
        };
        match just_selected {
            Some(text) => self.land(&text, Some(position)),
            None => self.start_paste(Some(position), context),
        }
    }

    fn finish_selecting(&mut self, is_dragging: bool) {
        if is_dragging || !std::mem::take(&mut self.is_selecting) {
            return;
        }
        let selected = self.edit.copy();
        if selected != self.published {
            self.unpublished.clone_from(&selected);
            self.published = selected;
        }
    }

    pub(crate) fn publish_selection(&mut self, is_dragging: bool, clipboard: &mut dyn Clipboard) {
        self.finish_selecting(is_dragging);
        if let Some(text) = self.unpublished.take() {
            clipboard.write_primary(&text);
        }
    }

    fn position_under(&self, pointer: Point) -> Option<(usize, CaretSide)> {
        let painted = self.painted.as_ref()?;
        let (left, right) = (painted.area.x(), painted.area.right().max(painted.area.x()));
        let y = if self.edit.is_single_line() {
            pointer.y
        } else {
            let top = painted.area.y();
            pointer.y.clamp(top, (painted.area.bottom() - 1.0).max(top))
        };
        Some(self.layout.hit(Point {
            x: pointer.x.clamp(left, right) - painted.origin.x,
            y: y - painted.origin.y,
        }))
    }

    fn edit_mark(&self) -> EditMark {
        (self.edit.anchor(), self.edit.caret(), self.edit.revision())
    }

    fn drag_to(&mut self, pointer: Point, font_system: &mut FontSystem, now: Instant) {
        let left_at = self.edit_mark();
        let (Some(drag), Some(painted)) = (&mut self.drag, &mut self.painted) else {
            return;
        };
        let is_single_line = self.edit.is_single_line();
        let area = painted.area;
        let overshoot = if is_single_line {
            pointer.x - pointer.x.clamp(area.x(), area.right().max(area.x()))
        } else {
            pointer.y - pointer.y.clamp(area.y(), area.bottom().max(area.y()))
        };
        let rests = overshoot == 0.0 && !drag.follows_wheel;
        if drag.pointer == pointer && (rests || drag.left_at != left_at) {
            return;
        }
        let elapsed = now.saturating_duration_since(drag.time).as_secs_f32();
        let step = overshoot * DRAG_SCROLL_RATE * elapsed.min(LONGEST_DRAG_STEP);
        let scroll = (self.scroll + step).clamp(0.0, painted.max_scroll);
        if is_single_line {
            painted.origin.x -= scroll - self.scroll;
        } else if overshoot != 0.0 {
            painted.origin.y -= scroll - self.scroll;
            self.dragged_to = Some(scroll);
        }
        self.scroll = scroll;
        self.scroll_target = scroll;
        self.drag_scrolls = if overshoot > 0.0 {
            scroll < painted.max_scroll
        } else {
            overshoot < 0.0 && scroll > 0.0
        };
        drag.pointer = pointer;
        drag.time = now;
        let (origin, unit) = (drag.origin.clone(), drag.unit);
        refresh(&mut self.layout, &self.edit, font_system);
        if let Some(target) = self.position_under(pointer) {
            self.edit.select_units(origin, target, unit);
        }
        let left_at = self.edit_mark();
        if let Some(drag) = &mut self.drag {
            drag.left_at = left_at;
        }
    }

    pub(crate) fn changed(&self) -> bool {
        self.changed
    }

    pub(crate) fn submitted(&self) -> bool {
        self.submitted
    }

    pub(crate) fn cancelled(&self) -> bool {
        self.cancelled
    }

    pub(crate) fn cancel(&mut self) {
        self.cancelled = true;
    }

    pub(crate) fn clear_events(&mut self) {
        self.changed = false;
        self.submitted = false;
        self.cancelled = false;
    }

    pub(crate) fn set_time(&mut self, now: Instant) {
        self.time = Some(now);
        self.edit.set_time(now);
        self.caret_solid_since = Some(now);
    }

    pub(crate) fn is_waiting(&self) -> bool {
        self.paste.is_some()
    }

    pub(crate) fn gives_up(&self, now: Instant) -> bool {
        let read = self.paste.as_ref().and_then(|paste| paste.read.as_ref());
        read.is_some_and(|read| read.is_late(now))
    }

    pub(crate) fn stop_waiting(&mut self) {
        self.paste = None;
        self.held.clear();
    }

    pub(crate) fn drop_queued_pastes(&mut self, platform: Platform) {
        self.held.retain(|step| !step.is_paste(platform));
        self.paste.take_if(|paste| paste.read.is_none());
    }

    pub(crate) fn take(
        &mut self,
        step: FieldStep,
        is_dragging: bool,
        context: &mut EditContext<'_>,
    ) {
        if self.paste.is_none() {
            self.apply(&step, is_dragging, context);
            return;
        }
        if step.is_drag() && self.held.back().is_some_and(FieldStep::is_drag) {
            self.held.pop_back();
        }
        self.held.push_back(step);
    }

    pub(crate) fn resume(&mut self, is_dragging: bool, context: &mut EditContext<'_>) {
        self.continue_paste(context);
        while self.paste.is_none()
            && let Some(step) = self.held.pop_front()
        {
            self.apply(&step, is_dragging, context);
        }
    }

    fn apply(&mut self, step: &FieldStep, is_dragging: bool, context: &mut EditContext<'_>) {
        let input = match step {
            FieldStep::Press(press) => return self.press(press, context),
            FieldStep::Input(input) => input,
        };
        match input {
            FieldInput::Event(event) => {
                let now = self.time.unwrap_or_else(Instant::now);
                self.handle_event(*event, context.font_system, now);
            }
            FieldInput::PrimaryPaste(position) => {
                self.paste_primary(*position, is_dragging, context);
            }
            FieldInput::Composition(event) => self.compose(event),
            #[cfg(feature = "accessibility")]
            FieldInput::Request(request) => self.handle_request(request),
        }
    }

    fn start_paste(&mut self, primary_at: Option<usize>, context: &mut EditContext<'_>) {
        self.paste = Some(Paste {
            primary_at,
            read: None,
        });
        self.continue_paste(context);
    }

    fn continue_paste(&mut self, context: &mut EditContext<'_>) {
        let now = self.time.unwrap_or_else(Instant::now);
        let clipboard = &mut *context.clipboard;
        let Some(paste) = &mut self.paste else {
            return;
        };
        let primary_at = paste.primary_at;
        if paste.read.is_none() && clipboard.busy_for(now).is_zero() {
            paste.read = Some(match primary_at {
                Some(_) => clipboard.start_primary_read(now),
                None => clipboard.start_read(now),
            });
        }
        let Some(read) = &paste.read else {
            return;
        };
        let answer = match primary_at {
            Some(_) => clipboard.finish_primary_read(read, now),
            None => clipboard.finish_read(read, now),
        };
        if let Some(text) = answer {
            self.paste = None;
            self.land(&text, primary_at);
        }
    }

    fn land(&mut self, text: &str, primary_at: Option<usize>) {
        if text.is_empty() {
            return;
        }
        self.placed_by_pointer = false;
        match primary_at {
            Some(position) => {
                self.insert_with(position..position, |edit| edit.insert_at(position, text));
            }
            None => self.insert_with(self.edit.selection(), |edit| edit.insert(text)),
        }
    }

    pub(crate) fn press(&mut self, press: &KeyPress, context: &mut EditContext<'_>) {
        self.placed_by_pointer = false;
        let revision = self.edit.revision();
        if let Some(key) = press.key()
            && let Some(command) = self.command(key, press, context)
        {
            self.run(command, context);
        } else if is_plain_enter(press) {
            if !self.edit.is_single_line() {
                self.edit.type_text("\n");
            } else if !press.repeat() {
                self.submitted = true;
            }
        } else if let Some(text) = press.text() {
            self.edit.type_text(text);
        }
        self.changed |= self.edit.revision() != revision;
    }

    fn command(
        &mut self,
        key: Key,
        press: &KeyPress,
        context: &mut EditContext<'_>,
    ) -> Option<KeyCommand> {
        let direction = match key {
            Key::ArrowLeft => HorizontalDirection::Left,
            Key::ArrowRight => HorizontalDirection::Right,
            _ => return key_command(context.platform, press.modifiers(), key),
        };
        refresh(&mut self.layout, &self.edit, context.font_system);
        let line = self.edit.line(&self.layout);
        let right_to_left = self.layout.is_right_to_left(line);
        arrow_command(
            context.platform,
            press.modifiers(),
            direction,
            right_to_left,
        )
    }

    fn run(&mut self, KeyCommand { command, extend }: KeyCommand, context: &mut EditContext<'_>) {
        self.is_selecting |= extend || command == EditCommand::SelectAll;
        let edit = &mut self.edit;
        match command {
            EditCommand::Move(movement) => edit.move_caret(movement, extend),
            EditCommand::MoveBeside(direction) => {
                refresh(&mut self.layout, edit, context.font_system);
                edit.move_beside(direction, extend, &self.layout);
            }
            EditCommand::MoveByLines(movement) => {
                refresh(&mut self.layout, edit, context.font_system);
                edit.move_by_lines(movement, extend, &self.layout);
            }
            EditCommand::Delete(movement) => edit.delete(movement),
            EditCommand::DeleteByLines(movement) => {
                refresh(&mut self.layout, edit, context.font_system);
                edit.delete_by_lines(movement, &self.layout);
            }
            EditCommand::SelectAll => edit.select_all(),
            EditCommand::Cut => {
                if let Some(text) = edit.cut() {
                    context.clipboard.write(&text);
                }
            }
            EditCommand::Copy => {
                if let Some(text) = edit.copy() {
                    context.clipboard.write(&text);
                }
            }
            EditCommand::Paste => {
                self.start_paste(None, context);
            }
            EditCommand::Undo => {
                edit.undo();
            }
            EditCommand::Redo => {
                edit.redo();
            }
        }
    }
}

pub(crate) fn takes_read_only(press: &KeyPress, platform: Platform, single_line: bool) -> bool {
    let command = press
        .key()
        .and_then(|key| key_command(platform, press.modifiers(), key));
    command.is_some_and(|found| !found.command.changes_text())
        && takes(press, platform, single_line)
}

fn is_plain_enter(press: &KeyPress) -> bool {
    press.key() == Some(Key::Enter) && press.modifiers().only_shift_or_none()
}

fn refresh(layout: &mut TextLayout, edit: &TextEdit, font_system: &mut FontSystem) {
    layout.set_masked(edit.is_masked());
    layout.refresh(font_system, edit.text());
}

pub(crate) fn takes(press: &KeyPress, platform: Platform, single_line: bool) -> bool {
    let command = press
        .key()
        .and_then(|key| key_command(platform, press.modifiers(), key));
    match command.map(|found| found.command) {
        Some(EditCommand::MoveByLines(movement)) if single_line => {
            matches!(movement, LineMovement::Start | LineMovement::End)
        }
        Some(_) => true,
        None => is_plain_enter(press) || press.text().is_some(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::{Modifiers, keys_for};
    use crate::test_util::FakeText;
    use crate::text::TextMeasurer;
    use winit::keyboard::ModifiersState;

    fn typed(letter: char) -> KeyPress {
        let key = match letter {
            ' ' => Key::Space,
            letter => Key::Character(letter),
        };
        KeyPress::new(key, Some(letter.to_string()), Modifiers::default())
    }

    fn pressed(key: Key, modifiers: ModifiersState) -> KeyPress {
        KeyPress::new(key, None, Modifiers::from_window(modifiers))
    }

    fn press_all(field: &mut TextField, clipboard: &mut dyn Clipboard, presses: &[KeyPress]) {
        let mut text = FakeText::new();
        for press in presses {
            let mut context = EditContext {
                platform: Platform::Linux,
                font_system: text.font_system(),
                clipboard,
            };
            field.press(press, &mut context);
        }
    }

    fn field(text: &str, single_line: bool) -> TextField {
        let mut field = TextField::default();
        field.edit.set_single_line(single_line);
        field.edit.set_text(text);
        field
    }

    #[test]
    fn keys_edit_the_text_and_only_edits_count_as_a_change() {
        let mut clipboard: Box<dyn Clipboard> = Box::default();
        let mut field = field("one", true);
        assert!(!field.changed());
        for (presses, text, caret, changed) in [
            (vec![typed(' '), typed('2')], "one 2", 5, true),
            (
                vec![
                    pressed(Key::ArrowLeft, ModifiersState::CONTROL),
                    pressed(Key::Home, ModifiersState::SHIFT),
                    pressed(Key::Character('c'), ModifiersState::CONTROL),
                ],
                "one 2",
                0,
                false,
            ),
            (
                vec![
                    pressed(Key::End, ModifiersState::empty()),
                    pressed(Key::Character('v'), ModifiersState::CONTROL),
                ],
                "one 2one ",
                9,
                true,
            ),
            (
                vec![pressed(Key::Character('z'), ModifiersState::CONTROL)],
                "one 2",
                5,
                true,
            ),
            (
                vec![
                    pressed(Key::Character('a'), ModifiersState::CONTROL),
                    pressed(Key::Character('x'), ModifiersState::CONTROL),
                ],
                "",
                0,
                true,
            ),
            (
                vec![pressed(Key::Backspace, ModifiersState::empty())],
                "",
                0,
                false,
            ),
        ] {
            field.clear_events();
            press_all(&mut field, clipboard.as_mut(), &presses);
            assert_eq!((field.edit.text(), field.edit.caret()), (text, caret));
            assert_eq!(field.changed(), changed);
        }
        assert_eq!(clipboard.read().as_deref(), Some("one 2"));
    }

    #[test]
    fn enter_submits_a_single_line_once_and_breaks_a_line_in_several() {
        let enter = pressed(Key::Enter, ModifiersState::empty());
        let mut clipboard: Box<dyn Clipboard> = Box::default();
        let mut input = field("a", true);
        press_all(&mut input, clipboard.as_mut(), std::slice::from_ref(&enter));
        assert!(input.submitted() && !input.changed());
        input.clear_events();
        let repeated = enter.clone().repeated();
        press_all(&mut input, clipboard.as_mut(), &[repeated]);
        assert!(!input.submitted());

        let mut area = field("ab", false);
        let up = pressed(Key::ArrowUp, ModifiersState::empty());
        press_all(
            &mut area,
            clipboard.as_mut(),
            &[enter, typed('c'), up, typed('d')],
        );
        assert_eq!(area.edit.text(), "adb\nc");
        assert!(area.changed() && !area.submitted());
    }

    #[test]
    fn left_moves_forward_and_control_left_jumps_a_word_in_right_to_left_text() {
        let mut clipboard: Box<dyn Clipboard> = Box::default();
        let mut field = field("\u{5d0}\u{5d1} \u{5d2}\u{5d3}", true);
        field.edit.select(0, 0);
        for (modifiers, caret) in [(ModifiersState::empty(), 2), (ModifiersState::CONTROL, 4)] {
            let left = pressed(Key::ArrowLeft, modifiers);
            press_all(&mut field, clipboard.as_mut(), &[left]);
            assert_eq!(field.edit.caret(), caret);
        }
    }

    #[test]
    fn a_field_leaves_keys_it_has_no_use_for() {
        let none = ModifiersState::empty();
        let control = ModifiersState::CONTROL;
        for (press, in_input, in_area) in [
            (typed('a'), true, true),
            (typed(' '), true, true),
            (pressed(Key::Enter, none), true, true),
            (pressed(Key::Enter, control), false, false),
            (pressed(Key::Character('z'), control), true, true),
            (pressed(Key::Character('s'), control), false, false),
            (pressed(Key::Escape, none), false, false),
            (pressed(Key::Tab, none), false, false),
            (pressed(Key::Home, none), true, true),
            (pressed(Key::ArrowDown, none), false, true),
            (pressed(Key::PageUp, none), false, true),
        ] {
            assert_eq!(takes(&press, Platform::Linux, true), in_input, "{press:?}");
            assert_eq!(takes(&press, Platform::Linux, false), in_area, "{press:?}");
        }
    }

    fn look(focused: bool) -> FieldLook {
        FieldLook {
            area: Rect::new(10.0, 0.0, 100.0, 32.0),
            text_style: TextStyle::new(),
            placeholder: "Your name".to_string(),
            placeholder_color: Color::RED,
            password: false,
            read_only: false,
            max_length: None,
            focused,
            window_active: true,
            wheel: FieldWheel::default(),
            delta_time: 0.016,
            now: Instant::now(),
            scale_factor: 1.0,
        }
    }

    #[test]
    fn a_long_text_scrolls_to_the_caret_and_back_to_its_start_without_focus() {
        let mut fonts = FakeText::new();
        let mut field = TextField::new("a text much longer than its field", true);
        let end = field.view(fonts.font_system(), &look(true));
        assert_eq!(end.caret.unwrap().right(), 110.0);
        assert!(end.text.position.x < 10.0);

        field.edit.select(20, 20);
        let middle = field.view(fonts.font_system(), &look(true));
        assert_eq!(middle.text.position, end.text.position);
        field.edit.select(0, 0);
        let start = field.view(fonts.font_system(), &look(true));
        assert_eq!(start.caret.unwrap().x(), 10.0);

        field.edit.select(0, 33);
        let selected = field.view(fonts.font_system(), &look(true));
        assert!(selected.caret.is_none() && selected.selection.len() == 1);
        let unfocused = field.view(fonts.font_system(), &look(false));
        assert_eq!(unfocused.text.position.x, 10.0);
        assert!(unfocused.caret.is_none() && unfocused.selection.is_empty());
    }

    fn view_scrolled(field: &mut TextField, scrolled: f32) -> FieldView {
        let mut fonts = FakeText::new();
        let look = FieldLook {
            area: Rect::new(10.0, 6.0 - scrolled, 100.0, 200.0),
            ..look(true)
        };
        let (shown, height) = field.lay_out_lines(fonts.font_system(), &look, 40.0);
        assert_eq!(height, field.layout.count() as f32 * 20.0);
        field.view_lines(shown, &look, Rect::new(0.0, 0.0, 120.0, 72.0))
    }

    #[test]
    fn several_lines_show_the_caret_and_selection_on_their_own_lines() {
        let mut field = TextField::new(&"word\n".repeat(50), false);
        field.select(7..7);
        for (scrolled, top) in [(0.0, 26.0), (10.0, 16.0), (100.0, -74.0)] {
            let view = view_scrolled(&mut field, scrolled);
            assert_eq!(view.caret.unwrap().y(), top);
            assert_eq!(view.composition_area.y(), top.max(0.0));
            assert!(view.selection.is_empty() && view.room.is_none());
        }
        field.select(0..250);
        let view = view_scrolled(&mut field, 106.0);
        let tops: Vec<f32> = view.selection.iter().map(Rect::y).collect();
        assert_eq!(tops, [0.0, 20.0, 40.0, 60.0]);

        let press = FieldEvent::Pressed {
            position: Point { x: 10.0, y: 25.0 },
            click_count: 1,
            extend: false,
        };
        field.handle_event(press, FakeText::new().font_system(), Instant::now());
        assert_eq!(field.caret(), 30);
    }

    #[test]
    fn a_vertical_drag_scrolls_faster_the_further_the_pointer_is_outside() {
        let start = Instant::now();
        for (y, distance) in [
            (82.0, 1.5),
            (92.0, 3.0),
            (562.0, 73.5),
            (-10.0, -1.5),
            (71.0, 0.0),
        ] {
            let mut field = TextField::new(&"word\n".repeat(50), false);
            view_scrolled(&mut field, 100.0);
            field.set_vertical_scroll(100.0, 900.0);
            let press = FieldEvent::Pressed {
                position: Point { x: 20.0, y: 30.0 },
                click_count: 1,
                extend: false,
            };
            let drag = FieldEvent::Dragged(Point { x: 20.0, y });
            let mut fonts = FakeText::new();
            mouse(&mut field, &mut fonts, start, &[(0, press), (10, drag)]);
            for held in 1..=2 {
                assert!((field.scroll - 100.0 - distance * held as f32).abs() < 0.01);
                let edge = y.clamp(0.0, 71.0);
                let line = ((field.scroll - 6.0 + edge) / 20.0) as usize;
                assert_eq!(field.caret() / 5, line);
                mouse(&mut field, &mut fonts, start, &[(10 + 10 * held, drag)]);
            }
            let scroll = field.scroll;
            assert_eq!(view_scrolled(&mut field, scroll).scrolls, distance != 0.0);
        }
    }

    #[test]
    fn a_composition_over_two_lines_is_underlined_on_both() {
        let mut field = TextField::new("first\nsecond", false);
        field.select(12..12);
        let text = " some more words".to_string();
        let part = Some(1..text.len());
        field.compose(&CompositionEvent::Preedit(text));
        field.compose(&CompositionEvent::PreeditRange(part));
        let view = view_scrolled(&mut field, 0.0);
        let mut tops: Vec<f32> = view.underlines.iter().map(Rect::y).collect();
        tops.dedup();
        assert_eq!(tops.len(), 2);
        assert_eq!(tops[1] - tops[0], 20.0);
        let area = view.composition_area;
        assert_eq!(area.y(), 26.0);
        assert!(area.x() > 50.0 && area.right() <= 110.0 && area.width() > 20.0);
    }

    #[test]
    fn right_to_left_text_starts_at_the_right_edge() {
        let mut fonts = FakeText::new();
        let mut field = TextField::new("\u{5d0}\u{5d1}", true);
        field.edit.select(0, 0);
        let view = field.view(fonts.font_system(), &look(true));
        assert_eq!(view.caret.unwrap().right(), 110.0);
        let long = "\u{5d0}\u{5d1} ".repeat(20);
        let mut field = TextField::new(&long, true);
        let view = field.view(fonts.font_system(), &look(false));
        let right = view.text.position.x + field.layout.size().width + CARET_WIDTH;
        assert!((right - 110.0).abs() <= 1.0);
    }

    #[test]
    fn the_placeholder_shows_only_while_the_text_is_empty() {
        let mut fonts = FakeText::new();
        let mut field = TextField::new("", true);
        let empty = field.view(fonts.font_system(), &look(true));
        assert_eq!(empty.text.text, "Your name");
        assert_eq!(empty.text.style.color, Some(Color::RED));
        assert_eq!(empty.caret.unwrap().x(), 10.0);
        press_all(
            &mut field,
            Box::<dyn Clipboard>::default().as_mut(),
            &[typed('a')],
        );
        assert_eq!(field.view(fonts.font_system(), &look(true)).text.text, "a");
    }

    #[test]
    fn the_caret_is_solid_after_input_then_blinks_and_rests_without_focus() {
        let mut fonts = FakeText::new();
        let mut field = TextField::new("ab", true);
        let start = Instant::now();
        let after = |milliseconds: u64| start + Duration::from_millis(milliseconds);
        let mut blink = |field: &mut TextField, milliseconds: u64, focused, window_active| {
            let look = FieldLook {
                now: after(milliseconds),
                window_active,
                ..look(focused)
            };
            let view = field.view(fonts.font_system(), &look);
            let wake_after = view.wake_after.map(|delay| delay.as_millis());
            (view.caret.is_some(), wake_after)
        };
        for (milliseconds, visible, wake_after) in [
            (0, true, 500),
            (499, true, 1),
            (500, false, 500),
            (1100, true, 400),
        ] {
            let shown = blink(&mut field, milliseconds, true, true);
            assert_eq!(shown, (visible, Some(wake_after)));
        }

        field.set_time(after(1600));
        assert_eq!(blink(&mut field, 1700, true, true), (true, Some(400)));
        field.select(0..0);
        assert_eq!(blink(&mut field, 2300, true, true), (true, Some(500)));
        assert_eq!(blink(&mut field, 2400, true, false), (false, None));
        assert_eq!(blink(&mut field, 2900, true, true), (true, Some(500)));
        assert_eq!(blink(&mut field, 3000, false, true), (false, None));
        field.select(0..2);
        assert_eq!(blink(&mut field, 3100, true, true), (false, None));
    }

    fn mouse(
        field: &mut TextField,
        fonts: &mut FakeText,
        start: Instant,
        events: &[(u64, FieldEvent)],
    ) {
        for (milliseconds, event) in events {
            let now = start + Duration::from_millis(*milliseconds);
            field.handle_event(*event, fonts.font_system(), now);
        }
    }

    fn click(x: f32, click_count: u32, extend: bool) -> FieldEvent {
        FieldEvent::Pressed {
            position: Point { x, y: 16.0 },
            click_count,
            extend,
        }
    }

    fn drag(x: f32) -> FieldEvent {
        FieldEvent::Dragged(Point { x, y: 16.0 })
    }

    #[test]
    fn clicks_and_drags_select_by_characters_words_and_lines_in_both_directions() {
        let mut fonts = FakeText::new();
        let start = Instant::now();
        let mut field = TextField::new("one two six", true);
        field.view(fonts.font_system(), &look(true));
        let offsets: Vec<f32> = (0..=11)
            .map(|index| 10.0 + field.layout.horizontal_offset(0, index, CaretSide::Next))
            .collect();
        let middle = |index: usize| (offsets[index] + offsets[index + 1]) / 2.0;
        for (events, anchor, caret) in [
            (vec![click(offsets[5], 1, false)], 5, 5),
            (vec![click(offsets[5], 1, false), drag(offsets[2])], 5, 2),
            (
                vec![click(offsets[5], 1, false), click(offsets[9], 1, true)],
                5,
                9,
            ),
            (vec![click(middle(6) + 1.0, 2, false)], 4, 7),
            (vec![click(middle(5), 2, false), drag(middle(9))], 4, 11),
            (vec![click(middle(5), 2, false), drag(middle(1))], 7, 0),
            (vec![click(middle(5), 3, false), drag(middle(1))], 0, 11),
            (vec![click(500.0, 1, false)], 11, 11),
        ] {
            field.select(0..11);
            let events: Vec<_> = events.into_iter().map(|event| (0, event)).collect();
            mouse(&mut field, &mut fonts, start, &events);
            assert_eq!((field.edit.anchor(), field.edit.caret()), (anchor, caret));
        }
        assert!(!field.changed());

        field.set_text("");
        field.view(fonts.font_system(), &look(true));
        mouse(
            &mut field,
            &mut fonts,
            start,
            &[(0, click(60.0, 2, false)), (0, drag(90.0))],
        );
        assert_eq!(field.selection(), 0..0);
    }

    #[test]
    fn dragging_past_an_edge_scrolls_faster_further_out_and_stops_at_the_end() {
        let mut fonts = FakeText::new();
        let start = Instant::now();
        let text = "a text that is a lot longer than the field that shows it";
        let mut scrolled = |distance: f32| {
            let mut field = TextField::new(text, true);
            field.select(0..0);
            field.view(fonts.font_system(), &look(true));
            mouse(&mut field, &mut fonts, start, &[(0, click(12.0, 1, false))]);
            for frame in 1..=5 {
                mouse(
                    &mut field,
                    &mut fonts,
                    start,
                    &[(frame * 16, drag(110.0 + distance))],
                );
                assert!(field.view(fonts.font_system(), &look(true)).scrolls);
            }
            let scroll = field.scroll;
            for frame in 6..1000 {
                mouse(
                    &mut field,
                    &mut fonts,
                    start,
                    &[(frame * 16, drag(110.0 + distance))],
                );
                field.view(fonts.font_system(), &look(true));
            }
            assert_eq!(field.selection(), 0..text.len());
            assert!(!field.view(fonts.font_system(), &look(true)).scrolls);
            scroll
        };
        let (near, far) = (scrolled(10.0), scrolled(40.0));
        assert!(near > 0.0 && (far / near - 4.0).abs() < 0.01);
    }

    #[test]
    fn no_copy_or_cut_key_of_any_platform_takes_text_out_of_a_password() {
        let mut fonts = FakeText::new();
        for command in [EditCommand::Copy, EditCommand::Cut] {
            let keys = keys_for(command);
            assert!(!keys.is_empty());
            for (platform, modifiers, key) in keys {
                for password in [true, false] {
                    let mut field = TextField::new("secret", true);
                    let look = FieldLook {
                        password,
                        ..look(true)
                    };
                    field.view(fonts.font_system(), &look);
                    field.edit.select_all();
                    let mut clipboard: Box<dyn Clipboard> = Box::default();
                    clipboard.write("before");
                    let mut context = EditContext {
                        platform,
                        font_system: fonts.font_system(),
                        clipboard: clipboard.as_mut(),
                    };
                    field.press(&KeyPress::new(key, None, modifiers), &mut context);

                    let case = format!("{platform:?} {modifiers:?} {key:?}");
                    let taken = !password;
                    let expected = if taken { "secret" } else { "before" };
                    assert_eq!(clipboard.read().as_deref(), Some(expected), "{case}");
                    let is_cut = taken && command == EditCommand::Cut;
                    assert_eq!(field.text().is_empty(), is_cut, "{case}");
                    assert_eq!(field.changed(), is_cut, "{case}");
                }
            }
        }
    }

    #[test]
    fn a_password_shows_and_moves_by_bullets_and_has_no_words() {
        let mut fonts = FakeText::new();
        let mut clipboard: Box<dyn Clipboard> = Box::default();
        let text = "e\u{301} \u{5d0} \u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467} b";
        let boundaries = [0, 3, 4, 6, 7, 25, 26, 27];
        let mut field = TextField::new(text, true);
        let look = FieldLook {
            password: true,
            ..look(true)
        };
        let view = field.view(fonts.font_system(), &look);
        assert_eq!(view.text.text, "\u{2022}".repeat(7));

        let width = field.layout.size().width / 7.0;
        for (index, boundary) in boundaries.into_iter().enumerate() {
            let pointer = 10.0 + width * index as f32;
            mouse(
                &mut field,
                &mut fonts,
                look.now,
                &[(0, click(pointer, 1, false))],
            );
            assert_eq!(field.edit.caret(), boundary);
            let caret = field.view(fonts.font_system(), &look).caret.unwrap();
            assert!((caret.x() - pointer).abs() <= 1.0);
        }

        field.select(0..0);
        let right = pressed(Key::ArrowRight, ModifiersState::empty());
        for boundary in &boundaries[1..] {
            press_all(&mut field, clipboard.as_mut(), std::slice::from_ref(&right));
            assert_eq!(field.edit.caret(), *boundary);
        }
        let word_left = pressed(Key::ArrowLeft, ModifiersState::CONTROL);
        press_all(&mut field, clipboard.as_mut(), &[word_left]);
        assert_eq!(field.edit.caret(), 0);
        let middle = 10.0 + width * 3.5;
        mouse(
            &mut field,
            &mut fonts,
            look.now,
            &[(0, click(middle, 2, false))],
        );
        assert_eq!(field.selection(), 0..text.len());

        field.set_text("ab \u{5d0}cde");
        field.view(fonts.font_system(), &look);
        mouse(
            &mut field,
            &mut fonts,
            look.now,
            &[(0, click(10.0 + width * 4.0, 1, false))],
        );
        assert_eq!(field.edit.caret(), 5);
        field.view(
            fonts.font_system(),
            &FieldLook {
                password: false,
                ..look
            },
        );
        assert_eq!((field.text(), field.edit.caret()), ("ab \u{5d0}cde", 5));
    }

    #[test]
    fn a_read_only_field_copies_but_no_key_or_paste_changes_it_until_it_is_editable_again() {
        use crate::text_edit::CaretMovement::{NextCharacter, PreviousCharacter};
        let mut fonts = FakeText::new();
        let mut field = TextField::new("one", true);
        field.edit.insert(" two");
        field.edit.undo();
        field.edit.insert(" six");
        let read_only = FieldLook {
            read_only: true,
            ..look(true)
        };
        field.view(fonts.font_system(), &read_only);
        field.edit.select(1, 5);
        let mut clipboard: Box<dyn Clipboard> = Box::default();
        clipboard.write("before");
        for command in [
            EditCommand::Cut,
            EditCommand::Paste,
            EditCommand::Undo,
            EditCommand::Redo,
            EditCommand::Delete(PreviousCharacter),
            EditCommand::Delete(NextCharacter),
        ] {
            for (platform, modifiers, key) in keys_for(command) {
                let press = KeyPress::new(key, None, modifiers);
                assert!(!takes_read_only(&press, platform, true), "{press:?}");
                let mut context = EditContext {
                    platform,
                    font_system: fonts.font_system(),
                    clipboard: clipboard.as_mut(),
                };
                field.press(&press, &mut context);
            }
        }
        field.edit.insert("inserted");
        field.edit.type_text("typed");
        assert_eq!((field.text(), field.selection()), ("one six", 1..5));
        assert!(!field.changed());
        assert_eq!(clipboard.read().as_deref(), Some("before"));

        let copy = pressed(Key::Character('c'), ModifiersState::CONTROL);
        assert!(takes_read_only(&copy, Platform::Linux, true));
        press_all(&mut field, clipboard.as_mut(), &[copy]);
        assert_eq!(clipboard.read().as_deref(), Some("ne s"));

        field.view(fonts.font_system(), &look(true));
        let undo = pressed(Key::Character('z'), ModifiersState::CONTROL);
        press_all(&mut field, clipboard.as_mut(), &[undo]);
        assert_eq!(field.text(), "one");
    }

    #[test]
    fn a_read_only_caret_stays_visible_and_requests_no_frames() {
        let mut fonts = FakeText::new();
        let mut field = TextField::new("ab", true);
        let start = Instant::now();
        for milliseconds in [0, 600, 1700] {
            let look = FieldLook {
                read_only: true,
                now: start + Duration::from_millis(milliseconds),
                ..look(true)
            };
            let view = field.view(fonts.font_system(), &look);
            assert!(view.caret.is_some() && view.wake_after.is_none());
        }
    }

    fn turn(sideways: bool, delta: f32) -> FieldLook {
        FieldLook {
            wheel: FieldWheel {
                sideways,
                delta,
                precise: delta,
            },
            ..look(true)
        }
    }

    #[test]
    fn a_wheel_scroll_lasts_until_the_text_the_caret_or_the_width_changes() {
        let mut fonts = FakeText::new();
        let mut clipboard: Box<dyn Clipboard> = Box::default();
        let changes: [fn(&mut TextField, &mut dyn Clipboard) -> FieldLook; 4] = [
            |field, clipboard| {
                press_all(field, clipboard, &[typed('x')]);
                look(true)
            },
            |field, clipboard| {
                let right = pressed(Key::ArrowRight, ModifiersState::empty());
                press_all(field, clipboard, &[right]);
                look(true)
            },
            |field, _| {
                field.set_text("another text that is much longer than the field");
                look(true)
            },
            |_, _| FieldLook {
                area: Rect::new(10.0, 0.0, 90.0, 32.0),
                ..look(true)
            },
        ];
        for change in changes {
            let mut field = TextField::new("a text that is much longer than the field", true);
            field.select(2..4);
            field.view(fonts.font_system(), &look(true));
            field.view(fonts.font_system(), &turn(false, -60.0));
            assert_eq!(field.scroll, 60.0);
            for milliseconds in [16, 600, 1100] {
                let later = FieldLook {
                    now: Instant::now() + Duration::from_millis(milliseconds),
                    ..look(true)
                };
                field.view(fonts.font_system(), &later);
                assert_eq!((field.scroll, field.selection()), (60.0, 2..4));
            }

            let changed = change(&mut field, clipboard.as_mut());
            field.view(fonts.font_system(), &changed);
            let caret = field
                .layout
                .horizontal_offset(0, field.edit.caret(), field.edit.side());
            let shown = field.scroll..=field.scroll + changed.area.size.width;
            assert!(shown.contains(&caret) && field.scroll != 60.0);
        }
    }

    #[test]
    fn the_wheel_turns_towards_the_end_of_the_text_and_sideways_stays_physical() {
        let mut fonts = FakeText::new();
        let hebrew = "\u{5d0}\u{5d1} ".repeat(20);
        for (text, down) in [
            ("a text much longer than its field", 20.0),
            (&hebrew, -20.0),
        ] {
            for (sideways, moved) in [(false, down), (true, 20.0)] {
                let mut field = TextField::new(text, true);
                field.view(fonts.font_system(), &look(true));
                let max_scroll = field.painted.as_ref().unwrap().max_scroll;
                field.jump_to(max_scroll / 2.0);
                field.view(fonts.font_system(), &turn(sideways, -20.0));
                assert!((field.scroll - max_scroll / 2.0 - moved).abs() < 0.01);
            }
        }
    }

    #[test]
    fn a_wheel_notch_glides_to_its_place() {
        let mut fonts = FakeText::new();
        let mut field = TextField::new("a text that is much longer than the field", true);
        field.select(0..0);
        field.view(fonts.font_system(), &look(true));
        let mut notch = turn(false, -40.0);
        notch.wheel.precise = 0.0;
        assert!(field.view(fonts.font_system(), &notch).scrolls);
        assert!(field.scroll > 0.0 && field.scroll < 40.0);
        for _ in 0..60 {
            field.view(fonts.font_system(), &look(true));
        }
        assert_eq!(field.scroll, 40.0);
        assert!(!field.view(fonts.font_system(), &look(true)).scrolls);
    }

    #[test]
    fn keys_keep_room_beside_the_caret_but_the_mouse_does_not_move_the_text() {
        let mut fonts = FakeText::new();
        let mut clipboard: Box<dyn Clipboard> = Box::default();
        let hebrew = "\u{5d0}\u{5d1} ".repeat(20);
        let latin = "ab ".repeat(20);
        for (text, letter) in [(&latin, 'c'), (&hebrew, '\u{5d2}')] {
            let mut field = TextField::new(text, true);
            field.view(fonts.font_system(), &look(true));
            field.select(30..30);
            let max_scroll = field.painted.as_ref().unwrap().max_scroll;
            for press in [
                pressed(Key::ArrowLeft, ModifiersState::empty()),
                pressed(Key::ArrowRight, ModifiersState::empty()),
                typed(letter),
            ] {
                for scrolled_to in [0.0, max_scroll] {
                    field.jump_to(scrolled_to);
                    press_all(&mut field, clipboard.as_mut(), std::slice::from_ref(&press));
                    let caret = field.view(fonts.font_system(), &look(true)).caret.unwrap();
                    let room = if scrolled_to == 0.0 {
                        110.0 - caret.right()
                    } else {
                        caret.x() - 10.0
                    };
                    assert!((room - 21.0).abs() <= 1.0, "{press:?} {room}");
                }
            }

            field.view(fonts.font_system(), &look(true));
            let before = field.scroll;
            for x in [12.0, 107.0] {
                mouse(
                    &mut field,
                    &mut fonts,
                    Instant::now(),
                    &[(0, click(x, 1, false))],
                );
                field.view(fonts.font_system(), &look(true));
                assert!((field.scroll - before).abs() <= 3.0);
            }
            let start = Instant::now();
            let events = [(0, click(60.0, 1, false)), (16, drag(130.0))];
            let before = field.scroll;
            mouse(&mut field, &mut fonts, start, &events);
            field.view(fonts.font_system(), &look(true));
            assert!((field.scroll - before - 20.0 * DRAG_SCROLL_RATE * 0.016).abs() < 0.01);
        }
    }

    #[test]
    fn a_field_narrower_than_its_margins_keeps_a_quarter_on_each_side() {
        let narrow = |viewport| offset_showing_with_margin(50.0, 52.0, 0.0, viewport, 400.0, 21.0);
        assert_eq!(narrow(40.0), 22.0);
        assert_eq!(narrow(2.0), 50.0);
    }

    fn preedit(field: &mut TextField, text: &str, range: Option<Range<usize>>) {
        field.compose(&CompositionEvent::Preedit(text.to_string()));
        field.compose(&CompositionEvent::PreeditRange(range));
    }

    #[test]
    fn a_preedit_is_drawn_in_place_of_the_selection_and_cancelling_shows_it_again() {
        let mut fonts = FakeText::new();
        let mut field = TextField::new("old", true);
        field.select(0..2);
        preedit(&mut field, "kana", Some(4..4));
        let view = field.view(fonts.font_system(), &look(true));
        assert_eq!((view.text.text.as_str(), field.text()), ("kanad", "old"));
        assert!(view.selection.is_empty());
        let [whole] = view.underlines[..] else {
            panic!("one underline below the whole preedit");
        };
        assert_eq!(whole.x(), 10.0);
        assert!((view.caret.unwrap().x() - whole.right()).abs() <= 0.5);
        assert!(whole.y() > view.text.position.y + 10.0 && whole.bottom() <= 26.0);

        preedit(&mut field, "kana", Some(0..2));
        let view = field.view(fonts.font_system(), &look(true));
        let [converted, rest] = view.underlines[..] else {
            panic!("the converted part has its own underline");
        };
        assert_eq!(converted.size.height, 2.0 * rest.size.height);
        assert_eq!((converted.x(), converted.right()), (whole.x(), rest.x()));
        assert_eq!(rest.right(), whole.right());
        let [highlight] = view.selection[..] else {
            panic!("the converted part is highlighted");
        };
        assert_eq!(highlight.size.width, converted.size.width);
        assert!(view.caret.is_none());

        preedit(&mut field, "ka", None);
        let view = field.view(fonts.font_system(), &look(true));
        assert!(view.caret.is_none() && view.selection.is_empty());

        preedit(&mut field, "", None);
        let view = field.view(fonts.font_system(), &look(true));
        assert_eq!(view.text.text, "old");
        assert!(view.underlines.is_empty() && view.selection.len() == 1);
    }

    #[test]
    fn a_long_preedit_scrolls_to_its_caret_or_its_converted_part() {
        let mut fonts = FakeText::new();
        let mut field = TextField::new("", true);
        let text = "a preedit much longer than its field";
        let look = look(true);
        for (range, at_start) in [(36..36, false), (0..0, true), (0..1, true), (30..36, false)] {
            preedit(&mut field, text, Some(range.clone()));
            let view = field.view(fonts.font_system(), &look);
            assert_eq!(view.text.position.x == 10.0, at_start, "{range:?}");
            let shown = view.caret.unwrap_or_else(|| view.selection[0]);
            assert!(shown.x() >= 9.5 && shown.right() <= 110.5, "{range:?}");
        }
        preedit(&mut field, "ka", Some(5..90));
        let view = field.view(fonts.font_system(), &look);
        assert_eq!(view.text.position.x, 10.0);
        assert!(view.caret.is_some());
    }

    #[test]
    fn a_preedit_in_a_password_field_is_drawn_as_bullets() {
        let mut fonts = FakeText::new();
        let mut field = TextField::new("", true);
        let look = FieldLook {
            password: true,
            ..look(true)
        };
        field.set_text("y");
        for (text, bullets) in [("e\u{301}\u{304b}", 3), ("", 1)] {
            preedit(&mut field, text, Some(text.len()..text.len()));
            let view = field.view(fonts.font_system(), &look);
            assert_eq!(view.text.text, "\u{2022}".repeat(bullets));
            assert_eq!(view.underlines.len(), usize::from(!text.is_empty()));
        }
    }

    #[test]
    fn a_right_to_left_preedit_keeps_its_caret_at_its_left_end() {
        let mut fonts = FakeText::new();
        let mut field = TextField::new("", true);
        preedit(&mut field, "\u{5d0}\u{5d1}\u{5d2}", Some(6..6));
        let view = field.view(fonts.font_system(), &look(true));
        let caret = view.caret.unwrap();
        assert!((caret.x() - view.underlines[0].x()).abs() <= 0.5);
        assert!(view.underlines[0].right() <= 110.0);
    }

    #[test]
    fn the_candidate_window_follows_the_caret_or_the_converted_part_inside_the_field() {
        let mut fonts = FakeText::new();
        let mut field = TextField::new("", true);
        preedit(&mut field, "kana", Some(4..4));
        let view = field.view(fonts.font_system(), &look(true));
        assert_eq!(Some(view.composition_area), view.caret);

        preedit(&mut field, "kana", Some(2..4));
        let view = field.view(fonts.font_system(), &look(true));
        let (area, part) = (view.composition_area, view.selection[0]);
        assert!((area.x() - part.x()).abs() <= 0.5 && area.x() > 10.0);
        assert!((area.right() - CARET_WIDTH - part.right()).abs() <= 0.5);

        let long = "kana ".repeat(20);
        preedit(&mut field, &long, Some(0..long.len()));
        let area = field
            .view(fonts.font_system(), &look(true))
            .composition_area;
        assert_eq!((area.x(), area.right()), (10.0, 110.0));
    }
}
