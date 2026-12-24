#[cfg(feature = "accessibility")]
use super::AccessibilityContext;
use super::{LayoutContext, PaintContext, Widget};
#[cfg(feature = "accessibility")]
use crate::accessibility::Role;
use crate::advanced::{Changed, State, Style, StyleMask, Widget as WidgetDerive};
use crate::animation::{Fade, Motion};
use crate::draw_queue::ShapeElement;
use crate::geometry::{
    Angle, Constraints, MeasurablePath, Point, Rect, Size, snap_to_device_pixel,
};
use crate::id::Id;
use crate::layout::LayoutProps;
use crate::store::Store;
use crate::style::{Border, CursorIcon, Fill, ShadowStyle, StateWeights, Stateful};
use crate::{Color, Theme};

// two strokes draw in sequence, left arm then right arm; progress goes 0 to 1
fn draw_checkmark(
    context: &mut PaintContext<'_>,
    center: [f32; 2],
    progress: f32,
    color: Color,
    size: f32,
) {
    let scale = size / 18.0; // the points below are for an 18px box
    let color = color.with_alpha(progress.clamp(0.0, 1.0));
    let width = 2.0 * scale;

    let left = [center[0] - 4.0 * scale, center[1] + 0.5 * scale];
    let valley = [center[0] - 1.2 * scale, center[1] + 3.2 * scale];
    let right = [center[0] + 4.6 * scale, center[1] - 3.4 * scale];

    let left_progress = ease_out_cubic((progress / 0.42).clamp(0.0, 1.0));
    if left_progress > 0.01 {
        draw_stroke(
            context,
            left,
            lerp2(left, valley, left_progress),
            width,
            color,
        );
    }
    if progress > 0.32 {
        let right_progress = ease_out_cubic(((progress - 0.32) / 0.68).clamp(0.0, 1.0));
        draw_stroke(
            context,
            valley,
            lerp2(valley, right, right_progress),
            width,
            color,
        );
    }
}

fn draw_stroke(
    context: &mut PaintContext<'_>,
    start: [f32; 2],
    end: [f32; 2],
    width: f32,
    color: Color,
) {
    let (delta_x, delta_y) = (end[0] - start[0], end[1] - start[1]);
    let length = (delta_x * delta_x + delta_y * delta_y).sqrt();
    if length < 0.2 {
        return;
    }
    let middle = [(start[0] + end[0]) / 2.0, (start[1] + end[1]) / 2.0];
    let path = MeasurablePath::rect(
        Rect::new(
            middle[0] - length / 2.0,
            middle[1] - width / 2.0,
            length,
            width,
        ),
        [width / 2.0; 4],
    );
    let mut shape = ShapeElement::new(path, Fill::Solid(color));
    shape.rotation = Angle::radians(delta_y.atan2(delta_x));
    context.draw_shape(shape);
}

fn lerp2(from: [f32; 2], to: [f32; 2], progress: f32) -> [f32; 2] {
    [
        from[0] + (to[0] - from[0]) * progress,
        from[1] + (to[1] - from[1]) * progress,
    ]
}

fn ease_out_cubic(progress: f32) -> f32 {
    1.0 - (1.0 - progress).powi(3)
}

#[derive(State, Debug, Clone, Default)]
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
    offset: Stateful<Point>,
    cursor: Stateful<CursorIcon>,
    set: StyleMask,
}

impl CheckboxStyle {
    pub fn from_theme(theme: Theme) -> Self {
        let border_width = theme.metrics.border_width;

        CheckboxStyle {
            fill: Stateful::new(Fill::Solid(theme.idle))
                .hovered(Fill::Solid(theme.hovered))
                .selected(Fill::Solid(theme.accent))
                .selected_hovered(Fill::Solid(theme.accent_hover))
                .disabled(Fill::Solid(theme.disabled_bg)),
            border: Stateful::new(Border::new(border_width, theme.border))
                .hovered(Border::new(border_width, theme.border_strong))
                .selected(Border::new(border_width, theme.border_strong))
                .selected_hovered(Border::new(border_width, theme.border_strong_hover))
                .disabled(Border::new(border_width, theme.disabled_border)),
            shadow: Stateful::new(Some(theme.shadow_xs())).disabled(None),
            offset: Stateful::new(Point::default()).pressed(Point { x: 0.0, y: 2.0 }),
            cursor: Stateful::new(CursorIcon::Pointer).disabled(CursorIcon::Default),
            set: StyleMask::NONE,
        }
    }
}

