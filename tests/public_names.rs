use glacex::advanced::{
    AccessibilityContext, Blend, Capabilities, Constraints, KeyPress, LayoutContext, LayoutProps,
    MeasurablePath, PaintContext, PathBuilder, Rect, ShapeElement, Size, State, StateWeights,
    Style, StyleMask, TextElement, Widget as WidgetDerive,
};
use glacex::{
    Align, Angle, App, Border, Button, ButtonStyle, Checkbox, CheckboxState, CheckboxStyle, Color,
    Column, CursorIcon, Edges, Error, Fill, FontFamily, FontWeight, Gradient, GradientKind,
    GradientStop, Id, ImageHandle, Interaction, IntoEdges, IntoId, IntoPixels, Justify, Key, Label,
    Length, Metrics, Modifiers, Point, Row, ScrollView, ScrollViewState, ScrollViewStyle,
    ShadowStyle, Stateful, TextArea, TextAreaState, TextAreaStyle, TextInput, TextInputState,
    TextInputStyle, TextStyle, Theme, Typography, Ui, Widget,
};

#[derive(Style, Clone, Debug)]
struct SwatchStyle {
    fill: Stateful<Fill>,
    border: Stateful<Border>,
    shadow: Stateful<Option<ShadowStyle>>,
    set: StyleMask,
}

impl SwatchStyle {
    fn from_theme(theme: Theme) -> SwatchStyle {
        let metrics: &Metrics = &theme.metrics;
        SwatchStyle {
            fill: Stateful::new(Fill::Solid(theme.idle)).disabled(Fill::Solid(theme.disabled_bg)),
            border: Stateful::new(Border::new(metrics.border_width, theme.border)),
            shadow: Stateful::new(Some(ShadowStyle::new(
                Color::BLACK,
                4.0,
                Point { x: 0.0, y: 1.0 },
            ))),
            set: StyleMask::NONE,
        }
    }
}

#[derive(State, Default)]
struct SwatchState {
    presses: u32,
}

#[derive(WidgetDerive, Default)]
struct Swatch {
    id: Option<Id>,
    disabled: bool,
    layout: LayoutProps,
}

impl Widget for Swatch {
    fn measure(&self, _context: &mut LayoutContext, constraints: Constraints) -> Size {
        constraints.constrain(Size {
            width: 24.0,
            height: 24.0,
        })
    }

    fn paint(&self, context: &mut PaintContext<'_>, rect: Rect) {
        let interaction: Interaction = context.interaction(rect);
        let _drag: Point = interaction.drag_delta();
        let _held: bool = interaction.held();
        let _pressed: bool = interaction.pressed();
        let _released: bool = interaction.released();
        let theme = context.theme();
        let weights = StateWeights::IDLE
            .hovered(StateWeights::when(interaction.hovered()))
            .disabled(StateWeights::when(context.is_disabled()));
        let style = SwatchStyle::new().merge_onto(SwatchStyle::from_theme(theme));
        let path = MeasurablePath::rect(rect, [theme.metrics.radius_sm; 4]);
        let mut shape = ShapeElement::new(path, style.fill.resolve(weights));
        shape.border = style.border.resolve(weights);
        context.draw_shape(shape);
        let underline = PathBuilder::new()
            .move_to(rect.origin)
            .line_to(Point {
                x: rect.origin.x + rect.size.width,
                y: rect.origin.y,
            })
            .stroke_width(2.0)
            .build();
        context.draw_shape(ShapeElement::new(underline, style.fill.resolve(weights)));

        let typography: &Typography = &theme.typography;
        context.draw_text(TextElement {
            text: "swatch".to_string(),
            style: typography.label.font_family(FontFamily::Mono),
            position: rect.origin,
            bounds: rect,
        });
    }

    fn accessibility(&self, _context: &mut AccessibilityContext) {}
}

struct Gallery;

impl App for Gallery {
    fn on_start(&mut self, ui: &mut Ui) {
        ui.set_theme(Theme::default());
    }

    fn view(&self, _ui: &Ui) -> impl Widget {
        Column::new()
            .gap(8)
            .padding(Edges::default())
            .align(Align::Center)
            .justify(Justify::Start)
            .child(Label::new("names"))
            .child(
                Row::new()
                    .child(Button::new("save").style(ButtonStyle::new()))
                    .child(Checkbox::new().style(CheckboxStyle::new()))
                    .child(Swatch::default().width(Length::Fill)),
            )
    }
}

fn halfway<Value: Blend>(from: &Value, to: &Value) -> Value {
    from.blend(to, 0.5)
}

