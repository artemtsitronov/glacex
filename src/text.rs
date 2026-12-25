use crate::style::Color;
use glyphon::{Attrs, Family, FontSystem, Metrics, Weight};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum FontFamily {
    Default,
    Mono,
    Custom(&'static str),
}

impl FontFamily {
    pub(crate) fn to_glyphon(self) -> Family<'static> {
        match self {
            FontFamily::Default => Family::Name("Geist"),
            FontFamily::Mono => Family::Name("Geist Mono"),
            FontFamily::Custom(name) => Family::Name(name),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
#[non_exhaustive]
pub enum FontWeight {
    #[default]
    Regular,
    Medium,
    SemiBold,
    Bold,
}

impl FontWeight {
    pub(crate) fn to_glyphon(self) -> Weight {
        match self {
            FontWeight::Regular => Weight::NORMAL,
            FontWeight::Medium => Weight::MEDIUM,
            FontWeight::SemiBold => Weight::SEMIBOLD,
            FontWeight::Bold => Weight::BOLD,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle {
    pub(crate) font_family: FontFamily,
    pub(crate) color: Option<Color>,
    pub(crate) font_size: f32,
    pub(crate) line_height: f32,
    pub(crate) weight: FontWeight,
}

impl TextStyle {
    pub const fn new() -> Self {
        Self {
            font_family: FontFamily::Default,
            color: None,
            font_size: 14.0,
            line_height: 20.0,
            weight: FontWeight::Regular,
        }
    }
    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }
    pub(crate) fn or_color(mut self, color: Color) -> Self {
        self.color = Some(self.color.unwrap_or(color));
        self
    }
    pub const fn font_size(mut self, font_size: f32) -> Self {
        self.font_size = font_size;
        self
    }
    pub const fn line_height(mut self, line_height: f32) -> Self {
        self.line_height = line_height;
        self
    }
    pub const fn weight(mut self, weight: FontWeight) -> Self {
        self.weight = weight;
        self
    }
    pub const fn font_family(mut self, font_family: FontFamily) -> Self {
        self.font_family = font_family;
        self
    }

    pub(crate) fn to_metrics(self) -> Metrics {
        Metrics::new(self.font_size, self.line_height)
    }

    pub(crate) fn to_attributes(self) -> Attrs<'static> {
        Attrs::new()
            .weight(self.weight.to_glyphon())
            .family(self.font_family.to_glyphon())
    }

    pub(crate) fn has_same_shape(&self, other: &TextStyle) -> bool {
        TextStyle {
            color: other.color,
            ..*self
        } == *other
    }
}

impl Default for TextStyle {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug)]
pub(crate) enum FontError {
    #[expect(dead_code, reason = "custom fonts (ui.add_font) are not written yet")]
    Io(std::io::Error),
    Invalid,
}

/// Measures text for layout
pub(crate) trait TextMeasurer {
    /// Width of the text (logical pixels)
    fn measure(&mut self, text: &str, style: &TextStyle) -> f32;

    /// Line height (logical pixels)
    fn line_height(&self) -> f32;

    fn font_system(&mut self) -> &mut FontSystem;
}
