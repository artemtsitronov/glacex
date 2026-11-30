use glyphon::cosmic_text::skrifa::raw::tables::stat::Stat;

use super::{LayoutContext, PaintContext, Widget};
use crate::draw_queue::ShapeElement;
use crate::geometry::{Constraints, MeasurablePath, Point, Rect, Size};
use crate::style::{Color, Fill, StateWeights, Stateful};

const PADDING_X: f32 = 12.0;
const PADDING_Y: f32 = 6.0;
const CORNER_RADIUS: f32 = 4.0;

#[derive(Debug, Clone)]
pub struct ButtonStyle {
    fill: Stateful<Fill>,
}

impl ButtonStyle {
    pub fn new() -> Self {
        let idle: Fill = Color::rgb(50, 50, 40).into();

        ButtonStyle {
            fill: Stateful::new(idle.clone())
                .hovered(idle.lighten(0.10))
                .pressed(idle.darken(0.25)),
        }
    }

    pub fn fill(mut self, fill: impl Into<Stateful<Fill>>) -> Self {
        self.fill = fill.into();
        self
    }
}

impl Default for ButtonStyle {
    fn default() -> Self {
        Self::new()
    }
}

pub struct Button {
    style: ButtonStyle,
    children: Vec<Box<dyn Widget>>, // always exactly one
}

impl Button {
    pub fn new(content: impl Widget + 'static) -> Self {
        Button {
            style: ButtonStyle::new(),
            children: vec![Box::new(content)],
        }
    }

    pub fn style(mut self, style: ButtonStyle) -> Self {
        self.style = style;
        self
    }
}

impl Widget for Button {
    fn measure(&self, cx: &mut LayoutContext, constraints: Constraints) -> Size {
        let content = self.children[0].measure(cx, constraints);
        constraints.constrain(Size {
            width: content.width + PADDING_X * 2.0,
            height: content.height + PADDING_Y * 2.0,
        })
    }

    fn paint(&self, cx: &mut PaintContext<'_>, rect: Rect) {
        let interaction = cx.interaction(rect);

        let weights = StateWeights::IDLE
            .hovered(StateWeights::when(interaction.hovered))
            .pressed(StateWeights::when(interaction.pressed));
        let fill = self.style.fill.resolve(weights);

        let path = MeasurablePath::rect(
            [rect.origin.x, rect.origin.y],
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
