use glacex::advanced::*;

#[derive(State, Default)]
struct Bad {
    #[state(readonlyy)]
    weight: f32,
    changed: Changed,
}

fn main() {}
