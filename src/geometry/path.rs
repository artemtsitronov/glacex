use crate::style::Fill;
use kurbo::{BezPath, Ellipse, Point, RoundedRect, Shape as KurboShape};
use std::sync::Arc;

#[expect(dead_code, reason = "used by widgets that are not ported to 0.3.0 yet")]
#[derive(Clone, Copy)]
pub(crate) enum Edge {
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq)]
pub enum MeasurablePath {
    Rect(RoundedRect),
    Ellipse(Ellipse),
    Free(BezPath),
    Open { centerline: BezPath, thickness: f32 },
}

impl MeasurablePath {
    pub fn rect(pos: [f32; 2], size: [f32; 2], radii: [f32; 4]) -> Self {
        Self::Rect(RoundedRect::from_origin_size(
            (pos[0] as f64, pos[1] as f64),
            (size[0] as f64, size[1] as f64),
            (
                radii[0] as f64,
                radii[1] as f64,
                radii[2] as f64,
                radii[3] as f64,
            ),
        ))
    }
    pub fn ellipse(pos: [f32; 2], radii: [f32; 2], rot: f32) -> Self {
        Self::Ellipse(Ellipse::new(
            (pos[0] as f64, pos[1] as f64),
            (radii[0] as f64, radii[1] as f64),
            rot as f64,
        ))
    }
    pub fn free(bez_path: BezPath) -> Self {
        Self::Free(bez_path)
    }
    pub fn open(centerline: BezPath, thickness: f32) -> Self {
        Self::Open {
            centerline,
            thickness,
        }
    }

    pub fn contains(&self, point: [f32; 2]) -> bool {
        let p = Point::new(point[0] as f64, point[1] as f64);
        match self {
            Self::Rect(rect) => rect.contains(p),
            Self::Ellipse(ellipse) => ellipse.contains(p),
            Self::Free(bez_path) => bez_path.contains(p),
            Self::Open { .. } => false,
        }
    }
}

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "used by widgets that are not ported to 0.3.0 yet")
)]
#[derive(Clone)]
pub(crate) struct Path(Arc<dyn Fn([f32; 2], [f32; 2]) -> MeasurablePath + Send + Sync>);

#[expect(dead_code, reason = "used by widgets that are not ported to 0.3.0 yet")]
impl Path {
    pub(crate) fn from_fn(
        f: impl Fn([f32; 2], [f32; 2]) -> MeasurablePath + Send + Sync + 'static,
    ) -> Self {
        Path(Arc::new(f))
    }

    pub(crate) fn size(self, size: [f32; 2]) -> Self {
        let inner = self.0;
        Path(Arc::new(move |position, _| inner(position, size)))
    }

    pub(crate) fn width(self, width: f32) -> Self {
        let inner = self.0;
        Path(Arc::new(move |position, [_, height]| {
            inner(position, [width, height])
        }))
    }

    pub(crate) fn height(self, height: f32) -> Self {
        let inner = self.0;
        Path(Arc::new(move |position, [width, _]| {
            inner(position, [width, height])
        }))
    }

    pub(crate) fn offset(self, by: [f32; 2]) -> Self {
        let inner = self.0;
        Path(Arc::new(move |position, size| {
            inner([position[0] + by[0], position[1] + by[1]], size)
        }))
    }

    pub(crate) fn edge(self, edge: Edge, t: f32) -> Self {
        let inner = self.0;
        Path(Arc::new(move |[x, y], [w, h]| match edge {
            Edge::Top => inner([x, y], [w, t]),
            Edge::Bottom => inner([x, y + h - t], [w, t]),
            Edge::Left => inner([x, y], [t, h]),
            Edge::Right => inner([x + w - t, y], [t, h]),
        }))
    }

    pub(crate) fn rect(radii: [f32; 4]) -> Self {
        Path(Arc::new(move |position, size| {
            MeasurablePath::rect(position, size, radii)
        }))
    }

    pub(crate) fn ellipse(rotation_degrees: f32) -> Self {
        Path(Arc::new(move |position, size| {
            let radii = [size[0] * 0.5, size[1] * 0.5];
            MeasurablePath::ellipse(
                [position[0] + radii[0], position[1] + radii[1]],
                radii,
                rotation_degrees.to_radians(),
            )
        }))
    }
}

impl std::ops::Deref for Path {
    type Target = dyn Fn([f32; 2], [f32; 2]) -> MeasurablePath + Send + Sync;

    fn deref(&self) -> &Self::Target {
        &*self.0
    }
}

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "used by widgets that are not ported to 0.3.0 yet")
)]
pub(crate) fn straight_path(length: f32, thickness: f32) -> MeasurablePath {
    let mut path = BezPath::new();
    path.move_to((0.0, 0.0));
    path.line_to((length as f64, 0.0));
    MeasurablePath::open(path, thickness)
}

#[derive(Debug, Clone)]
pub(crate) struct Shape {
    pub(crate) path: MeasurablePath,
    pub(crate) fill: Fill,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_contains() {
        let path = Path::rect([0.0; 4])([10.0, 10.0], [20.0, 20.0]);
        assert!(path.contains([15.0, 15.0]));
        assert!(!path.contains([5.0, 5.0]));
    }

    #[test]
    fn ellipse_is_centered_in_box() {
        let path = Path::ellipse(0.0)([0.0, 0.0], [20.0, 10.0]);
        assert!(path.contains([10.0, 5.0]));
        assert!(!path.contains([1.0, 1.0]));
    }

    #[test]
    fn edge_bottom_and_offset() {
        let path = Path::rect([0.0; 4])
            .edge(Edge::Bottom, 2.0)
            .offset([5.0, 0.0]);
        let shape = path([0.0, 0.0], [10.0, 10.0]);
        assert!(shape.contains([10.0, 9.0]));
        assert!(!shape.contains([10.0, 5.0]));
    }

    #[test]
    fn open_path_contains_nothing() {
        assert!(!straight_path(10.0, 2.0).contains([5.0, 0.0]));
    }
}
