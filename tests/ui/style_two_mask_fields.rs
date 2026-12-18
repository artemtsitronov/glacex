use glacex::Stateful;
use glacex::advanced::*;

#[derive(Style)]
struct TileStyle {
    fill: Stateful<u8>,
    set: StyleMask,
    also_set: StyleMask,
}

fn main() {}
