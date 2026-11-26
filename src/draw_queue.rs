use crate::geometry::MeasurablePath;
use crate::style::{Border, Fill};
use crate::text::TextStyle;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Layer(pub i16);

impl Layer {
    pub const BASE: Layer = Layer(0);
    pub const OVERLAY: Layer = Layer(100);
}

#[derive(Debug, Clone)]
pub struct ShapeElement {
    pub path: MeasurablePath,
    pub fill: Fill,
    pub border: Border,
    pub blur_radius: f32,
    pub sharp: bool,
    pub rotation: f32,
    pub reveal: f32,
    pub clip: [f32; 4],
}

impl ShapeElement {
    pub fn new(path: MeasurablePath, fill: Fill) -> Self {
        ShapeElement {
            path,
            fill,
            border: Border::NONE,
            blur_radius: 0.0,
            sharp: false,
            rotation: 0.0,
            reveal: 1.0,
            clip: [0.0, 0.0, f32::MAX, f32::MAX],
        }
    }
}

#[derive(Debug, Clone)]
pub struct TextElement {
    pub text: String,
    pub style: TextStyle,
    pub position: [f32; 2],
    pub bounds: [f32; 4],
}

#[derive(Debug, Clone)]
pub enum DrawElement {
    Shape(ShapeElement),
    Text(TextElement),
}

#[derive(Debug, Default)]
pub struct DrawQueue {
    elements: Vec<(Layer, DrawElement)>,
}

impl DrawQueue {
    pub fn push(&mut self, layer: Layer, element: DrawElement) {
        self.elements.push((layer, element));
    }

    pub fn sort_by_layer(&mut self) {
        self.elements.sort_by_key(|(layer, _)| *layer);
    }

    pub fn iter(&self) -> impl Iterator<Item = &(Layer, DrawElement)> {
        self.elements.iter()
    }

    pub fn len(&self) -> usize {
        self.elements.len()
    }

    pub fn is_empty(&self) -> bool {
        self.elements.is_empty()
    }

    pub fn clear(&mut self) {
        self.elements.clear();
    }
}
