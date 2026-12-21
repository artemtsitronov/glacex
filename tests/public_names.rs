use glacex::advanced::{
    AccessibilityContext, Blend, Capabilities, Changed, Constraints, LayoutContext, LayoutProps,
    MeasurablePath, PaintContext, PathBuilder, Rect, ShapeElement, Size, State, StateWeights,
    Style, StyleMask, TextElement, Widget as WidgetDerive,
};
use glacex::{
    Align, Angle, App, Border, Button, ButtonStyle, Checkbox, CheckboxState, CheckboxStyle, Color,
    Column, Edges, Error, Fill, FontFamily, FontWeight, Gradient, GradientKind, GradientStop, Id,
    ImageHandle, Interaction, IntoEdges, IntoId, IntoPixels, Justify, Label, Length, Metrics,
    Point, Row, ShadowStyle, Stateful, TextStyle, Theme, Typography, Ui, Widget,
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
    changed: Changed,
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
    assert!(state.take_changed());
    assert_eq!(halfway(&0.0_f32, &1.0), 0.5);
}
