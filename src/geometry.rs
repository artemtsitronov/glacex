#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rect {
    pub origin: Point,
    pub size: Size,
}

impl Rect {
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Rect {
        Rect {
            origin: Point { x, y },
            size: Size { width, height },
        }
    }

    pub fn x(&self) -> f32 {
        self.origin.x
    }

    pub fn y(&self) -> f32 {
        self.origin.y
    }

    pub fn width(&self) -> f32 {
        self.size.width
    }

    pub fn height(&self) -> f32 {
        self.size.height
    }

    pub fn right(&self) -> f32 {
        self.x() + self.width()
    }

    pub fn bottom(&self) -> f32 {
        self.y() + self.height()
    }

    /// True if the point's inside(topleft edges count, bottomright don't)
    pub fn contains(&self, point: Point) -> bool {
        point.x >= self.x()
            && point.x < self.right()
            && point.y >= self.y()
            && point.y < self.bottom()
    }

    /// The overlapping area, `None` if it's none.
    pub fn intersect(&self, other: Rect) -> Option<Rect> {
        let left = self.x().max(other.x());
        let top = self.y().max(other.y());
        let right = self.right().min(other.right());
        let bottom = self.bottom().min(other.bottom());
        if right <= left || bottom <= top {
            return None;
        }
        Some(Rect::new(left, top, right - left, bottom - top))
    }

