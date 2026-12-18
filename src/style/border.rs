use crate::style::Color;

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Border {
    pub(crate) width: f32,
    pub(crate) color: Color,
}

impl Border {
    pub const NONE: Border = Border {
        width: 0.0,
        color: Color::TRANSPARENT,
    };

    pub fn new(width: f32, color: Color) -> Self {
        Border { width, color }
    }

    pub fn width(self, width: f32) -> Self {
        Border { width, ..self }
    }

    pub fn color(self, color: Color) -> Self {
        Border { color, ..self }
    }

    pub fn lerp(self, other: Border, amount: f32) -> Border {
        Border {
            width: self.width + (other.width - self.width) * amount,
            color: self.color.lerp(other.color, amount),
        }
    }
}

impl Default for Border {
    fn default() -> Self {
        Border::NONE
    }
}
