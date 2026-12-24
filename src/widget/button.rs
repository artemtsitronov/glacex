#[cfg(feature = "accessibility")]
use super::AccessibilityContext;
use super::placement::{constraints_inside, measure_child, rect_in_slot, size_around};
use super::{LayoutContext, PaintContext, Widget};
use crate::Theme;
#[cfg(feature = "accessibility")]
use crate::accessibility::Role;
use crate::advanced::{LayoutProps, Style, StyleMask, Widget as WidgetDerive};
use crate::animation::{Fade, Motion};
use crate::draw_queue::ShapeElement;
use crate::geometry::{Constraints, MeasurablePath, Point, Rect, Size, snap_to_device_pixel};
use crate::id::Id;
use crate::layout::Edges;
use crate::style::{Border, CursorIcon, Fill, ShadowStyle, StateWeights, Stateful};

const MIN_PRESS_SECONDS: f32 = 0.08;

#[derive(Debug, Clone)]
struct ButtonState {
    hover: Fade,
    press: Fade,
}

#[derive(Style, Debug, Clone)]
pub struct ButtonStyle {
    fill: Stateful<Fill>,
    border: Stateful<Border>,
    shadow: Stateful<Option<ShadowStyle>>,
    offset: Stateful<Point>,
    cursor: Stateful<CursorIcon>,
    set: StyleMask,
}

impl ButtonStyle {
    pub fn from_theme(theme: Theme) -> Self {
        let border_width = theme.metrics.border_width;

        ButtonStyle {
            fill: Stateful::new(Fill::Solid(theme.idle))
                .hovered(Fill::Solid(theme.hovered))
                .pressed(Fill::Solid(theme.pressed))
                .disabled(Fill::Solid(theme.disabled_bg)),
            border: Stateful::new(Border::new(border_width, theme.border))
                .hovered(Border::new(border_width, theme.border_strong))
                .pressed(Border::new(border_width, theme.border_strong))
                .disabled(Border::new(border_width, theme.disabled_border)),
            shadow: Stateful::new(Some(theme.shadow_xs())).disabled(None),
            offset: Stateful::new(Point::default()).pressed(Point { x: 0.0, y: 2.0 }),
            cursor: Stateful::new(CursorIcon::Pointer).disabled(CursorIcon::Default),
            set: StyleMask::NONE,
        }
    }
}

#[derive(WidgetDerive)]
pub struct Button {
    id: Option<Id>,
    disabled: bool,
    focusable: bool,
    default_focused: bool,
    layout: LayoutProps,
    style: ButtonStyle,
    children: Vec<Box<dyn Widget>>, // always exactly one
}

impl Button {
    pub fn new(content: impl Widget + 'static) -> Self {
        Button {
            id: None,
            disabled: false,
            focusable: true,
            default_focused: false,
            layout: LayoutProps::default(),
            style: ButtonStyle::new(),
            children: vec![Box::new(content)],
        }
    }

    fn resolved_padding(&self, theme: Theme) -> Edges {
        self.layout.padding_or(Edges {
            top: theme.metrics.control_pad_y,
            right: theme.metrics.control_pad_x,
            bottom: theme.metrics.control_pad_y,
            left: theme.metrics.control_pad_x,
        })
    }
}

impl Widget for Button {
    fn measure(&self, context: &mut LayoutContext, constraints: Constraints) -> Size {
        let padding = self.resolved_padding(context.theme());
        let available = constraints_inside(constraints, padding);
        let content = measure_child(
            self.children[0].as_ref(),
            context,
            Constraints::loose(available.max),
        );
        constraints.constrain(size_around(content, padding))
    }

