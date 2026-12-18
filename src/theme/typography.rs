use super::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Typography {
    /// Big numbers and page titles.
    pub display: TextStyle,
    pub headline: TextStyle,
    pub title: TextStyle,
    pub subtitle: TextStyle,
    /// Default text of a label.
    pub body: TextStyle,
    /// Text inside fields and text areas.
    pub body_small: TextStyle,
    /// Buttons, tabs and accordion headers.
    pub label: TextStyle,
    /// Badges and hints.
    pub caption: TextStyle,
}

const fn style(font_size: f32, line_height: f32, weight: FontWeight) -> TextStyle {
    TextStyle::new()
        .font_size(font_size)
        .line_height(line_height)
        .weight(weight)
}

impl Typography {
    pub const DEFAULT: Typography = Typography {
        display: style(28.0, 34.0, FontWeight::Bold),
        headline: style(22.0, 28.0, FontWeight::Bold),
        title: style(18.0, 24.0, FontWeight::SemiBold),
        subtitle: style(16.0, 22.0, FontWeight::SemiBold),
        body: style(14.0, 20.0, FontWeight::Regular),
        body_small: style(13.0, 20.0, FontWeight::Regular),
        label: style(13.0, 20.0, FontWeight::Medium),
        caption: style(12.0, 16.0, FontWeight::Regular),
    };
}

impl Default for Typography {
    #[inline]
    fn default() -> Self {
        Self::DEFAULT
    }
}
