/*
 * If silly me forgets to delete this shit-file later, just so you know
 * THIS IS AN API PLAYGROUND? NOT WORKING CODE. IT WON'T WORK.
 * THIS IS API TESTING FOR RELEASE 0.2.3
 * ALSO, I LOVE DAVID KUSHNER (especially Ritual and Daylight.)
 * WHY THE FUCK AM I SHOUTING!?
 */

/*
 * PERSONAL NOTES (DO IT DUMBASS! DO IT ARTEM!)
 * So, TextStyle has some inconsistencies compared to
 * the other styles - WHY OPTION<COLOR> INSTEAD OF JUST COLOR!?
 */

use glacex::*;

struct MyApp {
    ui: Ui,
}

impl Widget for MyApp {
    fn on_start(&mut self) {
        let window = ui.window();
        let config = window.config;
        config.size;
        config.position;
        config.title;

        ui.window().config(
            WindowConfig::default()
                .size([600, 400])
                .position([20, 20])
                .title("Hello world glacex!"),
        );
    }

    fn update(&mut self) {
        /* Core logic or smth? */
    }

    fn ui(&mut self) {
        /* Just showing */

        let _ = ui
            .window
            .size([600, 400])
            .position([20, 20])
            .title("My window!");

        // EVents. SOmething like this, not yet sure it's going to be like that.
        // Really doubt this design...
        let event = ui.events.all; // immutable
        let last_event = ui.events.last;
        ui.events.next(Events::key_pressed(Key::W)); // simulates an event or smth?

        // other shit.

        /* */

        let label = Label::new("Hello world from label!").text_style(
            TextStyle::default()
                .weight(TextWeight::BOLD)
                .size(24)
                .color(Color::BLACK),
            /*
             * Or: TextStyle {
             *         weight: TextWeight::BOLD,
             *         size: 24,
             *         color: Color::BLACK
             *     }
             * Applicable for every style widget
             */
        );
        let text_input = TextInput::new().id("text-input");
        let button = Button::new(Label::new("Hello world from button!")).id("button");

        if button.pressed() {
            text
        }

        let view = Center::new(column![label, row![text_input, button]]);
        view.ui(ui);
    }
}

fn main() {
    App::new(|ui| MyApp { ui });
}
