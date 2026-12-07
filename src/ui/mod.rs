mod app;
mod frame;
mod output;
mod store;
mod window;

pub use app::App;
pub(crate) use output::*;

use super::store::Store;
use crate::theme::Theme;
use std::cell::RefCell;

#[derive(Default)]
pub struct Ui {
    pub(crate) output: Output,
    pub(crate) store: RefCell<Store>,
    theme: Theme,
}

impl Ui {
    pub fn theme(&self) -> Theme {
        self.theme
    }

    pub fn set_theme(&mut self, theme: Theme) {
        if self.theme != theme {
            self.theme = theme;
            self.request_redraw();
        }
    }
}