#[test]
fn an_app_can_name_every_root_type_it_uses() {
    let run: fn(Gallery) -> Result<(), Error> = Gallery::run;
    let _ = run;
    let _width: fn(&ImageHandle) -> f32 = ImageHandle::width;
    let _state = std::any::type_name::<CheckboxState>();

    let gradient = Fill::Gradient(Gradient {
        kind: GradientKind::Linear {
            angle: Angle::degrees(90.0),
        },
        stops: vec![
            GradientStop {
                position: 0.0,
                color: Color::RED,
            },
            GradientStop {
                position: 1.0,
                color: Color::BLUE,
            },
        ],
    });
    let text = TextStyle::new().weight(FontWeight::Bold);

    assert!(matches!(gradient, Fill::Gradient(_)));
    assert_ne!(text, TextStyle::new());
    assert_eq!(8.into_pixels(), 8.0);
    assert_eq!([4, 8].into_edges(), [4.0, 8.0].into_edges());
    assert_eq!("save".into_id(), Id::new("save"));
}

#[test]
fn a_widget_author_can_name_every_advanced_type_it_uses() {
    let swatch = Swatch::default().disabled(true);
    let mut state = SwatchState::default();
    state.set_presses(1);

    assert!(swatch.is_disabled());
    assert_eq!(state.presses(), 1);
    assert_eq!(halfway(&0.0_f32, &1.0), 0.5);
}

