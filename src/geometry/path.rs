use crate::geometry::{Angle, Point, Rect};
use crate::style::Fill;
use kurbo::{
    BezPath, Ellipse, ParamCurveNearest, PathEl, Point as KurboPoint, RoundedRect,
    Shape as KurboShape,
};
use std::fmt;

#[derive(Clone, PartialEq)]
pub struct MeasurablePath {
    shape: PathShape,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PathShape {
    Rect(RoundedRect),
    Ellipse(Ellipse),
    Free(BezPath),
    Open { centerline: BezPath, thickness: f32 },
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

    pub(crate) fn bounds(&self) -> Rect {
        let bounds = match &self.shape {
            PathShape::Rect(rect) => rect.rect(),
            PathShape::Ellipse(ellipse) => ellipse.bounding_box(),
            PathShape::Free(bez_path) => bez_path.bounding_box(),
            PathShape::Open {
                centerline,
                thickness,
            } => centerline.bounding_box().inset(*thickness as f64 / 2.0),
        };
        Rect::new(
            bounds.x0 as f32,
            bounds.y0 as f32,
            bounds.width() as f32,
            bounds.height() as f32,
        )
    }

    pub(crate) fn is_empty(&self) -> bool {
        match &self.shape {
            PathShape::Free(bez_path)
            | PathShape::Open {
                centerline: bez_path,
                ..
            } => bez_path.is_empty(),
            PathShape::Rect(_) | PathShape::Ellipse(_) => false,
        }
    }

    pub fn contains(&self, point: Point) -> bool {
        let kurbo_point = KurboPoint::new(point.x as f64, point.y as f64);
        match &self.shape {
            PathShape::Rect(rect) => rect.contains(kurbo_point),
            PathShape::Ellipse(ellipse) => ellipse.contains(kurbo_point),
            PathShape::Free(bez_path) => bez_path.contains(kurbo_point),
            PathShape::Open {
                centerline,
                thickness,
            } => {
                let half_width = *thickness as f64 / 2.0;
                centerline.segments().any(|segment| {
                    segment.nearest(kurbo_point, 1e-3).distance_sq <= half_width * half_width
                })
            }
        }
    }
}

#[derive(Clone)]
pub struct PathBuilder {
    path: BezPath,
    piece_start: KurboPoint,
    stroke_width: f32,
}

impl fmt::Debug for MeasurablePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MeasurablePath").finish_non_exhaustive()
    }
}

impl fmt::Debug for PathBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PathBuilder").finish_non_exhaustive()
    }
}

impl Default for PathBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl PathBuilder {
    pub fn new() -> Self {
        PathBuilder {
            path: BezPath::new(),
            piece_start: KurboPoint::ZERO,
            stroke_width: 1.0,
        }
    }

    pub fn move_to(mut self, point: Point) -> Self {
        self.piece_start = to_kurbo(point);
        self.path.move_to(self.piece_start);
        self
    }

    pub fn line_to(mut self, point: Point) -> Self {
        if self.start_piece(point) {
            self.path.line_to(to_kurbo(point));
        }
        self
    }

    pub fn quadratic_to(mut self, control: Point, to: Point) -> Self {
        self.start_piece(control);
        self.path.quad_to(to_kurbo(control), to_kurbo(to));
        self
    }

    pub fn cubic_to(mut self, first_control: Point, second_control: Point, to: Point) -> Self {
        self.start_piece(first_control);
        self.path.curve_to(
            to_kurbo(first_control),
            to_kurbo(second_control),
            to_kurbo(to),
        );
        self
    }

    pub fn close(mut self) -> Self {
        if !matches!(self.path.elements().last(), None | Some(PathEl::ClosePath)) {
            self.path.close_path();
        }
        self
    }

    pub fn stroke_width(mut self, stroke_width: f32) -> Self {
        self.stroke_width = stroke_width.max(0.0);
        self
    }

    pub fn build(self) -> MeasurablePath {
        if has_open_piece(&self.path) {
            MeasurablePath::from_shape(PathShape::Open {
                centerline: self.path,
                thickness: self.stroke_width,
            })
        } else {
            MeasurablePath::from_shape(PathShape::Free(self.path))
        }
    }

    fn start_piece(&mut self, first_point: Point) -> bool {
        match self.path.elements().last() {
            None => {
                self.piece_start = to_kurbo(first_point);
                self.path.move_to(self.piece_start);
                false
            }
            Some(PathEl::ClosePath) => {
                self.path.move_to(self.piece_start);
                true
            }
            Some(_) => true,
        }
    }
}

fn to_kurbo(point: Point) -> KurboPoint {
    KurboPoint::new(point.x as f64, point.y as f64)
}

