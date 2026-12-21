use kurbo::{BezPath, PathEl, Point};

pub const FLATTEN_TOLERANCE: f64 = 0.2;

#[inline(always)]
fn to_array(point: Point) -> [f32; 2] {
    [point.x as f32, point.y as f32]
}

#[inline(always)]
fn push_dedup(points: &mut Vec<[f32; 2]>, point: [f32; 2]) {
    if points.last() != Some(&point) {
        points.push(point);
    }
}

#[inline(always)]
fn finish_contour(contours: &mut Vec<Vec<[f32; 2]>>, current: &mut Vec<[f32; 2]>) {
    if current.len() > 1 && current.first() == current.last() {
        current.pop();
    }
    if current.len() >= 3 {
        let cap = current.capacity();
        contours.push(std::mem::replace(current, Vec::with_capacity(cap)));
    } else {
        current.clear();
    }
}

pub fn flatten_contours(path: &BezPath, tolerance: f64) -> Vec<Vec<[f32; 2]>> {
    let elements = path.elements();
    let mut contours: Vec<Vec<[f32; 2]>> = Vec::new();
    let mut current: Vec<[f32; 2]> = Vec::with_capacity(elements.len() * 4);

    kurbo::flatten(elements.iter().copied(), tolerance, |el| match el {
        PathEl::MoveTo(point) => {
            finish_contour(&mut contours, &mut current);
            current.push(to_array(point));
        }
        PathEl::LineTo(point) => push_dedup(&mut current, to_array(point)),
        PathEl::ClosePath => finish_contour(&mut contours, &mut current),
        PathEl::QuadTo(..) | PathEl::CurveTo(..) => {}
    });

    finish_contour(&mut contours, &mut current);
    contours
}

pub fn flatten_polylines(path: &BezPath, tolerance: f64) -> Vec<Vec<[f32; 2]>> {
    let mut polylines: Vec<Vec<[f32; 2]>> = Vec::new();
    let mut start: Option<[f32; 2]> = None;

    kurbo::flatten(
        path.elements().iter().copied(),
        tolerance,
        |element| match (element, polylines.last_mut()) {
            (PathEl::MoveTo(point), _) => {
                let point = to_array(point);
                start = Some(point);
                polylines.push(vec![point]);
            }
            (PathEl::LineTo(point), Some(polyline)) => push_dedup(polyline, to_array(point)),
            (PathEl::ClosePath, Some(polyline)) => {
                if let Some(start) = start {
                    push_dedup(polyline, start);
                }
            }
            _ => {}
        },
    );

    polylines
}

#[cfg(test)]
mod tests {
    use super::*;
    use kurbo::{CubicBez, ParamCurve, ParamCurveNearest};

    #[test]
    fn a_flattened_curve_stays_within_the_tolerance_of_the_curve() {
        let curve = CubicBez::new((0.0, 100.0), (0.0, 0.0), (100.0, 0.0), (100.0, 100.0));
        let mut path = BezPath::new();
        path.move_to(curve.p0);
        path.curve_to(curve.p1, curve.p2, curve.p3);
        let polylines = flatten_polylines(&path, FLATTEN_TOLERANCE);
        assert_eq!(polylines.len(), 1);
        assert!(polylines[0].len() > 4);
        for pair in polylines[0].windows(2) {
            for step in 0..=8 {
                let fraction = step as f32 / 8.0;
                let point = Point::new(
                    (pair[0][0] + (pair[1][0] - pair[0][0]) * fraction) as f64,
                    (pair[0][1] + (pair[1][1] - pair[0][1]) * fraction) as f64,
                );
                let distance = curve.nearest(point, 1e-6).distance_sq.sqrt();
                assert!(distance <= FLATTEN_TOLERANCE + 1e-3, "{distance}");
            }
        }
        assert_eq!(polylines[0].last(), Some(&to_array(curve.eval(1.0))));
    }

    #[test]
    fn each_piece_of_a_path_becomes_its_own_polyline() {
        let mut path = BezPath::new();
        path.move_to((0.0, 0.0));
        path.line_to((10.0, 0.0));
        path.move_to((30.0, 0.0));
        path.line_to((40.0, 0.0));
        path.line_to((40.0, 10.0));
        path.close_path();
        assert_eq!(
            flatten_polylines(&path, FLATTEN_TOLERANCE),
            vec![
                vec![[0.0, 0.0], [10.0, 0.0]],
                vec![[30.0, 0.0], [40.0, 0.0], [40.0, 10.0], [30.0, 0.0]],
            ]
        );
    }
}
