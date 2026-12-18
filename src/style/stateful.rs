use super::border::Border;
use super::fill::Fill;
use super::shadow::ShadowStyle;
use crate::geometry::Path;
use crate::style::Color;
use crate::text::TextStyle;
use winit::window::CursorIcon;

pub trait Blend: Clone {
    fn blend(&self, other: &Self, t: f32) -> Self;
}

fn snap<T: Clone>(a: &T, b: &T, t: f32) -> T {
    if t >= 0.5 { b.clone() } else { a.clone() }
}

impl Blend for f32 {
    fn blend(&self, other: &Self, t: f32) -> Self {
        self + (other - self) * t
    }
}

impl Blend for [f32; 2] {
    fn blend(&self, other: &Self, t: f32) -> Self {
        [self[0].blend(&other[0], t), self[1].blend(&other[1], t)]
    }
}

impl Blend for Color {
    fn blend(&self, other: &Self, t: f32) -> Self {
        let from = if self.a <= 0.0 {
            other.with_alpha(0.0)
        } else {
            *self
        };
        let to = if other.a <= 0.0 {
            self.with_alpha(0.0)
        } else {
            *other
        };
        from.lerp(to, t)
    }
}

impl Blend for Border {
    fn blend(&self, other: &Self, t: f32) -> Self {
        Border::new(
            self.width().blend(&other.width(), t),
            self.color().blend(&other.color(), t),
        )
    }
}

impl Blend for Fill {
    fn blend(&self, other: &Self, t: f32) -> Self {
        match (self, other) {
            (Fill::Solid(a), Fill::Solid(b)) => Fill::Solid(a.blend(b, t)),
            _ => snap(self, other, t),
        }
    }
}

impl Blend for ShadowStyle {
    fn blend(&self, other: &Self, t: f32) -> Self {
        self.lerp(*other, t)
    }
}

impl Blend for Option<ShadowStyle> {
    fn blend(&self, other: &Self, t: f32) -> Self {
        ShadowStyle::lerp_opt(*self, *other, t)
    }
}

impl Blend for Option<Fill> {
    fn blend(&self, other: &Self, t: f32) -> Self {
        match (self, other) {
            (Some(a), Some(b)) => Some(a.blend(b, t)),
            (Some(a), None) if t < 1.0 => Some(a.fade(1.0 - t)),
            (None, Some(b)) if t > 0.0 => Some(b.fade(t)),
            _ => snap(self, other, t),
        }
    }
}

impl Blend for Option<Color> {
    fn blend(&self, other: &Self, t: f32) -> Self {
        match (self, other) {
            (Some(a), Some(b)) => Some(a.blend(b, t)),
            _ => snap(self, other, t),
        }
    }
}

impl Blend for Option<[f32; 2]> {
    fn blend(&self, other: &Self, t: f32) -> Self {
        match (self, other) {
            (Some(a), Some(b)) => Some(a.blend(b, t)),
            _ => snap(self, other, t),
        }
    }
}

impl Blend for TextStyle {
    fn blend(&self, other: &Self, t: f32) -> Self {
        let discrete = snap(self, other, t);
        TextStyle {
            color: self.color.blend(&other.color, t),
            font_size: self.font_size.blend(&other.font_size, t),
            line_height: self.line_height.blend(&other.line_height, t),
            ..discrete
        }
    }
}

impl Blend for CursorIcon {
    fn blend(&self, other: &Self, t: f32) -> Self {
        snap(self, other, t)
    }
}

impl Blend for Option<CursorIcon> {
    fn blend(&self, other: &Self, t: f32) -> Self {
        snap(self, other, t)
    }
}

