use crate::style::Color;
use crate::text::{FontWeight, TextStyle};

mod metrics;
mod shadows;
mod themes;
mod typography;

pub use metrics::Metrics;
pub use typography::Typography;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    pub name: &'static str,
    pub is_dark: bool,

    pub bg_canvas: Color,
    pub surface: Color,
    pub surface_subtle: Color,
    pub surface_elevated: Color,

    // secondary
    pub idle: Color,
    pub hovered: Color,
    pub pressed: Color,

    // primary
    pub active: Color,
    pub active_hover: Color,
    pub active_pressed: Color,

    pub accent: Color,
    pub accent_hover: Color,
    pub accent_pressed: Color,

    pub disabled_bg: Color,
    pub disabled_border: Color,
    pub disabled_text: Color,

    pub border_faint: Color,
    pub border: Color,
    pub border_strong: Color,
    pub border_strong_hover: Color,
    pub focus_border: Color,

    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_muted: Color,

    pub success: Color,
    pub warning: Color,
    pub error: Color,

    pub shadow_ambient: Color,
    pub shadow_key: Color,
    pub selection: Color,

    pub metrics: Metrics,
    pub typography: Typography,
}

impl Default for Theme {
    #[inline]
    fn default() -> Self {
        Self::CATPPUCCIN_MOCHA
    }
}

impl Theme {
    pub fn all() -> &'static [Theme] {
        &[
            Self::NORD,
            Self::DRACULA,
            Self::SOLARIZED_DARK,
            Self::GRUVBOX_DARK,
            Self::TOKYO_NIGHT,
            Self::CATPPUCCIN_MOCHA,
            Self::ROSE_PINE,
            Self::MIDNIGHT,
            Self::ONE_DARK,
            Self::SOLARIZED_LIGHT,
            Self::GRUVBOX_LIGHT,
            Self::CATPPUCCIN_LATTE,
            Self::ONE_LIGHT,
        ]
    }

    pub fn on_active(&self) -> Color {
        if self.is_dark {
            Color::rgb(5, 10, 10)
        } else {
            Color::rgb(245, 249, 250)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channels(color: Color) -> [f32; 3] {
        [color.r, color.g, color.b]
    }

    fn luminance(color: Color) -> f32 {
        let [r, g, b] = channels(color).map(|c| {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    // WCAG contrast ratio between two colours: 1.0 (identical) to 21.0 (black on white).
    fn contrast(a: Color, b: Color) -> f32 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn theme_names_are_unique_because_blocks_get_copied() {
        let mut names: Vec<_> = Theme::all().iter().map(|theme| theme.name).collect();
        names.sort_unstable();
        let count = names.len();
        names.dedup();
        assert_eq!(names.len(), count, "two themes share a name");
    }

    #[test]
    fn is_dark_agrees_with_how_dark_the_canvas_is() {
        for theme in Theme::all() {
            let canvas_is_dark = luminance(theme.bg_canvas) < 0.2;
            assert_eq!(theme.is_dark, canvas_is_dark, "{}", theme.name);
        }
    }

    #[test]
    fn body_text_is_readable_on_every_surface() {
        let mut misses = Vec::new();
        for theme in Theme::all() {
            for (surface_name, surface) in [
                ("bg_canvas", theme.bg_canvas),
                ("surface", theme.surface),
                ("surface_subtle", theme.surface_subtle),
                ("surface_elevated", theme.surface_elevated),
            ] {
                for (text_name, text, minimum) in [
                    ("text_primary", theme.text_primary, 6.0),
                    ("text_secondary", theme.text_secondary, 4.0),
                ] {
                    let ratio = contrast(text, surface);
                    if ratio < minimum {
                        misses.push(format!(
                            "{}: {text_name} on {surface_name} is {ratio:.2} (needs {minimum})",
                            theme.name
                        ));
                    }
                }
            }
            let ratio = contrast(theme.text_muted, theme.surface);
            if ratio < 3.0 {
                misses.push(format!(
                    "{}: text_muted on surface is {ratio:.2} (needs 3)",
                    theme.name
                ));
            }
        }
        assert!(misses.is_empty(), "\n{}", misses.join("\n"));
    }

    #[test]
    fn text_on_the_primary_fill_is_readable_in_every_state() {
        for theme in Theme::all() {
            for (state, fill) in [
                ("active", theme.active),
                ("active_hover", theme.active_hover),
                ("active_pressed", theme.active_pressed),
            ] {
                let ratio = contrast(theme.on_active(), fill);
                assert!(
                    ratio >= 4.5,
                    "{}: on_active on {state} is {ratio:.2}",
                    theme.name
                );
            }
        }
    }

    #[test]
    fn every_interactive_state_looks_different_from_the_one_before() {
        for theme in Theme::all() {
            for (name, states) in [
                ("secondary", [theme.idle, theme.hovered, theme.pressed]),
                (
                    "primary",
                    [theme.active, theme.active_hover, theme.active_pressed],
                ),
                (
                    "accent",
                    [theme.accent, theme.accent_hover, theme.accent_pressed],
                ),
            ] {
                assert_ne!(
                    states[0], states[1],
                    "{}: {name} idle equals hover",
                    theme.name
                );
                assert_ne!(
                    states[1], states[2],
                    "{}: {name} hover equals pressed",
                    theme.name
                );
            }
        }
    }
}
