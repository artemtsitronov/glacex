use super::{LayoutContext, PaintContext, Widget};
use crate::Theme;
use crate::animation::{Fade, Motion};
use crate::draw_queue::ShapeElement;
use crate::geometry::{Constraints, MeasurablePath, Point, Rect, Size, snap_to_device_pixel};
use crate::id::{Id, IntoId};
use crate::style::{Border, Fill, ShadowStyle, StateWeights, Stateful};

const MIN_PRESS_SECONDS: f32 = 0.08;

#[derive(Debug, Clone)]
struct CheckboxState {
    hover: Fade,
    check: Fade,
    checked: bool,
}

impl CheckboxState {
    fn checked(&self) -> bool {
        self.checked
    }
}

#[derive(Debug, Clone)]
pub struct CheckboxStyle {
    fill: Stateful<Fill>,
    border: Stateful<Border>,
    shadow: Stateful<Option<ShadowStyle>>,
    offset: Stateful<[f32; 2]>,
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

impl Default for CheckboxStyle {
    fn default() -> Self {
        Self::from_theme(Theme::default())
    }
}

pub struct Checkbox {
    id: Option<Id>,
    style: Option<CheckboxStyle>, // if None, use the current theme
}

impl Checkbox {
    pub fn new() -> Self {
        Checkbox {
            id: None,
            style: None,
        }
    }

    pub fn id(mut self, id: impl IntoId) -> Self {
        self.id = Some(id.into_id());
        self
    }

    pub fn style(mut self, style: CheckboxStyle) -> Self {
        self.style = Some(style);
        self
    }
}

impl Widget for Checkbox {
    fn explicit_id(&self) -> Option<Id> {
        self.id
    }

    fn measure(&self, cx: &mut LayoutContext, constraints: Constraints) -> Size {
        let m = cx.theme().metrics;

        constraints.constrain(Size {
            width: m.checkbox_size,
            height: m.checkbox_size,
        })
    }

    fn paint(&self, cx: &mut PaintContext<'_>, rect: Rect) {
        let t = cx.theme();
        let themed;
        let style = match &self.style {
            Some(style) => style,
            None => {
                themed = CheckboxStyle::from_theme(t);
                &themed
            }
        };

        let interaction = cx.interaction(rect);

        let dt = cx.dt();
        let scale = cx.scale_factor();
        let state = cx.state_or_init(|| CheckboxState {
            hover: Fade::default(),
            check: Fade::holding(MIN_PRESS_SECONDS),
            checked: false,
        });
        let hover_t = state
            .hover
            .update(interaction.hovered(), dt, Motion::SNAPPY);
        let check_t = state.check.update(state.checked, dt, Motion::SNAPPY);

        if interaction.clicked() {
            state.checked = !state.checked;
        }

        let settled = state.hover.is_settled() && state.check.is_settled();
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
