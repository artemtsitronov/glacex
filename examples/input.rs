use glacex::{
    Align, Button, Color, Column, Constraints, Fill, LayoutContext, MeasurablePath, PaintContext,
    Rect, ShapeElement, Size, Widget, run_view,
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

        let color = if interaction.hovered {
            Color::linear_rgb(0.9, 0.5, 0.2)
        } else {
            Color::linear_rgb(0.3, 0.3, 0.4)
        };
        let path = MeasurablePath::rect(
            [rect.origin.x, rect.origin.y],
            [rect.size.width, rect.size.height],
            [12.0; 4],
        );
        cx.draw_shape(ShapeElement::new(path, Fill::Solid(color)));
    }
}

fn main() {
    run_view(|| {
        Box::new(
            Column::new()
                .align(Align::Start)
                .child(HoverBox)
                .child("HELLO!!!")
                .child(Button::new("HELL !!!")),
        )
    });
}
