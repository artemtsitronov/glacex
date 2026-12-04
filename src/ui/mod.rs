mod app;
mod output;
mod window;

pub use app::App;
pub(crate) use output::*;

#[derive(Default)]
pub struct Ui {
    pub(crate) output: Output,
}
