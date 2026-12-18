use glacex::Id;
use glacex::advanced::*;

#[derive(Widget)]
struct Label {
    id: Option<Id>,
}

fn main() {
    // A label has no `disabled` field, so it cannot be disabled.
    let _ = Label { id: None }.disabled(true);
}
