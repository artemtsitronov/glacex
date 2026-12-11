use super::{LayoutContext, PaintContext, Widget};
use crate::advanced::{Changed, State, Style, StyleMask, Widget as WidgetDerive};
use crate::animation::{Fade, Motion};
use crate::draw_queue::ShapeElement;
use crate::geometry::{Constraints, MeasurablePath, Rect, Size, snap_to_device_pixel};
use crate::id::Id;
use crate::style::{Border, Fill, ShadowStyle, StateWeights, Stateful};
use crate::{LayoutProps, Theme};

#[derive(State, Debug, Clone)]
pub struct CheckboxState {
    checked: bool,
    changed: Changed,
}

pub(crate) struct CheckboxAnim {
    hover: Fade,
    check: Fade,
}

#[derive(Style, Debug, Clone)]
pub struct CheckboxStyle {
    fill: Stateful<Fill>,
    border: Stateful<Border>,
    shadow: Stateful<Option<ShadowStyle>>,
    offset: Stateful<[f32; 2]>,
    set: StyleMask,
}

impl CheckboxStyle {
    pub fn from_theme(t: Theme) -> Self {
        let w = t.metrics.border_width;

        CheckboxStyle {
            fill: Stateful::new(Fill::Solid(t.idle))
                .hovered(Fill::Solid(t.hovered))
                .selected(Fill::Solid(t.accent))
                .selected_hovered(Fill::Solid(t.accent_hover)),
            border: Stateful::new(Border::new(w, t.border))
                .hovered(Border::new(w, t.border_strong))
                .selected(Border::new(w, t.border_strong))
                .selected_hovered(Border::new(w, t.border_strong_hover)),
            shadow: Stateful::new(Some(t.shadow_xs())),
            offset: Stateful::new([0.0, 0.0]).pressed([0.0, 2.0]),
            set: StyleMask::NONE,
        }
    }
}

#[derive(WidgetDerive)]
#[widget(focusable)]
pub struct Checkbox {
    id: Option<Id>,
    disabled: bool,
    layout: LayoutProps,
    style: CheckboxStyle,
    default_checked: bool,
}

impl Checkbox {
    pub fn new() -> Self {
        Checkbox {
            id: None,
            disabled: false,
            layout: LayoutProps::default(),
            style: CheckboxStyle::new(),
            default_checked: false,
        }
    }

    pub fn default_checked(mut self, value: bool) -> Self {
        self.default_checked = value;
        self
    }
}

impl Widget for Checkbox {
    fn measure(&self, cx: &mut LayoutContext, constraints: Constraints) -> Size {
        let m = cx.theme().metrics;

        constraints.constrain(Size {
            width: m.checkbox_size,
            height: m.checkbox_size,
        })
    }

    fn paint(&self, cx: &mut PaintContext<'_>, rect: Rect) {
        let t = cx.theme();
        let style = self.style.clone().merge_onto(CheckboxStyle::from_theme(t));

        let interaction = cx.interaction(rect);

        let dt = cx.dt();
        let scale = cx.scale_factor();
        let default_checked = self.default_checked;
        let checked = {
            let state = cx.state_or_init(|| CheckboxState {
                checked: default_checked,
                changed: Changed::default(),
            });
            if interaction.clicked() {
                state.set_checked(!state.checked()); // marks changed, so the app can notice
            }
            state.checked()
        };

        let anim = cx.state_or_init(|| CheckboxAnim {
            hover: Fade::default(),
            check: Fade::default(),
        });
        let hover_t = anim.hover.update(interaction.hovered(), dt, Motion::SNAPPY);
        let check_t = anim.check.update(checked, dt, Motion::SNAPPY);
        let settled = anim.hover.is_settled() && anim.check.is_settled();
        if !settled {
            cx.request_frame();
        }

        let weights = StateWeights::IDLE.hovered(hover_t).selected(check_t);
        let fill = style.fill.resolve(weights);
        let offset = style
            .offset
            .resolve(weights)
            .map(|v| snap_to_device_pixel(v, scale));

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
}