fn has_open_piece(path: &BezPath) -> bool {
    let mut piece_has_segments = false;
    for element in path.elements() {
        match element {
            PathEl::MoveTo(_) if piece_has_segments => return true,
            PathEl::MoveTo(_) | PathEl::ClosePath => piece_has_segments = false,
            PathEl::LineTo(_) | PathEl::QuadTo(..) | PathEl::CurveTo(..) => {
                piece_has_segments = true
            }
        }
    }
    piece_has_segments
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

    fn point(x: f32, y: f32) -> Point {
        Point { x, y }
    }

    fn square(closed: bool) -> PathBuilder {
        let builder = PathBuilder::new()
            .move_to(point(0.0, 0.0))
            .line_to(point(100.0, 0.0))
            .line_to(point(100.0, 100.0))
            .line_to(point(0.0, 100.0));
        if closed { builder.close() } else { builder }
    }

    #[test]
    fn debug_output_names_no_kurbo_type() {
        let paths = [
            MeasurablePath::rect(Rect::new(0.0, 0.0, 10.0, 10.0), [2.0; 4]),
            MeasurablePath::ellipse(Rect::new(0.0, 0.0, 10.0, 10.0), Angle::default()),
            square(true).build(),
            square(false).build(),
        ];
        for path in paths {
            assert_eq!(format!("{path:?}"), "MeasurablePath { .. }");
        }
        assert_eq!(format!("{:?}", square(false)), "PathBuilder { .. }");
    }

    #[test]
    fn a_closed_triangle_contains_its_inside_and_not_its_outside() {
        let triangle = PathBuilder::new()
            .move_to(point(0.0, 0.0))
            .line_to(point(100.0, 0.0))
            .line_to(point(0.0, 100.0))
            .close()
            .build();
        assert!(triangle.contains(point(20.0, 20.0)));
        assert!(!triangle.contains(point(80.0, 80.0)));
        assert!(!triangle.contains(point(-1.0, 50.0)));
    }

    #[test]
    fn a_closed_curve_contains_the_inside_of_its_bulge() {
        let dome = PathBuilder::new()
            .move_to(point(0.0, 100.0))
            .cubic_to(point(0.0, 0.0), point(100.0, 0.0), point(100.0, 100.0))
            .close()
            .build();
        assert!(dome.contains(point(50.0, 40.0)));
        assert!(!dome.contains(point(5.0, 30.0)));
    }

    #[test]
    fn an_open_path_covers_its_stroke_and_not_what_it_encloses() {
        let open = square(false).stroke_width(4.0).build();
        assert!(!open.contains(point(50.0, 50.0)));
        assert!(open.contains(point(50.0, 1.5)));
        assert!(open.contains(point(98.5, 50.0)));
        assert!(!open.contains(point(1.5, 50.0)));
        assert!(!open.contains(point(50.0, 3.0)));
    }

    #[test]
    fn a_path_that_returns_to_its_start_without_close_is_still_open() {
        let returned = square(false).line_to(point(0.0, 0.0)).build();
        assert!(!returned.contains(point(50.0, 50.0)));
        assert!(square(true).build().contains(point(50.0, 50.0)));
    }

    #[test]
    fn one_open_piece_makes_the_whole_path_stroked() {
        let mixed = square(true)
            .move_to(point(200.0, 0.0))
            .line_to(point(300.0, 0.0))
            .build();
        assert!(!mixed.contains(point(50.0, 50.0)));
        assert!(mixed.contains(point(50.0, 0.0)));
        assert!(!mixed.contains(point(150.0, 0.0)));
    }

    #[test]
    fn after_close_the_next_segment_starts_from_the_closed_pieces_start() {
        let two_triangles = PathBuilder::new()
            .move_to(point(0.0, 0.0))
            .line_to(point(10.0, 0.0))
            .line_to(point(10.0, 10.0))
            .close()
            .line_to(point(0.0, -10.0))
            .line_to(point(-10.0, -10.0))
            .close()
            .build();
        assert!(two_triangles.contains(point(8.0, 2.0)));
        assert!(two_triangles.contains(point(-2.0, -8.0)));
    }

    #[test]
    fn a_segment_before_any_move_to_starts_the_path_there() {
        let line = PathBuilder::new()
            .line_to(point(10.0, 10.0))
            .line_to(point(20.0, 10.0))
            .build();
        assert!(line.contains(point(15.0, 10.0)));
        assert!(!line.contains(point(5.0, 10.0)));
    }

    #[test]
    fn a_path_with_no_segments_is_empty_and_contains_nothing() {
        for path in [
            PathBuilder::new().build(),
            PathBuilder::new().close().build(),
            PathBuilder::new().move_to(point(5.0, 5.0)).close().build(),
        ] {
            assert!(path.is_empty());
            assert!(!path.contains(point(5.0, 5.0)));
        }
        assert!(!square(false).build().is_empty());
    }
}
