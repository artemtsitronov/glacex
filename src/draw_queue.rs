use std::sync::Arc;

use glyphon::Buffer;

use crate::geometry::{Angle, MeasurablePath, Point, Rect, Size};
use crate::style::{Border, Fill};
use crate::text::TextStyle;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Layer(pub(crate) i16);

impl Layer {
    pub(crate) const BASE: Layer = Layer(0);
    pub(crate) const OVERLAY: Layer = Layer(100);
}

#[derive(Debug, Clone)]
pub struct ShapeElement {
    pub path: MeasurablePath,
    pub fill: Fill,
    pub border: Border,
    pub blur_radius: f32,
    pub sharp: bool,
    pub rotation: Angle,
    pub reveal: f32,
    pub clip: Option<Rect>,
}

impl ShapeElement {
    pub fn new(path: MeasurablePath, fill: Fill) -> Self {
        ShapeElement {
            path,
            fill,
            border: Border::NONE,
            blur_radius: 0.0,
            sharp: false,
            rotation: Angle::default(),
            reveal: 1.0,
            clip: None,
        }
    }

    pub(crate) fn painted_bounds(&self) -> Rect {
        const ANTIALIASING: f32 = 4.0;
        let bounds = self.path.bounds();
        let edge = (self.blur_radius * 2.0).max(self.border.width) + ANTIALIASING;
        if self.rotation.in_radians() == 0.0 {
            return bounds.inflate(edge);
        }
        let Size { width, height } = bounds.size;
        let diagonal = width.hypot(height);
        Rect::new(
            bounds.x() + (width - diagonal) / 2.0,
            bounds.y() + (height - diagonal) / 2.0,
            diagonal,
            diagonal,
        )
        .inflate(edge)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::Color;

    #[test]
    fn painted_bounds_include_blur_borders_and_rotation() {
        let bounds_of = |change: fn(&mut ShapeElement)| {
            let path = MeasurablePath::rect(Rect::new(100.0, 100.0, 30.0, 40.0), [0.0; 4]);
            let mut shape = ShapeElement::new(path, Fill::Solid(Color::RED));
            change(&mut shape);
            shape.painted_bounds()
        };
        assert_eq!(bounds_of(|_| {}), Rect::new(96.0, 96.0, 38.0, 48.0));
        assert_eq!(
            bounds_of(|shape| shape.blur_radius = 10.0),
            Rect::new(76.0, 76.0, 78.0, 88.0)
        );
        assert_eq!(
            bounds_of(|shape| shape.border = Border::new(6.0, Color::RED)),
            Rect::new(90.0, 90.0, 50.0, 60.0)
        );
        assert_eq!(
            bounds_of(|shape| shape.rotation = Angle::degrees(90.0)),
            Rect::new(86.0, 91.0, 58.0, 58.0)
        );
    }
}

#[derive(Debug, Clone)]
pub struct TextElement {
    pub text: String,
    pub style: TextStyle,
    pub position: Point,
    pub bounds: Rect,
}

#[derive(Debug, Clone)]
pub(crate) struct QueuedText {
    pub(crate) text: String,
    pub(crate) style: TextStyle,
    pub(crate) position: Point,
    pub(crate) bounds: Rect,
    pub(crate) laid_out: Option<Arc<Buffer>>,
}

#[derive(Debug, Clone)]
pub(crate) enum DrawElement {
    Shape(ShapeElement),
    Text(QueuedText),
}

#[derive(Debug, Default)]
pub(crate) struct DrawQueue {
    elements: Vec<(Layer, DrawElement)>,
}

impl DrawQueue {
    pub(crate) fn push(&mut self, layer: Layer, element: DrawElement) {
        self.elements.push((layer, element));
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &(Layer, DrawElement)> {
        self.elements.iter()
    }

    pub(crate) fn clear(&mut self) {
        self.elements.clear();
    }
}