    /// Grows rect on every side, adding margin (negative amount shrinks it).
    pub fn inflate(&self, amount: f32) -> Rect {
        Rect::new(
            self.x() - amount,
            self.y() - amount,
            (self.width() + amount * 2.0).max(0.0),
            (self.height() + amount * 2.0).max(0.0),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Constraints {
    pub min: Size,
    pub max: Size,
}

impl Constraints {
    pub fn new(min: Size, max: Size) -> Constraints {
        Constraints { min, max }
    }

    /// Exactly this size (min = max)
    pub fn exact(size: Size) -> Constraints {
        Constraints {
            min: size,
            max: size,
        }
    }

    /// Anything from zero to max
    pub fn loose(max: Size) -> Constraints {
        Constraints {
            min: Size::default(),
            max,
        }
    }

    /// Force a size in allowed range
    pub fn constrain(&self, size: Size) -> Size {
        Size {
            width: size.width.max(self.min.width).min(self.max.width),
            height: size.height.max(self.min.height).min(self.max.height),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aliases_read_through() {
        let r = Rect::new(10.0, 20.0, 30.0, 40.0);
        assert_eq!(
            (r.x(), r.y(), r.width(), r.height()),
            (10.0, 20.0, 30.0, 40.0)
        );
        assert_eq!((r.right(), r.bottom()), (40.0, 60.0));
    }

    #[test]
    fn contains_edges() {
        let r = Rect::new(0.0, 0.0, 10.0, 10.0);
        assert!(r.contains(Point { x: 0.0, y: 0.0 }));
        assert!(r.contains(Point { x: 9.9, y: 9.9 }));
        assert!(!r.contains(Point { x: 10.0, y: 5.0 }));
    }

    #[test]
    fn intersect_overlap() {
        let a = Rect::new(0.0, 0.0, 10.0, 10.0);
        let b = Rect::new(5.0, 5.0, 10.0, 10.0);
        assert_eq!(a.intersect(b), Some(Rect::new(5.0, 5.0, 5.0, 5.0)));
    }

    #[test]
    fn intersect_none_when_apart_or_touching() {
        let a = Rect::new(0.0, 0.0, 10.0, 10.0);
        assert_eq!(a.intersect(Rect::new(20.0, 0.0, 5.0, 5.0)), None);
        assert_eq!(a.intersect(Rect::new(10.0, 0.0, 5.0, 5.0)), None);
    }

    #[test]
    fn inflate_grows_and_clamps() {
        let r = Rect::new(10.0, 10.0, 20.0, 20.0);
        assert_eq!(r.inflate(5.0), Rect::new(5.0, 5.0, 30.0, 30.0));
        assert_eq!(
            r.inflate(-50.0).size,
            Size {
                width: 0.0,
                height: 0.0
            }
        );
    }

    fn size(width: f32, height: f32) -> Size {
        Size { width, height }
    }

    #[test]
    fn exact_forces_the_size() {
        let c = Constraints::exact(size(10.0, 20.0));
        assert_eq!(c.constrain(size(1.0, 1.0)), size(10.0, 20.0));
        assert_eq!(c.constrain(size(99.0, 99.0)), size(10.0, 20.0));
    }

    #[test]
    fn loose_allows_smaller() {
        let c = Constraints::loose(size(100.0, 100.0));
        assert_eq!(c.constrain(size(50.0, 50.0)), size(50.0, 50.0));
    }

    #[test]
    fn loose_caps_larger() {
        let c = Constraints::loose(size(100.0, 100.0));
        assert_eq!(c.constrain(size(150.0, 50.0)), size(100.0, 50.0));
    }

    #[test]
    fn min_pushes_up() {
        let c = Constraints::new(size(20.0, 20.0), size(100.0, 100.0));
        assert_eq!(c.constrain(size(5.0, 5.0)), size(20.0, 20.0));
    }

    #[test]
    fn bad_pair_does_not_panic_and_max_wins() {
        let c = Constraints::new(size(50.0, 50.0), size(10.0, 10.0));
        assert_eq!(c.constrain(size(30.0, 30.0)), size(10.0, 10.0));
    }

    #[test]
    fn infinite_max_lets_anything_through() {
        let c = Constraints::loose(size(f32::INFINITY, f32::INFINITY));
        assert_eq!(c.constrain(size(5000.0, 9000.0)), size(5000.0, 9000.0));
    }

    #[test]
    fn infinite_height_only() {
        let c = Constraints::loose(size(100.0, f32::INFINITY));
        assert_eq!(c.constrain(size(300.0, 9000.0)), size(100.0, 9000.0));
    }
}

/*
use crate::fill::Fill;
use kurbo::{BezPath, Ellipse, Point, RoundedRect, Shape as KurboShape};
use std::sync::Arc;

#[derive(Clone, Copy)]
pub enum Edge {
    // don't judge me, I needed this for tabs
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

#[derive(Clone)]
pub struct Path(Arc<dyn Fn([f32; 2], [f32; 2]) -> MeasurablePath + Send + Sync>);

impl Path {
    pub fn from_fn(
        f: impl Fn([f32; 2], [f32; 2]) -> MeasurablePath + Send + Sync + 'static,
    ) -> Self {
        Path(Arc::new(f))
    }

    pub fn size(self, size: [f32; 2]) -> Self {
        let inner = self.0;
        Path(Arc::new(move |position, _| inner(position, size)))
    }

    pub fn width(self, width: f32) -> Self {
        let inner = self.0;
        Path(Arc::new(move |position, [_, height]| {
            inner(position, [width, height])
        }))
    }

    pub fn height(self, height: f32) -> Self {
        let inner = self.0;
        Path(Arc::new(move |position, [width, _]| {
            inner(position, [width, height])
        }))
    }

    pub fn offset(self, by: [f32; 2]) -> Self {
        let inner = self.0;
        Path(Arc::new(move |position, size| {
            inner([position[0] + by[0], position[1] + by[1]], size)
        }))
    }

    pub fn edge(self, edge: Edge, t: f32) -> Self {
        let inner = self.0;
        Path(Arc::new(move |[x, y], [w, h]| match edge {
            Edge::Top => inner([x, y], [w, t]),
            Edge::Bottom => inner([x, y + h - t], [w, t]),
            Edge::Left => inner([x, y], [t, h]),
            Edge::Right => inner([x + w - t, y], [t, h]),
        }))
    }

    pub fn rect(radii: [f32; 4]) -> Self {
        Path(Arc::new(move |position, size| {
            MeasurablePath::rect(position, size, radii)
        }))
    }

    pub fn ellipse(rotation_degrees: f32) -> Self {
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

pub fn straight_path(length: f32, thickness: f32) -> MeasurablePath {
    let mut path = BezPath::new();
    path.move_to((0.0, 0.0));
    path.line_to((length as f64, 0.0));
    MeasurablePath::open(path, thickness)
}

#[macro_export]
macro_rules! straight_path {
    ($length:expr, $thickness:expr) => {
        $crate::straight_path($length, $thickness)
    };
}

#[derive(Debug, Clone)]
pub struct Shape {
    pub path: MeasurablePath,
    pub fill: Fill,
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
*/
// Old code - keeping here for now.
// It will go in render/path.rs or smth like this
