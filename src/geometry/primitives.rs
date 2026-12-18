use crate::Edges;

const SNAP_TOLERANCE: f32 = 0.001;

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
    pub(crate) fn translate(&self, by: Point) -> Rect {
        Rect {
            origin: Point {
                x: self.origin.x + by.x,
                y: self.origin.y + by.y,
            },
            size: self.size,
        }
    }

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

    pub fn inset(&self, edges: Edges) -> Rect {
        Rect::new(
            self.x() + edges.left,
            self.y() + edges.top,
            (self.width() - edges.horizontal()).max(0.0),
            (self.height() - edges.vertical()).max(0.0),
        )
    }
}

/// Nearest whole device pixel
pub(crate) fn snap_to_device_pixel(value: f32, scale_factor: f32) -> f32 {
    (value * scale_factor).round() / scale_factor
}

/// Origin to the nearest device pixel, size rounded UP to whole device pixels.
pub(crate) fn snap_rect_to_device_pixels(rect: Rect, scale_factor: f32) -> Rect {
    let snap_size_up =
        |size: f32| ((size * scale_factor) - SNAP_TOLERANCE).ceil().max(0.0) / scale_factor;
    Rect {
        origin: Point {
            x: snap_to_device_pixel(rect.origin.x, scale_factor),
            y: snap_to_device_pixel(rect.origin.y, scale_factor),
        },
        size: Size {
            width: snap_size_up(rect.size.width),
            height: snap_size_up(rect.size.height),
        },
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

    #[test]
    fn inset_moves_each_side_by_its_own_edge() {
        let edges = Edges {
            top: 1.0,
            right: 2.0,
            bottom: 3.0,
            left: 4.0,
        };
        assert_eq!(
            Rect::new(10.0, 20.0, 100.0, 50.0).inset(edges),
            Rect::new(14.0, 21.0, 94.0, 46.0)
        );
    }

    #[test]
    fn inset_larger_than_the_rect_leaves_an_empty_rect() {
        let edges = Edges {
            top: 30.0,
            right: 40.0,
            bottom: 30.0,
            left: 40.0,
        };
        assert_eq!(
            Rect::new(0.0, 0.0, 50.0, 50.0).inset(edges),
            Rect::new(40.0, 30.0, 0.0, 0.0)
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

    #[test]
    fn snap_rect_with_scale_factor() {
        assert_eq!(
            snap_rect_to_device_pixels(Rect::new(10.3, 4.8, 20.2, 7.1), 2.0),
            Rect::new(10.5, 5.0, 20.5, 7.5)
        );
    }

    #[test]
    fn snap_size_ignores_float_noise() {
        let snapped = snap_rect_to_device_pixels(Rect::new(0.0, 0.0, 20.00001, 10.0), 2.0);
        assert_eq!(
            snapped.size,
            Size {
                width: 20.0,
                height: 10.0
            }
        );
    }
}