#[test]
fn an_app_can_name_the_focus_key_and_cursor_api() {
    let _is_focused: fn(&Ui, &'static str) -> bool = |ui, id| ui.is_focused(id);
    let _focused: fn(&Ui) -> Option<Id> = Ui::focused;
    let _focus: fn(&mut Ui, &'static str) = |ui, id| ui.focus(id);
    let _blur: fn(&mut Ui) = Ui::blur;
    let _request_clipboard: fn(&mut Ui) = Ui::request_clipboard;
    let _received_clipboard: fn(&Ui) -> Option<String> = Ui::received_clipboard;
    let _set_clipboard: fn(&mut Ui, &'static str) = Ui::set_clipboard;
    let _focus_next: fn(&mut Ui) = Ui::focus_next;
    let _focus_previous: fn(&mut Ui) = Ui::focus_previous;
    let _key_pressed: fn(&Ui, Key) -> bool = Ui::key_pressed;
    let _key_down: fn(&Ui, Key) -> bool = Ui::key_down;
    let _key_released: fn(&Ui, Key) -> bool = Ui::key_released;
    let _modifiers: fn(&Ui) -> Modifiers = Ui::modifiers;

    let _shift: fn(&Modifiers) -> bool = Modifiers::shift;
    let _control: fn(&Modifiers) -> bool = Modifiers::control;
    let _alt: fn(&Modifiers) -> bool = Modifiers::alt;
    let _super_key: fn(&Modifiers) -> bool = Modifiers::super_key;
    let _command: fn(&Modifiers) -> bool = Modifiers::command;

    let _button = ButtonStyle::new().cursor(CursorIcon::Grab);
    let _checkbox = CheckboxStyle::new().cursor(CursorIcon::Grab);
    let _keys = [
        Key::Character('a'),
        Key::Enter,
        Key::Tab,
        Key::Space,
        Key::Escape,
        Key::Backspace,
        Key::Delete,
        Key::Insert,
        Key::ArrowUp,
        Key::ArrowDown,
        Key::ArrowLeft,
        Key::ArrowRight,
        Key::Home,
        Key::End,
        Key::PageUp,
        Key::PageDown,
        Key::Function(1),
    ];
    let _icons = [
        CursorIcon::Default,
        CursorIcon::Pointer,
        CursorIcon::Text,
        CursorIcon::Grab,
        CursorIcon::Grabbing,
        CursorIcon::NotAllowed,
        CursorIcon::Crosshair,
        CursorIcon::Move,
        CursorIcon::Wait,
        CursorIcon::HorizontalResize,
        CursorIcon::VerticalResize,
        CursorIcon::RisingDiagonalResize,
        CursorIcon::FallingDiagonalResize,
    ];
}

#[test]
fn an_app_can_name_the_interaction_shortcuts() {
    let _shortcuts: [fn(&Ui, &'static str) -> bool; 8] = [
        |ui, id| ui.clicked(id),
        |ui, id| ui.double_clicked(id),
        |ui, id| ui.right_clicked(id),
        |ui, id| ui.pressed(id),
        |ui, id| ui.released(id),
        |ui, id| ui.hovered(id),
        |ui, id| ui.held(id),
        |ui, id| ui.dragging(id),
    ];
    let _drag_delta: fn(&Ui, &'static str) -> Point = |ui, id| ui.drag_delta(id);
}

#[test]
fn a_widget_author_can_name_the_focus_and_cursor_methods() {
    let _is_focused: fn(&PaintContext<'_>) -> bool = |context| context.is_focused();
    let _set_cursor_icon: fn(&mut PaintContext<'_>, CursorIcon) =
        |context, icon| context.set_cursor_icon(icon);
}

#[test]
fn an_app_can_name_the_scroll_view_api() {
    let _view = ScrollView::new("content")
        .vertical(true)
        .horizontal(false)
        .default_offset(Point { x: 0.0, y: 0.0 });
    let _from_theme: fn(Theme) -> ScrollViewStyle = ScrollViewStyle::from_theme;
    let _styled = ScrollView::new("content").style(
        ScrollViewStyle::new()
            .track_fill(Color::BLACK)
            .thumb_fill(Color::WHITE),
    );
    let _offset: fn(&ScrollViewState) -> Point = ScrollViewState::offset;
    let _set_offset: fn(&mut ScrollViewState, Point) = ScrollViewState::set_offset;
    let _max_offset: fn(&ScrollViewState) -> Point = ScrollViewState::max_offset;
}

#[test]
fn a_widget_author_can_name_the_key_press_api() {
    let _key: fn(&KeyPress) -> Option<Key> = KeyPress::key;
    let _text: fn(&KeyPress) -> Option<&str> = KeyPress::text;
    let _modifiers: fn(&KeyPress) -> Modifiers = KeyPress::modifiers;
    let _repeat: fn(&KeyPress) -> bool = KeyPress::repeat;
    let _take_keys: fn(&mut PaintContext<'_>) -> Vec<KeyPress> =
        |context| context.take_keys(|press| press.text().is_some());
}

#[test]
fn a_widget_author_can_name_the_scrolling_methods() {
    let _scroll_delta: fn(&mut PaintContext<'_>, Rect) -> Point =
        |context, rect| context.scroll_delta(rect);
    let _reveal_delta: fn(&mut PaintContext<'_>, Rect) -> Point =
        |context, rect| context.reveal_delta(rect);
}

#[test]
fn an_app_can_name_the_text_input_api() {
    let _input = TextInput::new()
        .id("name")
        .default_text("Ada")
        .placeholder("Name")
        .password(true)
        .read_only(true)
        .max_length(20)
        .style(
            TextInputStyle::new()
                .fill(Fill::Solid(Color::WHITE))
                .border(Border::new(1.0, Color::BLACK))
                .text_style(TextStyle::new())
                .placeholder_color(Color::BLACK)
                .selection_color(Color::BLUE)
                .caret_color(Color::BLACK)
                .cursor(CursorIcon::Text),
        );
    let _from_theme: fn(Theme) -> TextInputStyle = TextInputStyle::from_theme;

    let mut state = TextInputState::default();
    state.set_text("Ada");
    state.set_caret(1);
    state.set_selection(0..2);
    assert_eq!((state.text(), state.selection()), ("Ada", 0..2));
    assert_eq!(state.caret(), 2);
    assert!(!state.changed() && !state.submitted() && !state.cancelled());
}

#[test]
fn an_app_can_name_the_text_area_api() {
    let _area = TextArea::new()
        .id("notes")
        .default_text("Ada\nLovelace")
        .placeholder("Notes")
        .read_only(true)
        .max_length(200)
        .style(
            TextAreaStyle::new()
                .fill(Fill::Solid(Color::WHITE))
                .border(Border::new(1.0, Color::BLACK))
                .text_style(TextStyle::new())
                .placeholder_color(Color::BLACK)
                .selection_color(Color::BLUE)
                .caret_color(Color::BLACK)
                .cursor(CursorIcon::Text),
        );
    let _from_theme: fn(Theme) -> TextAreaStyle = TextAreaStyle::from_theme;

    let mut state = TextAreaState::default();
    state.set_text("Ada\nLovelace");
    state.set_caret(1);
    state.set_selection(0..5);
    state.set_offset(Point { x: 0.0, y: 20.0 });
    assert_eq!((state.text(), state.selection()), ("Ada\nLovelace", 0..5));
    assert_eq!((state.caret(), state.offset().y), (5, 20.0));
    assert_eq!(state.max_offset(), Point::default());
    assert!(!state.changed() && !state.cancelled());
}
