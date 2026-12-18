use crate::geometry::{Angle, MeasurablePath, Point, Rect};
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
}

#[derive(Debug, Clone)]
pub struct TextElement {
    pub text: String,
    pub style: TextStyle,
    pub position: Point,
    pub bounds: Rect,
}

#[derive(Debug, Clone)]
pub(crate) enum DrawElement {
    Shape(ShapeElement),
    Text(TextElement),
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
