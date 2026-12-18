use super::placement::{constraints_inside, measure_child, rect_in_slot, size_around};
use super::{LayoutContext, PaintContext, Widget};
use crate::Theme;
use crate::advanced::{LayoutProps, Stateful, Style, StyleMask, Widget as WidgetDerive};
use crate::animation::{Fade, Motion};
use crate::draw_queue::ShapeElement;
use crate::geometry::{Constraints, MeasurablePath, Point, Rect, Size, snap_to_device_pixel};
use crate::id::Id;
use crate::layout::Edges;
use crate::style::{Border, Fill, ShadowStyle, StateWeights};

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
    offset: Stateful<[f32; 2]>,
    set: StyleMask,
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
            set: StyleMask::NONE,
        }
    }
}

#[derive(WidgetDerive)]
#[widget(focusable)]
pub struct Button {
    id: Option<Id>,
    disabled: bool,
    layout: LayoutProps,
    style: ButtonStyle,
    children: Vec<Box<dyn Widget>>, // always exactly one
}

impl Button {
    pub fn new(content: impl Widget + 'static) -> Self {
        Button {
            id: None,
            disabled: false,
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

    fn paint(&self, cx: &mut PaintContext<'_>, rect: Rect) {
        let t = cx.theme();
        let style = self.style.clone().merge_onto(ButtonStyle::from_theme(t));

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
}

#[cfg(test)]
mod tests {
    use super::*;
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
            measure(&Button::new(fixed(40.0, 20.0)).padding(5u32)),
            Size {
                width: 50.0,
                height: 30.0
            }
        );
    }
}
