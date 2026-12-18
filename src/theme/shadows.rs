use super::Theme;
use crate::geometry::Point;
use crate::style::ShadowStyle;

impl Theme {
    pub fn shadow_xs(&self) -> ShadowStyle {
        ShadowStyle::new(self.shadow_ambient, 2.0, Point { x: 0.0, y: 1.0 })
    }

    pub fn shadow_sm(&self) -> ShadowStyle {
        ShadowStyle::new(self.shadow_ambient, 6.0, Point { x: 0.0, y: 1.0 })
    }

    pub fn shadow_md(&self) -> ShadowStyle {
        ShadowStyle::new(self.shadow_ambient, 12.0, Point { x: 0.0, y: 3.0 })
    }

    pub fn shadow_lg(&self) -> ShadowStyle {
        ShadowStyle::new(self.shadow_ambient, 24.0, Point { x: 0.0, y: 6.0 })
    }
}
