use super::tessellate::{FLATTEN_TOLERANCE, flatten_contours};
use kurbo::{BezPath, Point, Rect, Shape};

fn segment_distance(point: [f32; 2], start: [f32; 2], end: [f32; 2]) -> f32 {
    let start_to_end = [end[0] - start[0], end[1] - start[1]];
    let start_to_point = [point[0] - start[0], point[1] - start[1]];
    let fraction = ((start_to_point[0] * start_to_end[0] + start_to_point[1] * start_to_end[1])
        / (start_to_end[0] * start_to_end[0] + start_to_end[1] * start_to_end[1]).max(1e-6))
    .clamp(0.0, 1.0);
    let closest = [
        start[0] + start_to_end[0] * fraction,
        start[1] + start_to_end[1] * fraction,
    ];
    ((point[0] - closest[0]).powi(2) + (point[1] - closest[1]).powi(2)).sqrt()
}

pub fn bake_sdf(path: &BezPath, bounds: Rect, width: usize, height: usize) -> Vec<f32> {
    let edges: Vec<[[f32; 2]; 2]> = flatten_contours(path, FLATTEN_TOLERANCE)
        .iter()
        .flat_map(|contour| {
            (0..contour.len()).map(|index| [contour[index], contour[(index + 1) % contour.len()]])
        })
        .collect();

    let mut field = vec![0.0f32; width * height];
    for y in 0..height {
        for x in 0..width {
            let point_x =
                bounds.x0 as f32 + (x as f32 + 0.5) / width as f32 * bounds.width() as f32;
            let point_y =
                bounds.y0 as f32 + (y as f32 + 0.5) / height as f32 * bounds.height() as f32;
            let distance = edges
                .iter()
                .map(|[start, end]| segment_distance([point_x, point_y], *start, *end))
                .fold(f32::MAX, f32::min);
            let inside = path.contains(Point::new(point_x as f64, point_y as f64));
            field[y * width + x] = if inside { -distance } else { distance };
        }
    }
    field
}

// segments longer than the stroke half width show round bumps at every joint
fn subdivide_polyline(points: &[[f32; 2]], max_length: f32) -> Vec<[f32; 2]> {
    if points.len() < 2 {
        return points.to_vec();
    }
    let mut subdivided = vec![points[0]];
    for pair in points.windows(2) {
        let (start, end) = (pair[0], pair[1]);
        let length = ((end[0] - start[0]).powi(2) + (end[1] - start[1]).powi(2)).sqrt();
        let steps = (length / max_length).ceil().max(1.0) as usize;
        for step in 1..=steps {
            let fraction = step as f32 / steps as f32;
            subdivided.push([
                start[0] + (end[0] - start[0]) * fraction,
                start[1] + (end[1] - start[1]) * fraction,
            ]);
        }
    }
    subdivided
}

fn segment_distance_and_fraction(point: [f32; 2], start: [f32; 2], end: [f32; 2]) -> (f32, f32) {
    let start_to_end = [end[0] - start[0], end[1] - start[1]];
    let start_to_point = [point[0] - start[0], point[1] - start[1]];
    let length_squared = start_to_end[0] * start_to_end[0] + start_to_end[1] * start_to_end[1];
    let fraction = if length_squared > 1e-9 {
        ((start_to_point[0] * start_to_end[0] + start_to_point[1] * start_to_end[1])
            / length_squared)
            .clamp(0.0, 1.0)
    } else {
        0.0
    };
    let closest = [
        start[0] + start_to_end[0] * fraction,
        start[1] + start_to_end[1] * fraction,
    ];
    let distance = ((point[0] - closest[0]).powi(2) + (point[1] - closest[1]).powi(2)).sqrt();
    (distance, fraction)
}

struct StrokeSegment {
    start: [f32; 2],
    end: [f32; 2],
    length_before: f32,
    length: f32,
}

pub fn bake_open_sdf(
    polylines: &[Vec<[f32; 2]>],
    thickness: f32,
    bounds: Rect,
    width: usize,
    height: usize,
) -> (Vec<[f32; 2]>, f32) {
    let mut segments = Vec::new();
    let mut total_length = 0.0f32;
    for polyline in polylines {
        for pair in subdivide_polyline(polyline, (thickness * 0.25).max(1.0)).windows(2) {
            let length =
                ((pair[1][0] - pair[0][0]).powi(2) + (pair[1][1] - pair[0][1]).powi(2)).sqrt();
            segments.push(StrokeSegment {
                start: pair[0],
                end: pair[1],
                length_before: total_length,
                length,
            });
            total_length += length;
        }
    }
    let total_length = total_length.max(1e-6);
    let half_width = thickness * 0.5;

    let mut field = vec![[0.0f32; 2]; width * height];
    for row in 0..height {
        for column in 0..width {
            let point = [
                bounds.x0 as f32 + (column as f32 + 0.5) / width as f32 * bounds.width() as f32,
                bounds.y0 as f32 + (row as f32 + 0.5) / height as f32 * bounds.height() as f32,
            ];
            let mut nearest = (f32::MAX, 0.0);
            for segment in &segments {
                let (distance, fraction) =
                    segment_distance_and_fraction(point, segment.start, segment.end);
                if distance < nearest.0 {
                    nearest = (
                        distance,
                        (segment.length_before + fraction * segment.length) / total_length,
                    );
                }
            }
            field[row * width + column] = [nearest.0 - half_width, nearest.1];
        }
    }
    (field, total_length)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> BezPath {
        let mut path = BezPath::new();
        path.move_to((0.0, 0.0));
        path.line_to((10.0, 0.0));
        path.line_to((10.0, 10.0));
        path.line_to((0.0, 10.0));
        path.close_path();
        path
    }

    #[test]
    fn separate_pieces_of_a_stroke_are_not_joined() {
        let pieces = [
            vec![[0.0, 0.0], [10.0, 0.0]],
            vec![[30.0, 0.0], [40.0, 0.0]],
        ];
        let bounds = Rect::new(0.0, -5.0, 40.0, 5.0);
        let (field, total_length) = bake_open_sdf(&pieces, 2.0, bounds, 40, 10);
        assert!((total_length - 20.0).abs() < 1e-3);
        let between = field[5 * 40 + 19];
        assert!(between[0] > 5.0);
        let on_the_second_piece = field[5 * 40 + 35];
        assert!(on_the_second_piece[0] < 0.0);
        assert!(on_the_second_piece[1] > 0.5);
    }

    #[test]
    fn a_stroke_without_segments_bakes_to_all_outside() {
        let bounds = Rect::new(0.0, 0.0, 10.0, 10.0);
        for pieces in [vec![], vec![vec![[5.0, 5.0]]]] {
            let (field, _) = bake_open_sdf(&pieces, 2.0, bounds, 4, 4);
            assert!(field.iter().all(|sample| sample[0] > 0.0));
        }
    }

    #[test]
    fn bake_sdf_test() {
        let path = square();
        let bounds = path.bounding_box();
        let field = bake_sdf(&path, bounds, 32, 32);
        let center = field[16 * 32 + 16];
        assert!((center + 5.0).abs() < 0.5);
    }
}