impl Blend for Path {
    fn blend(&self, other: &Self, t: f32) -> Self {
        snap(self, other, t)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct StateWeights {
    hovered: f32,
    pressed: f32,
    focused: f32,
    selected: f32,
    disabled: f32,
}

impl StateWeights {
    pub const IDLE: StateWeights = StateWeights {
        hovered: 0.0,
        pressed: 0.0,
        focused: 0.0,
        selected: 0.0,
        disabled: 0.0,
    };

    pub fn when(on: bool) -> f32 {
        if on { 1.0 } else { 0.0 }
    }

    pub fn hovered(mut self, t: f32) -> Self {
        self.hovered = t;
        self
    }

    pub fn pressed(mut self, t: f32) -> Self {
        self.pressed = t;
        self
    }

    pub fn focused(mut self, t: f32) -> Self {
        self.focused = t;
        self
    }

    pub fn selected(mut self, t: f32) -> Self {
        self.selected = t;
        self
    }

    pub fn disabled(mut self, weight: f32) -> Self {
        self.disabled = weight;
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stateful<T> {
    idle: T,
    hovered: Option<T>,
    pressed: Option<T>,
    focused: Option<T>,
    selected: Option<T>,
    selected_hovered: Option<T>,
    disabled: Option<T>,
}

impl<T> Stateful<T> {
    pub fn new(idle: T) -> Self {
        Stateful {
            idle,
            hovered: None,
            pressed: None,
            focused: None,
            selected: None,
            selected_hovered: None,
            disabled: None,
        }
    }

    pub fn hovered(mut self, value: T) -> Self {
        self.hovered = Some(value);
        self
    }

    pub fn pressed(mut self, value: T) -> Self {
        self.pressed = Some(value);
        self
    }

    pub fn focused(mut self, value: T) -> Self {
        self.focused = Some(value);
        self
    }

    pub fn selected(mut self, value: T) -> Self {
        self.selected = Some(value);
        self
    }

    pub fn selected_hovered(mut self, value: T) -> Self {
        self.selected_hovered = Some(value);
        self
    }

    pub fn disabled(mut self, value: T) -> Self {
        self.disabled = Some(value);
        self
    }

    #[doc(hidden)]
    pub fn or_disabled_from(mut self, base: Stateful<T>) -> Self {
        if self.disabled.is_none() {
            self.disabled = base.disabled;
        }
        self
    }

    pub fn map<U>(&self, f: impl Fn(&T) -> U) -> Stateful<U> {
        Stateful {
            idle: f(&self.idle),
            hovered: self.hovered.as_ref().map(&f),
            pressed: self.pressed.as_ref().map(&f),
            focused: self.focused.as_ref().map(&f),
            selected: self.selected.as_ref().map(&f),
            selected_hovered: self.selected_hovered.as_ref().map(&f),
            disabled: self.disabled.as_ref().map(&f),
        }
    }

    pub fn zip<U, V>(&self, other: &Stateful<U>, f: impl Fn(&T, &U) -> V) -> Stateful<V> {
        let pick = |a: &Option<T>, b: &Option<U>, a_base: &T, b_base: &U| match (a, b) {
            (None, None) => None,
            _ => Some(f(
                a.as_ref().unwrap_or(a_base),
                b.as_ref().unwrap_or(b_base),
            )),
        };
        Stateful {
            idle: f(&self.idle, &other.idle),
            hovered: pick(&self.hovered, &other.hovered, &self.idle, &other.idle),
            pressed: pick(&self.pressed, &other.pressed, &self.idle, &other.idle),
            focused: pick(&self.focused, &other.focused, &self.idle, &other.idle),
            selected: pick(&self.selected, &other.selected, &self.idle, &other.idle),
            selected_hovered: pick(
                &self.selected_hovered,
                &other.selected_hovered,
                self.selected.as_ref().unwrap_or(&self.idle),
                other.selected.as_ref().unwrap_or(&other.idle),
            ),
            disabled: pick(&self.disabled, &other.disabled, &self.idle, &other.idle),
        }
    }

    pub fn values(&self) -> impl Iterator<Item = &T> {
        std::iter::once(&self.idle).chain(
            [
                &self.hovered,
                &self.pressed,
                &self.focused,
                &self.selected,
                &self.selected_hovered,
                &self.disabled,
            ]
            .into_iter()
            .flatten(),
        )
    }
}

impl<T: Blend> Stateful<T> {
    pub fn resolve(&self, weights: StateWeights) -> T {
        let mut value = layer(&self.idle, self.hovered.as_ref(), weights.hovered);
        if let Some(selected) = &self.selected {
            let on = layer(selected, self.selected_hovered.as_ref(), weights.hovered);
            value = mix(value, &on, weights.selected);
        }
        if let Some(focused) = &self.focused {
            value = mix(value, focused, weights.focused);
        }
        if let Some(pressed) = &self.pressed {
            value = mix(value, pressed, weights.pressed);
        }
        if let Some(disabled) = &self.disabled {
            value = mix(value, disabled, weights.disabled);
        }
        value
    }
}

fn layer<T: Blend>(base: &T, over: Option<&T>, weight: f32) -> T {
    match over {
        Some(over) => mix(base.clone(), over, weight),
        None => base.clone(),
    }
}

fn mix<T: Blend>(base: T, over: &T, weight: f32) -> T {
    if weight >= 1.0 {
        over.clone()
    } else if weight > 0.0 {
        base.blend(over, weight)
    } else {
        base
    }
}

impl<T: Default> Default for Stateful<T> {
    fn default() -> Self {
        Stateful::new(T::default())
    }
}

impl<T> From<T> for Stateful<T> {
    fn from(value: T) -> Self {
        Stateful::new(value)
    }
}

impl From<Color> for Stateful<Fill> {
    fn from(color: Color) -> Self {
        Stateful::new(Fill::Solid(color))
    }
}

impl From<Stateful<Color>> for Stateful<Fill> {
    fn from(colors: Stateful<Color>) -> Self {
        colors.map(|c| Fill::Solid(*c))
    }
}

impl From<Fill> for Stateful<Option<Fill>> {
    fn from(fill: Fill) -> Self {
        Stateful::new(Some(fill))
    }
}

impl From<Color> for Stateful<Option<Fill>> {
    fn from(color: Color) -> Self {
        Stateful::new(Some(Fill::Solid(color)))
    }
}

impl From<Stateful<Color>> for Stateful<Option<Fill>> {
    fn from(colors: Stateful<Color>) -> Self {
        colors.map(|c| Some(Fill::Solid(*c)))
    }
}

impl From<Stateful<Fill>> for Stateful<Option<Fill>> {
    fn from(fills: Stateful<Fill>) -> Self {
        fills.map(|f| Some(f.clone()))
    }
}

impl From<CursorIcon> for Stateful<Option<CursorIcon>> {
    fn from(cursor: CursorIcon) -> Self {
        Stateful::new(Some(cursor))
    }
}

impl From<Color> for Stateful<Option<Color>> {
    fn from(color: Color) -> Self {
        Stateful::new(Some(color))
    }
}

impl From<Stateful<Color>> for Stateful<Option<Color>> {
    fn from(colors: Stateful<Color>) -> Self {
        colors.map(|c| Some(*c))
    }
}

impl From<ShadowStyle> for Stateful<Option<ShadowStyle>> {
    fn from(shadow: ShadowStyle) -> Self {
        Stateful::new(Some(shadow))
    }
}

impl From<Stateful<ShadowStyle>> for Stateful<Option<ShadowStyle>> {
    fn from(shadows: Stateful<ShadowStyle>) -> Self {
        shadows.map(|s| Some(*s))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every_state() -> Stateful<f32> {
        Stateful::new(0.0)
            .hovered(1.0)
            .pressed(2.0)
            .selected(3.0)
            .disabled(9.0)
    }

    #[test]
    fn a_full_disabled_weight_wins_over_every_other_state() {
        let weights = StateWeights::IDLE
            .hovered(1.0)
            .pressed(1.0)
            .selected(1.0)
            .disabled(1.0);
        assert_eq!(every_state().resolve(weights), 9.0);
    }

    #[test]
    fn the_disabled_value_is_ignored_while_the_weight_is_zero() {
        let weights = StateWeights::IDLE.pressed(1.0);
        assert_eq!(every_state().resolve(weights), 2.0);
    }
}
