mod app;
mod frame;
mod output;
mod store;
mod window;

pub use app::App;
pub(crate) use output::*;

use super::store::Store;
use std::cell::RefCell;

#[derive(Default)]
pub struct Ui {
    pub(crate) output: Output,
    pub(crate) store: RefCell<Store>,
}
