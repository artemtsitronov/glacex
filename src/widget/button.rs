use super::{LayoutContext, PaintContext, Widget};
use crate::Theme;
use crate::animation::{Fade, Motion};
use crate::draw_queue::ShapeElement;
use crate::geometry::{Constraints, MeasurablePath, Point, Rect, Size, snap_to_device_pixel};
use crate::id::{Id, IntoId};
use crate::style::{Border, Fill, ShadowStyle, StateWeights, Stateful};

const MIN_PRESS_SECONDS: f32 = 0.08;

#[derive(Debug, Clone)]
struct ButtonState {
    hover: Fade,
    press: Fade,
}

#[derive(Debug, Clone)]
pub struct ButtonStyle {
    fill: Stateful<Fill>,
    border: Stateful<Border>,
    shadow: Stateful<Option<ShadowStyle>>,
    offset: Stateful<[f32; 2]>,
}

impl ButtonStyle {
    pub fn from_theme(t: Theme) -> Self {
        ButtonStyle {
            fill: Stateful::new(Fill::Solid(t.idle))
                .hovered(Fill::Solid(t.hovered))
                .pressed(Fill::Solid(t.pressed)),
            border: Stateful::new(Border::new(t.metrics.border_width, t.border))
                .hovered(Border::new(t.metrics.border_width, t.border_strong))
                .pressed(Border::new(t.metrics.border_width, t.border_strong)),
            shadow: Stateful::new(Some(t.shadow_xs())),
            offset: Stateful::new([0.0, 0.0]).pressed([0.0, 2.0]),
        }
    }

    pub fn fill(mut self, fill: impl Into<Stateful<Fill>>) -> Self {
        self.fill = fill.into();
        self
    }

    pub fn border(mut self, border: impl Into<Stateful<Border>>) -> Self {
        self.border = border.into();
        self
    }
    pub fn shadow(mut self, shadow: impl Into<Stateful<Option<ShadowStyle>>>) -> Self {
        self.shadow = shadow.into();
        self
    }

    pub fn offset(mut self, offset: impl Into<Stateful<[f32; 2]>>) -> Self {
        self.offset = offset.into();
        self
    }
}

impl Default for ButtonStyle {
    fn default() -> Self {
        Self::from_theme(Theme::default())
    }
}

pub struct Button {
    id: Option<Id>,
    style: Option<ButtonStyle>,     // if None, use the current theme
    children: Vec<Box<dyn Widget>>, // always exactly one
}

impl Button {
    pub fn new(content: impl Widget + 'static) -> Self {
        Button {
            id: None,
            style: None,
            children: vec![Box::new(content)],
        }
    }

    pub fn id(mut self, id: impl IntoId) -> Self {
        self.id = Some(id.into_id());
        self
    }

    pub fn style(mut self, style: ButtonStyle) -> Self {
        self.style = Some(style);
        self
    }
}

impl Widget for Button {
    fn explicit_id(&self) -> Option<Id> {
        self.id
    }

    fn measure(&self, cx: &mut LayoutContext, constraints: Constraints) -> Size {
        let m = cx.theme().metrics;

        let content = self.children[0].measure(cx, constraints);
        constraints.constrain(Size {
            width: content.width + m.control_pad_x * 2.0,
            height: content.height + m.control_pad_y * 2.0,
        })
    }

    fn paint(&self, cx: &mut PaintContext<'_>, rect: Rect) {
        let t = cx.theme();
        let themed;
        let style = match &self.style {
            Some(style) => style,
            None => {
                themed = ButtonStyle::from_theme(t);
                &themed
            }
        };

        let interaction = cx.interaction(rect);

        let dt = cx.dt();
        let scale = cx.scale_factor();
        let state = cx.state_or_init(|| ButtonState {
            hover: Fade::default(),
            press: Fade::holding(MIN_PRESS_SECONDS),
        });
        let hover_t = state
            .hover
            .update(interaction.hovered(), dt, Motion::SNAPPY);
        let press_t = state
            .press
            .update(interaction.pressed(), dt, Motion::SNAPPY);
        let settled = state.hover.is_settled() && state.press.is_settled();
        if !settled {
            cx.request_frame();
        }

        let weights = StateWeights::IDLE.hovered(hover_t).pressed(press_t);
        let fill = style.fill.resolve(weights);
        let offset = style
            .offset
            .resolve(weights)
            .map(|v| snap_to_device_pixel(v, scale));
        cx.offset_children(offset);

        let origin = [rect.origin.x + offset[0], rect.origin.y + offset[1]];
        let size = [rect.size.width, rect.size.height];
        let radius = [t.metrics.radius_sm; 4];

        if let Some(s) = style.shadow.resolve(weights) {
            let path = MeasurablePath::rect(
                [
                    origin[0] + s.offset[0] - s.spread,
                    origin[1] + s.offset[1] - s.spread,
                ],
                [
                    (size[0] + s.spread * 2.0).max(0.0),
                    (size[1] + s.spread * 2.0).max(0.0),
                ],
                radius,
            );
            let mut shadow = ShapeElement::new(path, Fill::Solid(s.color));
            shadow.blur_radius = s.blur_radius;
            cx.draw_shape(shadow);
        }

        let mut shape = ShapeElement::new(MeasurablePath::rect(origin, size, radius), fill);
        shape.border = style.border.resolve(weights);
        cx.draw_shape(shape);
    }

    fn arrange(&self, cx: &mut LayoutContext<'_>, rect: Rect) -> Vec<Rect> {
        let content = self.children[0].measure(cx, Constraints::loose(rect.size));
        vec![Rect {
            origin: Point {
                x: rect.origin.x + (rect.size.width - content.width) / 2.0,
                y: rect.origin.y + (rect.size.height - content.height) / 2.0,
            },
            size: content,
        }]
    }

    fn children(&self) -> &[Box<dyn Widget>] {
        &self.children
    }
}