#[derive(WidgetDerive)]
pub struct Checkbox {
    id: Option<Id>,
    disabled: bool,
    focusable: bool,
    default_focused: bool,
    layout: LayoutProps,
    style: CheckboxStyle,
    default_checked: bool,
}

impl Checkbox {
    pub fn new() -> Self {
        Checkbox {
            id: None,
            disabled: false,
            focusable: true,
            default_focused: false,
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

fn toggle(store: &mut Store, id: Id) {
    if let Some(state) = store.get::<CheckboxState>(id) {
        state.set_checked(!state.checked());
    }
}

impl Default for Checkbox {
    fn default() -> Self {
        Checkbox::new()
    }
}

impl Widget for Checkbox {
    fn measure(&self, context: &mut LayoutContext, constraints: Constraints) -> Size {
        let metrics = context.theme().metrics;

        constraints.constrain(Size {
            width: metrics.checkbox_size,
            height: metrics.checkbox_size,
        })
    }

    fn paint(&self, context: &mut PaintContext<'_>, rect: Rect) {
        let theme = context.theme();
        let style = self
            .style
            .clone()
            .merge_onto(CheckboxStyle::from_theme(theme));
        let interaction = context.interaction(rect);
        let disabled = context.is_disabled();
        let focused = context.is_focused();
        let delta_time = context.delta_time();
        let scale_factor = context.scale_factor();

        let default_checked = self.default_checked;
        let checked = context
            .state_or_init(|| CheckboxState {
                checked: default_checked,
                changed: Changed::default(),
            })
            .checked();
        context.on_click(toggle);

        let animation = context.state_or_init(|| CheckboxAnim {
            hover: Fade::default(),
            check: Fade::default(),
        });
        let hover_weight =
            animation
                .hover
                .update(interaction.hovered(), delta_time, Motion::SNAPPY);
        let check_weight = animation.check.update(checked, delta_time, Motion::SNAPPY);
        let settled = animation.hover.is_settled() && animation.check.is_settled();
        if !settled {
            context.request_frame();
        }

        let weights = StateWeights::IDLE
            .hovered(hover_weight)
            .selected(check_weight)
            .focused(StateWeights::when(focused))
            .disabled(StateWeights::when(disabled));
        context.set_cursor_icon(
            style.cursor.resolve(
                StateWeights::IDLE
                    .hovered(1.0)
                    .pressed(StateWeights::when(interaction.pressed()))
                    .selected(StateWeights::when(checked))
                    .focused(StateWeights::when(focused))
                    .disabled(StateWeights::when(disabled)),
            ),
        );
        let offset = style.offset.resolve(weights);
        let offset = Point {
            x: snap_to_device_pixel(offset.x, scale_factor),
            y: snap_to_device_pixel(offset.y, scale_factor),
        };

        let fill = style.fill.resolve(weights);
        let border = style.border.resolve(weights);
        let shadow = style.shadow.resolve(weights);
        let checkmark_color = if disabled {
            theme.disabled_text
        } else {
            theme.on_active()
        };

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

        let center = [
            body.origin.x + body.size.width / 2.0,
            body.origin.y + body.size.height / 2.0,
        ];
        draw_checkmark(
            context,
            center,
            check_weight,
            checkmark_color,
            body.size.width,
        );
    }

    #[cfg(feature = "accessibility")]
    fn accessibility(&self, context: &mut AccessibilityContext) {
        context.set_role(Role::CheckBox);
        let checked = context
            .state::<CheckboxState>()
            .is_some_and(|state| state.checked());
        context.set_checked(checked);
    }
}
