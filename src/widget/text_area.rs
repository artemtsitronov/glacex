use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::time::Instant;

#[cfg(feature = "accessibility")]
use super::AccessibilityContext;
#[cfg(feature = "accessibility")]
use super::text_field::report_text;
use super::text_field::{
    self, FieldColors, FieldLook, FieldWheel, NATURAL_WIDTH, Scrolled, ShownText, TextField,
    draw_box, spoken_name, state_weights,
};
use super::{LayoutContext, PaintContext, ScrollView, ScrollViewState, Widget, scroll_view};
use crate::Theme;
#[cfg(feature = "accessibility")]
use crate::accessibility::{Role, TextFieldDescription};
use crate::advanced::derive_support::mark_changed;
use crate::advanced::{Capabilities, LayoutProps, Style, StyleMask, Widget as WidgetDerive};
use crate::geometry::{Constraints, Point, Rect, Size};
use crate::id::Id;
use crate::layout::Edges;
use crate::store::Store;
use crate::style::{Border, Color, CursorIcon, Fill, StateWeights, Stateful};
use crate::text::TextStyle;

const NATURAL_LINES: f32 = 5.0;

pub struct TextAreaState {
    field: TextField,
    offset: Point,
    max_offset: Point,
    outer_views_follow: bool,
}

impl Default for TextAreaState {
    fn default() -> TextAreaState {
        TextAreaState::new("")
    }
}

