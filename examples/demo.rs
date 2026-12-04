use glacex::{Align, App, Button, Column, Justify, Ui, Widget};
use std::time::{Duration, Instant};

const SPAWN_INTERVAL: Duration = Duration::from_secs(1);

struct Demo {
    col_children: Vec<String>,
    start: Instant,
    last_button: Instant,
}

impl Demo {
    fn new() -> Self {
        Demo {
            col_children: Vec::new(),
            start: Instant::now(),
            last_button: Instant::now(),
        }
    }
}

impl App for Demo {
    fn on_start(&mut self, ui: &mut Ui) {
        ui.set_title("Glacex 0.3.0 demo");
        ui.set_size([800, 600]);

        self.start = Instant::now();
    }

    fn view(&self, _ui: &Ui) -> impl Widget {
        Column::new()
            .gap(10.0)
            .justify(Justify::Center)
            .align(Align::Center)
            .child(format!("Time elapsed: {}", self.start.elapsed().as_secs()))
            .child(Button::new(
                Column::new()
                    .align(Align::Center)
                    .child("Hello World!")
                    .child("This is Glacex 0.3.0!"),
            ))
            .children(self.col_children.iter().map(|val| Button::new(val.clone())))
    }

    fn update(&mut self, _ui: &mut Ui) {
        if self.last_button.elapsed() >= SPAWN_INTERVAL {
            self.col_children.push("Button!".to_string());
            self.last_button = Instant::now();
        }
    }
}

fn main() -> Result<(), glacex::Error> {
    Demo::new().run()
}
