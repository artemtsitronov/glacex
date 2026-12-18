use glacex::advanced::*;

#[derive(State)]
struct Meter {
    #[state(readonly, clamp(0.0, 1.0))]
    level: f32,
    changed: Changed,
}

fn main() {}
