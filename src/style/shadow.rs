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

    pub fn lerp(self, other: ShadowStyle, t: f32) -> ShadowStyle {
        let t = t.clamp(0.0, 1.0);
        let mix = |a: f32, b: f32| a + (b - a) * t;
        ShadowStyle {
            color: self.color.lerp(other.color, t),
            blur_radius: mix(self.blur_radius, other.blur_radius),
            offset: Point {
                x: mix(self.offset.x, other.offset.x),
                y: mix(self.offset.y, other.offset.y),
            },
            spread: mix(self.spread, other.spread),
        }
    }

    pub fn lerp_opt(a: Option<ShadowStyle>, b: Option<ShadowStyle>, t: f32) -> Option<ShadowStyle> {
        match (a, b) {
            (Some(a), Some(b)) => Some(a.lerp(b, t)),
            (Some(a), None) => Some(a.lerp(a.color(a.color.with_alpha(0.0)), t)),
            (None, Some(b)) => Some(b.color(b.color.with_alpha(0.0)).lerp(b, t)),
            (None, None) => None,
        }
    }
}

impl Default for ShadowStyle {
    fn default() -> Self {
        ShadowStyle::new(Color::rgba(0, 0, 0, 0.5), 8.0, Point { x: 0.0, y: 2.0 })
    }
}
