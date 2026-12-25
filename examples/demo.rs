use glacex::{
    Align, App, Button, Checkbox, Column, Interaction, Justify, Row, ScrollView, TextInput, Theme,
    Ui, Widget,
};

struct Demo {
    buttons: Vec<String>,
}

impl Demo {
    fn new() -> Self {
        Demo {
            buttons: Vec::new(),
        }
    }

    fn change_theme(&mut self, ui: &mut Ui) {
        let all = Theme::all();
        let current = ui.theme();
        let next = all
            .iter()
            .position(|theme| theme.name == current.name)
            .map_or(0, |i| (i + 1) % all.len());
        ui.set_theme(all[next]);
    }
}

impl App for Demo {
    fn on_start(&mut self, ui: &mut Ui) {
        ui.set_title("Glacex 0.3.0 demo");
        ui.set_size(800, 600);
    }

    fn update(&mut self, ui: &mut Ui) {
        if ui.expect::<Interaction>("add").clicked() {
            self.buttons.push("Hellow!".to_string());
            self.change_theme(ui);
        }
    }

    fn view(&self, _ui: &Ui) -> impl Widget {
        Column::new()
            .gap(10)
            .justify(Justify::Center)
            .align(Align::Center)
            .child(
                ScrollView::new(Column::new().children(Vec::from(["Text"; 8])))
                    .height(100)
                    .width(200),
            )
            .child(TextInput::new().id("name").placeholder("Your name hereee"))
            .child(
                Button::new(
                    Column::new()
                        .align(Align::Center)
                        .child("Hello World!")
                        .child("This is Glacex 0.3.0!")
                        .child("Click this button to add another one!")
                        .width(500),
                )
                .id("add"),
            )
            .children(self.buttons.iter().map(|label| {
                Row::new()
                    .align(Align::Center)
                    .child(Button::new(label.clone()))
                    .child(Checkbox::new())
            }))
    }
}

fn main() -> Result<(), glacex::Error> {
    Demo::new().run()
}
