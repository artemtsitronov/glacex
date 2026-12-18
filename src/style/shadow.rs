use super::Color;
use crate::geometry::Point;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowStyle {
    pub(crate) color: Color,
    pub(crate) blur_radius: f32,
    pub(crate) offset: Point,
    pub(crate) spread: f32,
}

impl ShadowStyle {
    pub const fn new(color: Color, blur_radius: f32, offset: Point) -> Self {
        ShadowStyle {
            color,
            blur_radius,
            offset,
            spread: 0.0,
        }
    }

    pub fn color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    pub fn blur_radius(mut self, blur_radius: f32) -> Self {
        self.blur_radius = blur_radius;
        self
    }

    pub fn offset(mut self, offset: Point) -> Self {
        self.offset = offset;
        self
    }

    pub fn spread(mut self, spread: f32) -> Self {
        self.spread = spread;
        self
    }

    pub fn lerp(self, other: ShadowStyle, amount: f32) -> ShadowStyle {
        let amount = amount.clamp(0.0, 1.0);
        let mix = |from: f32, to: f32| from + (to - from) * amount;
        ShadowStyle {
            color: self.color.lerp(other.color, amount),
            blur_radius: mix(self.blur_radius, other.blur_radius),
            offset: Point {
                x: mix(self.offset.x, other.offset.x),
                y: mix(self.offset.y, other.offset.y),
            },
            spread: mix(self.spread, other.spread),
        }
    }

    pub fn lerp_optional(
        from: Option<ShadowStyle>,
        to: Option<ShadowStyle>,
        amount: f32,
    ) -> Option<ShadowStyle> {
        match (from, to) {
            (Some(from), Some(to)) => Some(from.lerp(to, amount)),
            (Some(from), None) => Some(from.lerp(from.color(from.color.with_alpha(0.0)), amount)),
            (None, Some(to)) => Some(to.color(to.color.with_alpha(0.0)).lerp(to, amount)),
            (None, None) => None,
        }
    }
}

impl Default for ShadowStyle {
    fn default() -> Self {
        ShadowStyle::new(Color::rgba(0, 0, 0, 0.5), 8.0, Point { x: 0.0, y: 2.0 })
    }
}
