use crate::geometry::{Angle, Point, Rect};
use crate::style::Fill;
use kurbo::{BezPath, Ellipse, Point as KurboPoint, RoundedRect, Shape as KurboShape};

#[derive(Debug, Clone, PartialEq)]
pub struct MeasurablePath {
    shape: PathShape,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PathShape {
    Rect(RoundedRect),
    Ellipse(Ellipse),
    #[expect(dead_code, reason = "free paths are not exposed in 0.3.0 yet")]
    Free(BezPath),
    #[expect(dead_code, reason = "open stroked paths are not exposed in 0.3.0 yet")]
    Open {
        centerline: BezPath,
        thickness: f32,
    },
}

impl MeasurablePath {
    pub fn rect(rect: Rect, radii: [f32; 4]) -> Self {
        Self::from_shape(PathShape::Rect(RoundedRect::from_origin_size(
            (rect.origin.x as f64, rect.origin.y as f64),
            (rect.size.width as f64, rect.size.height as f64),
            (
                radii[0] as f64,
                radii[1] as f64,
                radii[2] as f64,
                radii[3] as f64,
            ),
        )))
    }

    pub fn ellipse(bounds: Rect, rotation: Angle) -> Self {
        let radii = (
            bounds.size.width as f64 / 2.0,
            bounds.size.height as f64 / 2.0,
        );
        let center = (
            bounds.origin.x as f64 + radii.0,
            bounds.origin.y as f64 + radii.1,
        );
        Self::from_shape(PathShape::Ellipse(Ellipse::new(
            center,
            radii,
            rotation.in_radians() as f64,
        )))
    }

    fn from_shape(shape: PathShape) -> Self {
        MeasurablePath { shape }
    }

    pub(crate) fn shape(&self) -> &PathShape {
        &self.shape
    }

    pub fn contains(&self, point: Point) -> bool {
        let kurbo_point = KurboPoint::new(point.x as f64, point.y as f64);
        match &self.shape {
            PathShape::Rect(rect) => rect.contains(kurbo_point),
            PathShape::Ellipse(ellipse) => ellipse.contains(kurbo_point),
            PathShape::Free(bez_path) => bez_path.contains(kurbo_point),
            PathShape::Open { .. } => false,
        }
    }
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
    fn an_ellipse_fills_its_bounds_and_nothing_outside() {
        let ellipse = MeasurablePath::ellipse(Rect::new(10.0, 20.0, 40.0, 20.0), Angle::default());
        assert!(ellipse.contains(Point { x: 30.0, y: 30.0 }));
        assert!(ellipse.contains(Point { x: 11.0, y: 30.0 }));
        assert!(!ellipse.contains(Point { x: 12.0, y: 21.0 }));
        assert!(!ellipse.contains(Point { x: 51.0, y: 30.0 }));
    }

    #[test]
    fn a_quarter_turn_swaps_the_ellipses_extent() {
        let rotated =
            MeasurablePath::ellipse(Rect::new(0.0, 0.0, 40.0, 20.0), Angle::degrees(90.0));
        assert!(rotated.contains(Point { x: 20.0, y: -8.0 }));
        assert!(!rotated.contains(Point { x: 2.0, y: 10.0 }));
    }
}
