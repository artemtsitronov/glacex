use glacex::{Align, App, Button, Column, Justify, Ui, Widget};
use std::time::{Duration, Instant};

const SPAWN_INTERVAL: Duration = Duration::from_secs(1);

struct Demo {
    buttons: Vec<String>,
    start: Instant,
    last_spawn: Instant,
}

impl Demo {
    fn new() -> Self {
        let now = Instant::now();
        Demo {
            buttons: Vec::new(),
            start: now,
            last_spawn: now,
        }
    }
}

impl App for Demo {
    fn on_start(&mut self, ui: &mut Ui) {
        ui.set_title("Glacex 0.3.0 demo");
        ui.set_size([800, 600]);

        let now = Instant::now();
        self.start = now;
        self.last_spawn = now;
    }

    fn update(&mut self, ui: &mut Ui) {
        if self.last_spawn.elapsed() >= SPAWN_INTERVAL {
            self.buttons.push("Button!".to_string());
            self.last_spawn = Instant::now();
        }
        ui.request_frame_in(SPAWN_INTERVAL.saturating_sub(self.last_spawn.elapsed()));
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
            .children(self.buttons.iter().map(|label| Button::new(label.clone())))
    }
}

fn main() -> Result<(), glacex::Error> {
    Demo::new().run()
}
