use glacex::advanced::*;

#[derive(State, Default)]
struct Good {
    #[state(readonly)]
    weight: f32,
    changed: Changed,
}

fn main() {
    Good::default().set_weight(1.0);
}
