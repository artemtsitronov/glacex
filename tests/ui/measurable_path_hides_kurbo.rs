use glacex::advanced::{MeasurablePath, PathBuilder, Rect};

fn main() {
    let path = MeasurablePath::rect(Rect::new(0.0, 0.0, 10.0, 10.0), [0.0; 4]);
    if let MeasurablePath::Rect(_) = path {}
    let _ = path.shape;
    let _ = path.shape();
    let _: Option<glacex::kurbo::BezPath> = None;
    let _ = PathBuilder::new().path;
}
