use crate::layout::IntoPixels;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Length {
    #[default]
    Auto, // as big as the content wants
    Fill,         // all the space the parent offers
    Fixed(f32),   // exactly this many pixels
    Percent(f32), // the space the parent offers in percents
}

impl Length {
    pub const AUTO: Length = Length::Auto;
    pub const FILL: Length = Length::Fill;

    pub fn percent(percent: impl IntoPixels) -> Length {
        Length::Percent(percent.into_pixels())
    }

    /// Turns the request into pixels.
    /// `available` is the space the parent offers, `content` is what the widget wants.
    pub(crate) fn resolve(&self, available: f32, content: f32) -> f32 {
        match self {
            Length::Auto => content,
            Length::Fill | Length::Percent(_) if available.is_infinite() => content,
            Length::Fill => available,
            Length::Fixed(v) => *v,
            Length::Percent(percent) => available * percent / 100.0,
        }
    }
}

impl From<f32> for Length {
    // Fixed
    fn from(value: f32) -> Length {
        Length::Fixed(value)
    }
}
impl From<u32> for Length {
    fn from(value: u32) -> Length {
        Length::Fixed(value as f32)
    }
}
impl From<i32> for Length {
    fn from(value: i32) -> Length {
        Length::Fixed(value as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_and_percent_need_finite_space() {
        assert_eq!(Length::Fill.resolve(200.0, 50.0), 200.0);
        assert_eq!(Length::percent(50).resolve(200.0, 50.0), 100.0);
        assert_eq!(Length::Fill.resolve(f32::INFINITY, 50.0), 50.0);
        assert_eq!(Length::Percent(50.0).resolve(f32::INFINITY, 50.0), 50.0);
        assert_eq!(Length::Fixed(30.0).resolve(f32::INFINITY, 50.0), 30.0);
    }
}
