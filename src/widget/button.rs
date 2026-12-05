use super::{LayoutContext, PaintContext, Widget};
use crate::animation::{Fade, Motion};
use crate::draw_queue::ShapeElement;
use crate::geometry::{Constraints, MeasurablePath, Point, Rect, Size, snap_to_device_pixel};
use crate::id::{Id, IntoId};
use crate::style::{Color, Fill, StateWeights, Stateful};

const PADDING_X: f32 = 12.0;
const PADDING_Y: f32 = 6.0;
const CORNER_RADIUS: f32 = 4.0;
const MIN_PRESS_SECONDS: f32 = 0.08;

#[derive(Debug, Clone)]
struct ButtonState {
    hover: Fade,
    press: Fade,
}

#[derive(Debug, Clone)]
pub struct ButtonStyle {
    fill: Stateful<Fill>,
    offset: Stateful<[f32; 2]>,
}

impl ButtonStyle {
    pub fn new() -> Self {
        let idle: Fill = Color::rgb(50, 50, 40).into();

        ButtonStyle {
            fill: Stateful::new(idle.clone())
                .hovered(idle.lighten(0.10))
                .pressed(idle.darken(0.25)),
            offset: Stateful::new([0.0, 0.0]).pressed([0.0, 2.0]),
        }
    }

    pub fn fill(mut self, fill: impl Into<Stateful<Fill>>) -> Self {
        self.fill = fill.into();
        self
    }

    pub fn offset(mut self, offset: impl Into<Stateful<[f32; 2]>>) -> Self {
        self.offset = offset.into();
        self
    }
}

impl Default for ButtonStyle {
    fn default() -> Self {
        Self::new()
    }
}

pub struct Button {
    id: Option<Id>,
    style: ButtonStyle,
    children: Vec<Box<dyn Widget>>, // always exactly one
}

impl Button {
    pub fn new(content: impl Widget + 'static) -> Self {
        Button {
            id: None,
            style: ButtonStyle::new(),
            children: vec![Box::new(content)],
        }
    }

    pub fn id(mut self, id: impl IntoId) -> Self {
        self.id = Some(id.into_id());
        self
    }

    pub fn style(mut self, style: ButtonStyle) -> Self {
        self.style = style;
        self
    }
}

impl Widget for Button {
    fn explicit_id(&self) -> Option<Id> {
        self.id
    }

    fn measure(&self, cx: &mut LayoutContext, constraints: Constraints) -> Size {
        let content = self.children[0].measure(cx, constraints);
        constraints.constrain(Size {
            width: content.width + PADDING_X * 2.0,
            height: content.height + PADDING_Y * 2.0,
        })
    }

    fn paint(&self, cx: &mut PaintContext<'_>, rect: Rect) {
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
        let fill = self.style.fill.resolve(weights);
        let offset = self
            .style
            .offset
            .resolve(weights)
            .map(|v| snap_to_device_pixel(v, scale));
        cx.offset_children(offset);
        let path = MeasurablePath::rect(
            [rect.origin.x + offset[0], rect.origin.y + offset[1]],
            [rect.size.width, rect.size.height],
            [CORNER_RADIUS; 4],
        );
        cx.draw_shape(ShapeElement::new(path, fill));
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
