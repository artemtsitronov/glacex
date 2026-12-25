use glacex::advanced::*;

#[derive(State, Default)]
struct Bad {
    #[state(readonlyy)]
    weight: f32,
}

fn main() {}