impl TextAreaState {
    fn new(text: &str) -> TextAreaState {
        TextAreaState {
            field: TextField::new(text, false),
            offset: Point::default(),
            max_offset: Point::default(),
            outer_views_follow: false,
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

    pub fn cancelled(&self) -> bool {
        self.field.cancelled()
    }

    pub fn offset(&self) -> Point {
        self.offset
    }

    pub fn set_offset(&mut self, offset: Point) {
        if self.offset != offset {
            self.offset = offset;
            mark_changed();
        }
    }

    pub fn max_offset(&self) -> Point {
        self.max_offset
    }
}

#[derive(Style, Debug, Clone)]
pub struct TextAreaStyle {
    fill: Stateful<Fill>,
    border: Stateful<Border>,
    text_style: Stateful<TextStyle>,
    placeholder_color: Stateful<Color>,
    selection_color: Stateful<Color>,
    caret_color: Stateful<Color>,
    cursor: Stateful<CursorIcon>,
    set: StyleMask,
}

impl TextAreaStyle {
    pub fn from_theme(theme: Theme) -> Self {
        let border_width = theme.metrics.border_width;
        let text_style = theme.typography.body;

        TextAreaStyle {
            fill: Stateful::new(Fill::Solid(theme.surface))
                .disabled(Fill::Solid(theme.disabled_bg)),
            border: Stateful::new(Border::new(border_width, theme.border))
                .hovered(Border::new(border_width, theme.border_strong))
                .focused(Border::new(border_width, theme.border_strong))
                .disabled(Border::new(border_width, theme.disabled_border)),
            text_style: Stateful::new(text_style.color(theme.text_primary))
                .disabled(text_style.color(theme.disabled_text)),
            placeholder_color: Stateful::new(theme.text_muted).disabled(theme.disabled_text),
            selection_color: Stateful::new(theme.selection),
            caret_color: Stateful::new(theme.text_primary),
            cursor: Stateful::new(CursorIcon::Text).disabled(CursorIcon::Default),
            set: StyleMask::NONE,
        }
    }
}

struct LaidOut {
    field: Id,
    scroll_view: Id,
    look: FieldLook,
    shown: ShownText,
    height: f32,
    colors: FieldColors,
    takes_compositions: bool,
}

type SharedLayout = Rc<RefCell<Option<LaidOut>>>;

struct Lines {
    laid_out: SharedLayout,
}

impl Capabilities for Lines {}

impl Widget for Lines {
    fn measure(&self, context: &mut LayoutContext, constraints: Constraints) -> Size {
        let laid_out = self.laid_out.borrow();
        let text_height = laid_out.as_ref().map_or(0.0, |laid_out| laid_out.height);
        Size {
            width: constraints.max.width,
            height: text_height + padding(context.theme()).vertical(),
        }
    }

    fn paint(&self, context: &mut PaintContext<'_>, rect: Rect) {
        let Some(laid_out) = self.laid_out.take() else {
            return;
        };
        let viewport = context.clip().unwrap_or(rect);
        let look = FieldLook {
            area: rect.inset(padding(context.theme())),
            ..laid_out.look
        };
        let scrolled = context.store.get::<ScrollViewState>(laid_out.scroll_view);
        let scrolled = scrolled.map(|state| (state.offset(), state.max_offset()));
        let Some(state) = context.store.get::<TextAreaState>(laid_out.field) else {
            return;
        };
        (state.offset, state.max_offset) = scrolled.unwrap_or_default();
        let view = state.field.view_lines(laid_out.shown, &look, viewport);
        state
            .field
            .set_vertical_scroll(state.offset.y, state.max_offset.y);
        view.draw(
            context,
            laid_out.field,
            laid_out.colors,
            laid_out.takes_compositions,
        );
        #[cfg(feature = "accessibility")]
        report_text(context, laid_out.field, field_of);
    }
}

#[derive(WidgetDerive)]
pub struct TextArea {
    id: Option<Id>,
    disabled: bool,
    focusable: bool,
    default_focused: bool,
    layout: LayoutProps,
    style: TextAreaStyle,
    default_text: String,
    placeholder: String,
    accessibility_label: String,
    read_only: bool,
    max_length: Option<usize>,
    laid_out: SharedLayout,
    scroll_view: [Box<dyn Widget>; 1],
}

impl TextArea {
    pub fn new() -> Self {
        let laid_out = SharedLayout::default();
        let lines = Lines {
            laid_out: laid_out.clone(),
        };
        TextArea {
            id: None,
            disabled: false,
            focusable: true,
            default_focused: false,
            layout: LayoutProps::default(),
            style: TextAreaStyle::new(),
            default_text: String::new(),
            placeholder: String::new(),
            accessibility_label: String::new(),
            read_only: false,
            max_length: None,
            laid_out,
            scroll_view: [Box::new(ScrollView::new(lines).focusable(false))],
        }
    }

    pub fn default_text(mut self, default_text: impl Into<String>) -> Self {
        self.default_text = default_text.into();
        self
    }

    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    pub fn accessibility_label(mut self, accessibility_label: impl Into<String>) -> Self {
        self.accessibility_label = accessibility_label.into();
        self
    }

    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    pub fn max_length(mut self, max_length: usize) -> Self {
        self.max_length = Some(max_length);
        self
    }

    fn resolved_style(&self, theme: Theme) -> TextAreaStyle {
        self.style
            .clone()
            .merge_onto(TextAreaStyle::from_theme(theme))
    }
}

impl Default for TextArea {
    fn default() -> Self {
        TextArea::new()
    }
}

fn padding(theme: Theme) -> Edges {
    let padding = text_field::padding(theme);
    let strip = theme.metrics.scrollbar_thumb + theme.metrics.scrollbar_inset * 2.0;
    Edges {
        right: padding.right.max(strip),
        ..padding
    }
}

fn show_in_outer_views(context: &mut PaintContext<'_>, caret: Rect, area: Rect) {
    let mut room = caret.height();
    let mut next = context.ancestors.scroll_frame;
    while let Some(frame) = next.map(|index| &context.scroll_frames[index]) {
        room = room.min((frame.rect.height() - caret.height()) / 2.0);
        next = frame.parent;
    }
    let room = room.max(0.0);
    let top = (caret.y() - room).max(area.y());
    let bottom = (caret.bottom() + room).min(area.bottom());
    let shown = Rect::new(caret.x(), top, caret.width(), (bottom - top).max(0.0));
    context.scroll_into_view(shown);
}

fn field_of(store: &mut Store, id: Id) -> Option<&mut TextField> {
    store.get::<TextAreaState>(id).map(|state| &mut state.field)
}

impl Widget for TextArea {
    fn measure(&self, context: &mut LayoutContext, constraints: Constraints) -> Size {
        let theme = context.theme();
        let text_style = self
            .resolved_style(theme)
            .text_style
            .resolve(StateWeights::IDLE);
        constraints.constrain(Size {
            width: NATURAL_WIDTH,
            height: text_style.line_height * NATURAL_LINES + padding(theme).vertical(),
        })
    }

    fn paint(&self, context: &mut PaintContext<'_>, rect: Rect) {
        let theme = context.theme();
        let style = self.resolved_style(theme);
        let weights = state_weights(context, rect);
        let disabled = context.is_disabled();
        let focused = context.is_focused();
        let field = context.widget_id();
        let scroll_view = self.child_id(field, 0);

        context.state_or_init(|| TextAreaState::new(&self.default_text));
        context.set_cursor_icon(style.cursor.resolve(weights));
        context.ignore_activation();
        context.expect_name(spoken_name(&self.accessibility_label, &self.placeholder));
        if self.read_only {
            context.add_read_only_text_field(field_of, false);
        } else {
            context.add_text_field(field_of, false);
        }
        draw_box(
            context,
            rect,
            style.fill.resolve(weights),
            style.border.resolve(weights),
        );
        #[cfg(debug_assertions)]
        context.limit_by(&LayoutProps {
            width: rect.width().into(),
            height: rect.height().into(),
            ..LayoutProps::default()
        });

        let idle = style.text_style.resolve(StateWeights::IDLE);
        let text_style = style.text_style.resolve(weights);
        let look = FieldLook {
            area: rect.inset(padding(theme)),
            text_style: text_style
                .or_color(theme.text_primary)
                .font_size(idle.font_size)
                .line_height(idle.line_height),
            placeholder: self.placeholder.clone(),
            placeholder_color: style.placeholder_color.resolve(weights),
            password: false,
            read_only: self.read_only || disabled,
            max_length: self.max_length,
            focused,
            window_active: !context.window_inactive,
            wheel: FieldWheel::default(),
            delta_time: context.delta_time(),
            now: Instant::now(),
            scale_factor: context.scale_factor(),
        };
        let colors = FieldColors {
            selection: style.selection_color.resolve(weights),
            text: look.text_style.color.unwrap_or(theme.text_primary),
            caret: style.caret_color.resolve(weights),
        };
        let revealed_whole = context.focus.is_some_and(|focus| focus.reveals(field));
        let turns_wheel = context.pointer.wheel() != Point::default();
        let shared = self.laid_out.clone();
        context.paint_with_fonts(move |context, font_system| {
            let page_height = look.area.size.height - look.text_style.line_height;
            let state = context.state_or_init(TextAreaState::default);
            let offset = state.offset;
            let (shown, height) = state.field.lay_out_lines(font_system, &look, page_height);
            let scrolled = state
                .field
                .offset_showing_caret(&shown, &look, rect, offset.y);
            state.outer_views_follow |= matches!(scrolled, Some(Scrolled::ToCaret(_)));
            let follows = state.outer_views_follow && !revealed_whole;
            state.outer_views_follow &= !follows;
            if turns_wheel {
                state.field.follow_wheel();
            }
            let y = match scrolled {
                Some(Scrolled::ToCaret(y) | Scrolled::ByDragging(y)) => Some(y),
                None => None,
            };
            let caret = state.field.caret_rect(&shown, &look, y.unwrap_or(offset.y));
            if follows {
                show_in_outer_views(context, caret, rect);
                if let Some(field) = field_of(context.store, field) {
                    field.finish_showing();
                }
            }
            if let Some(y) = y {
                scroll_view::stop_at(context.store, scroll_view, Point { x: 0.0, y });
            } else {
                context
                    .store
                    .get_or_insert_with(scroll_view, ScrollViewState::default)
                    .jump_to(offset);
            }
            shared.replace(Some(LaidOut {
                field,
                scroll_view,
                takes_compositions: focused && !look.read_only,
                look,
                shown,
                height,
                colors,
            }));
        });
    }

    fn children(&self) -> &[Box<dyn Widget>] {
        &self.scroll_view
    }

    fn arrange(&self, _context: &mut LayoutContext, rect: Rect) -> Vec<Rect> {
        vec![rect]
    }

    #[cfg(feature = "accessibility")]
    fn accessibility(&self, context: &mut AccessibilityContext) {
        let is_empty = context
            .state::<TextAreaState>()
            .is_none_or(|state| state.text().is_empty());
        context.set_text_field(TextFieldDescription {
            role: Role::MultilineTextInput,
            name: spoken_name(&self.accessibility_label, &self.placeholder),
            placeholder: &self.placeholder,
            is_empty,
            value: None,
            read_only: self.read_only,
        });
    }
}
