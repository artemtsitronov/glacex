use glacex::{Align, App, Button, Column, Interaction, Justify, Ui, Widget};

struct Demo {
    buttons: Vec<String>,
}

impl Demo {
    fn new() -> Self {
        Demo {
            buttons: Vec::new(),
        }
    }
}

impl App for Demo {
    fn on_start(&mut self, ui: &mut Ui) {
        ui.set_title("Glacex 0.3.0 demo");
        ui.set_size([800, 600]);
    }

    fn update(&mut self, ui: &mut Ui) {
        if ui.expect::<Interaction>("add").clicked() {
            self.buttons.push("Hellow!".to_string());
        }
    }

    fn view(&self, _ui: &Ui) -> impl Widget {
        Column::new()
            .gap(10.0)
            .justify(Justify::Center)
            .align(Align::Center)
            .child(
                Button::new(
                    Column::new()
                        .align(Align::Center)
                        .child("Hello World!")
                        .child("This is Glacex 0.3.0!")
                        .child("Click this button to add another one!"),
                )
                .id("add"),
            )
            .children(self.buttons.iter().map(|label| Button::new(label.clone())))
    }
}

fn main() -> Result<(), glacex::Error> {
    Demo::new().run()
}
