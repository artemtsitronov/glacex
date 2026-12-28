use std::ops::Range;
use std::time::Instant;

#[cfg(feature = "accessibility")]
use super::AccessibilityContext;
#[cfg(feature = "accessibility")]
use super::text_field::report_text;
use super::text_field::{
    FieldColors, FieldLook, NATURAL_WIDTH, TextField, draw_box, padding, spoken_name, state_weights,
};
use super::{LayoutContext, PaintContext, Widget};
use crate::Theme;
#[cfg(feature = "accessibility")]
use crate::accessibility::{Role, TextFieldDescription};
use crate::advanced::derive_support::mark_changed;
use crate::advanced::{LayoutProps, Style, StyleMask, Widget as WidgetDerive};
use crate::geometry::{Constraints, Rect, Size};
use crate::id::Id;
use crate::input::Platform;
use crate::layout::Edges;
#[cfg(feature = "accessibility")]
use crate::render::masked;
use crate::store::Store;
use crate::style::{Border, Color, CursorIcon, Fill, StateWeights, Stateful};
use crate::text::TextStyle;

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

#[derive(Style, Debug, Clone)]
pub struct TextInputStyle {
    fill: Stateful<Fill>,
    border: Stateful<Border>,
    text_style: Stateful<TextStyle>,
    placeholder_color: Stateful<Color>,
    selection_color: Stateful<Color>,
    caret_color: Stateful<Color>,
    cursor: Stateful<CursorIcon>,
    set: StyleMask,
}

impl TextInputStyle {
    pub fn from_theme(theme: Theme) -> Self {
        let border_width = theme.metrics.border_width;
        let text_style = theme.typography.body;

        TextInputStyle {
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

#[derive(WidgetDerive)]
pub struct TextInput {
    id: Option<Id>,
    disabled: bool,
    focusable: bool,
    default_focused: bool,
    layout: LayoutProps,
    style: TextInputStyle,
    default_text: String,
    placeholder: String,
    accessibility_label: String,
    password: bool,
    read_only: bool,
    max_length: Option<usize>,
}

impl TextInput {
    pub fn new() -> Self {
        TextInput {
            id: None,
            disabled: false,
            focusable: true,
            default_focused: false,
            layout: LayoutProps::default(),
            style: TextInputStyle::new(),
            default_text: String::new(),
            placeholder: String::new(),
            accessibility_label: String::new(),
            password: false,
            read_only: false,
            max_length: None,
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

    pub fn password(mut self, password: bool) -> Self {
        self.password = password;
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

    fn resolved_style(&self, theme: Theme) -> TextInputStyle {
        self.style
            .clone()
            .merge_onto(TextInputStyle::from_theme(theme))
    }
}

impl Default for TextInput {
    fn default() -> Self {
        TextInput::new()
    }
}

fn field_of(store: &mut Store, id: Id) -> Option<&mut TextField> {
    store
        .get::<TextInputState>(id)
        .map(|state| &mut state.field)
}

impl Widget for TextInput {
    fn measure(&self, context: &mut LayoutContext, constraints: Constraints) -> Size {
        let theme = context.theme();
        let padding = padding(theme);
        let text_style = self
            .resolved_style(theme)
            .text_style
            .resolve(StateWeights::IDLE);
        constraints.constrain(Size {
            width: NATURAL_WIDTH,
            height: text_style.line_height + padding.top + padding.bottom,
        })
    }

    fn paint(&self, context: &mut PaintContext<'_>, rect: Rect) {
        let theme = context.theme();
        let style = self.resolved_style(theme);
        let weights = state_weights(context, rect);
        let disabled = context.is_disabled();
        let focused = context.is_focused();
        let field = context.widget_id();

        context.state_or_init(|| TextInputState::new(&self.default_text));
        context.set_cursor_icon(style.cursor.resolve(weights));
        context.ignore_activation();
        context.expect_name(spoken_name(&self.accessibility_label, &self.placeholder));
        if self.read_only {
            context.add_read_only_text_field(field_of, true);
        } else {
            context.add_text_field(field_of, true);
        }

        draw_box(
            context,
            rect,
            style.fill.resolve(weights),
            style.border.resolve(weights),
        );

        let idle = style.text_style.resolve(StateWeights::IDLE);
        let text_style = style.text_style.resolve(weights);
        let look = FieldLook {
            area: rect.inset(Edges {
                top: 0.0,
                bottom: 0.0,
                ..padding(theme)
            }),
            text_style: text_style
                .or_color(theme.text_primary)
                .font_size(idle.font_size)
                .line_height(idle.line_height),
            placeholder: self.placeholder.clone(),
            placeholder_color: style.placeholder_color.resolve(weights),
            password: self.password,
            read_only: self.read_only || disabled,
            max_length: self.max_length,
            focused,
            window_active: !context.window_inactive,
            wheel: context.field_wheel(),
            delta_time: context.delta_time(),
            now: Instant::now(),
            scale_factor: context.scale_factor(),
        };
        let colors = FieldColors {
            selection: style.selection_color.resolve(weights),
            text: look.text_style.color.unwrap_or(theme.text_primary),
            caret: style.caret_color.resolve(weights),
        };
        let hidden_from_input_methods = self.password && Platform::CURRENT != Platform::MacOs;
        let takes_compositions = focused && !look.read_only && !hidden_from_input_methods;
        context.paint_with_fonts(move |context, font_system| {
            let state = context.state_or_init(TextInputState::default);
            let view = state.field.view(font_system, &look);
            if let Some(room) = view.room {
                context.add_scroll_region(rect, room, false);
            }
            view.draw(context, field, colors, takes_compositions);
            #[cfg(feature = "accessibility")]
            report_text(context, field, field_of);
        });
    }

    #[cfg(feature = "accessibility")]
    fn accessibility(&self, context: &mut AccessibilityContext) {
        let (is_empty, value) = context.state::<TextInputState>().map_or_else(
            || (true, String::new()),
            |state| {
                let text = state.text();
                let value = if self.password {
                    masked(text)
                } else {
                    text.to_owned()
                };
                (text.is_empty(), value)
            },
        );
        context.set_text_field(TextFieldDescription {
            role: if self.password {
                Role::PasswordInput
            } else {
                Role::TextInput
            },
            name: spoken_name(&self.accessibility_label, &self.placeholder),
            placeholder: &self.placeholder,
            is_empty,
            value: Some(value),
            read_only: self.read_only,
        });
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
