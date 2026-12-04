use crate::{Error, Ui, Widget};

pub trait App: Sized {
    fn on_start(&mut self, _ui: &mut Ui) {}
    fn update(&mut self, _ui: &mut Ui) {}
    fn view(&self, ui: &Ui) -> impl Widget;
    fn on_close(&mut self, _ui: &mut Ui) -> bool {
        true
    }
    fn run(self) -> Result<(), Error> {
        crate::runtime::run_app(self)
    }
}
