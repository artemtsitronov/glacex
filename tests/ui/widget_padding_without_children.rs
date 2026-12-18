use glacex::advanced::*;

#[derive(Widget)]
struct Leaf {
    layout: LayoutProps,
}

fn main() {
    let _ = Leaf {
        layout: LayoutProps::default(),
    }
    .padding(4);
}
