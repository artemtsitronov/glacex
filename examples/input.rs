use glacex::{
    Align, Column, Constraints, LayoutContext, PaintContext, Rect, Size, Widget, run_view,
};

struct HoverBox;

impl Widget for HoverBox {
    fn measure(&self, _cx: &mut LayoutContext, constraints: Constraints) -> Size {
        constraints.constrain(Size {
            width: 200.0,
            height: 200.0,
        })
    }

    fn paint(&self, cx: &mut PaintContext<'_>, rect: Rect) {
        let interaction = cx.interaction(rect);
        let was_hovered = cx.state_or_init(|| false);
        if *was_hovered != interaction.hovered {
            *was_hovered = interaction.hovered;
            println!("hovered: {}", interaction.hovered);
        }
        if interaction.clicked {
            println!(
                "{}clicked",
                if interaction.double_clicked {
                    "double "
                } else {
                    ""
                }
            );
        }
    }
}

fn main() {
    run_view(|| Box::new(Column::new().align(Align::Start).child(HoverBox)));
}
