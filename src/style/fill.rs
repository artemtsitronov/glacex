use crate::geometry::{Angle, Point, Size};
use crate::style::Color;

#[derive(Debug, Clone, Copy)]
pub struct GradientStop {
    pub position: f32,
    pub color: Color,
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum GradientKind {
    Linear { angle: Angle },
    Radial { center: Point, radius: f32 },
    Conic { center: Point },
    Mesh { corners: [Color; 4] }, // order: [top right] [top left] [bottom left] [bottom right]
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum GradientHandle {
    Ramp {
        row: u32,
    },
    #[expect(dead_code, reason = "mesh gradients are not drawn yet")]
    Mesh {
        tile_index: u32,
    },
}

#[derive(Debug, Clone)]
pub struct Gradient {
    pub kind: GradientKind,
    pub stops: Vec<GradientStop>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImageHandle {
    pub(crate) atlas_uv: [f32; 4],
    pub(crate) width: u32,
    pub(crate) height: u32,
}

impl ImageHandle {
    // yeah, I'm sorry, but how do you expect me to come up with a joke, for the `ImageHandle` name!?
    pub fn width(&self) -> f32 {
        self.width as f32
    }
    pub fn height(&self) -> f32 {
        self.height as f32
    }
    pub fn size(&self) -> Size {
        Size {
            width: self.width as f32,
            height: self.height as f32,
        }
    }
    pub fn scale(&self, factor: f32) -> Size {
        Size {
            width: self.width as f32 * factor,
            height: self.height as f32 * factor,
        }
    }
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum Fill {
    Solid(Color),
    Gradient(Gradient),
    Image(ImageHandle),
}

impl From<Color> for Fill {
    fn from(color: Color) -> Self {
        Fill::Solid(color)
    }
}

impl Fill {
    pub fn lerp(&self, other: &Fill, amount: f32) -> Fill {
        match (self, other) {
            (Fill::Solid(a), Fill::Solid(b)) => Fill::Solid(a.lerp(*b, amount)),
            _ if amount >= 0.5 => other.clone(),
            _ => self.clone(),
        }
    }

    pub fn fade(&self, alpha: f32) -> Fill {
        match self {
            Fill::Solid(color) => Fill::Solid(color.with_alpha(color.a * alpha)),
            Fill::Gradient(gradient) => {
                let mut g = gradient.clone();
                for stop in &mut g.stops {
                    stop.color = stop.color.with_alpha(stop.color.a * alpha);
                }
                Fill::Gradient(g)
            }
            Fill::Image(image) => Fill::Image(*image),
        }
    }

    pub fn darken(&self, amount: f32) -> Fill {
        match self {
            Fill::Solid(color) => Fill::Solid(color.darken(amount)),
            Fill::Gradient(gradient) => {
                let mut g = gradient.clone();
                for stop in &mut g.stops {
                    stop.color = stop.color.darken(amount);
                }
                Fill::Gradient(g)
            }
            Fill::Image(image) => Fill::Image(*image),
        }
    }

    pub fn lighten(&self, amount: f32) -> Fill {
        match self {
            Fill::Solid(color) => Fill::Solid(color.lighten(amount)),
            Fill::Gradient(gradient) => {
                let mut g = gradient.clone();
                for stop in &mut g.stops {
                    stop.color = stop.color.lighten(amount);
                }
                Fill::Gradient(g)
            }
            Fill::Image(image) => Fill::Image(*image),
        }
    }
}