    fn paint(&self, context: &mut PaintContext<'_>, rect: Rect) {
        let theme = context.theme();
        let style = self
            .style
            .clone()
            .merge_onto(ButtonStyle::from_theme(theme));
        let interaction = context.interaction(rect);
        let disabled = context.is_disabled();
        let focused = context.is_focused();
        let delta_time = context.delta_time();
        let scale_factor = context.scale_factor();

        let state = context.state_or_init(|| ButtonState {
            hover: Fade::default(),
            press: Fade::holding(MIN_PRESS_SECONDS),
        });
        let hover_weight = state
            .hover
            .update(interaction.hovered(), delta_time, Motion::SNAPPY);
        let press_weight = state
            .press
            .update(interaction.pressed(), delta_time, Motion::SNAPPY);
        let settled = state.hover.is_settled() && state.press.is_settled();
        if !settled {
            context.request_frame();
        }

        let weights = StateWeights::IDLE
            .hovered(hover_weight)
            .pressed(press_weight)
            .focused(StateWeights::when(focused))
            .disabled(StateWeights::when(disabled));
        context.set_cursor_icon(
            style.cursor.resolve(
                StateWeights::IDLE
                    .hovered(1.0)
                    .pressed(StateWeights::when(interaction.pressed()))
                    .focused(StateWeights::when(focused))
                    .disabled(StateWeights::when(disabled)),
            ),
        );
        let offset = style.offset.resolve(weights);
        let offset = Point {
            x: snap_to_device_pixel(offset.x, scale_factor),
            y: snap_to_device_pixel(offset.y, scale_factor),
        };
        context.offset_children(offset);

        let fill = style.fill.resolve(weights);
        let border = style.border.resolve(weights);
        let shadow = style.shadow.resolve(weights);

        let body = rect.translate(offset);
        let radius = [theme.metrics.radius_sm; 4];
        context.outline_focus(
            body.inflate(border.width),
            radius.map(|radius| radius + border.width),
        );

        if let Some(shadow) = shadow {
            let path =
                MeasurablePath::rect(body.translate(shadow.offset).inflate(shadow.spread), radius);
            let mut shadow_shape = ShapeElement::new(path, Fill::Solid(shadow.color));
            shadow_shape.blur_radius = shadow.blur_radius;
            context.draw_shape(shadow_shape);
        }

        let mut shape = ShapeElement::new(MeasurablePath::rect(body, radius), fill);
        shape.border = border;
        context.draw_shape(shape);
    }

    fn arrange(&self, context: &mut LayoutContext<'_>, rect: Rect) -> Vec<Rect> {
        let area = rect.inset(self.resolved_padding(context.theme()));
        let content = self.children[0].as_ref();
        let outer = measure_child(content, context, Constraints::loose(area.size));
        let slot = Rect {
            origin: Point {
                x: area.origin.x + (area.size.width - outer.width) / 2.0,
                y: area.origin.y + (area.size.height - outer.height) / 2.0,
            },
            size: outer,
        };
        vec![rect_in_slot(content, slot)]
    }

    fn children(&self) -> &[Box<dyn Widget>] {
        &self.children
    }

    #[cfg(feature = "accessibility")]
    fn accessibility(&self, context: &mut AccessibilityContext) {
        context.set_role(Role::Button);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Color;
    use crate::test_util::{FakeText, fixed};

    fn measure(button: &Button) -> Size {
        button.measure(
            &mut LayoutContext::new(&mut FakeText::new(), Theme::default()),
            Constraints::loose(Size {
                width: 500.0,
                height: 500.0,
            }),
        )
    }

    #[test]
    fn the_default_padding_comes_from_the_theme() {
        let metrics = Theme::default().metrics;
        assert_eq!(
            measure(&Button::new(fixed(40.0, 20.0))),
            Size {
                width: 40.0 + metrics.control_pad_x * 2.0,
                height: 20.0 + metrics.control_pad_y * 2.0,
            }
        );
    }

    #[test]
    fn an_explicit_padding_replaces_the_default() {
        assert_eq!(
            measure(&Button::new(fixed(40.0, 20.0)).padding(5)),
            Size {
                width: 50.0,
                height: 30.0
            }
        );
    }

    fn disabled_colour(style: ButtonStyle) -> Color {
        let theme = Theme::default();
        let merged = style.merge_onto(ButtonStyle::from_theme(theme));
        match merged.fill.resolve(StateWeights::IDLE.disabled(1.0)) {
            Fill::Solid(colour) => colour,
            other => panic!("expected a solid fill, found {other:?}"),
        }
    }

    #[test]
    fn a_disabled_button_uses_the_themes_disabled_fill_unless_the_style_sets_one() {
        let theme = Theme::default();
        assert_eq!(disabled_colour(ButtonStyle::new()), theme.disabled_bg);
        assert_eq!(
            disabled_colour(ButtonStyle::new().fill(Color::RED)),
            theme.disabled_bg
        );
        assert_eq!(
            disabled_colour(
                ButtonStyle::new().fill(
                    Stateful::new(Fill::Solid(Color::RED)).disabled(Fill::Solid(Color::BLUE))
                )
            ),
            Color::BLUE
        );
    }
}
