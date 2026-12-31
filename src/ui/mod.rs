mod app;
mod clipboard;
mod focus;
mod frame;
mod input;
mod interaction;
mod output;
mod store;
mod window;

pub use app::App;
pub(crate) use output::*;

use super::store::Store;
use crate::clipboard::{Clipboard, ClipboardRead};
use crate::id::Id;
use crate::input::{FocusRequest, InputSnapshot};
use crate::theme::Theme;
use std::any::TypeId;
use std::cell::RefCell;
use std::collections::HashSet;

#[derive(Default)]
pub struct Ui {
    pub(crate) output: Output,
    pub(crate) store: RefCell<Store>,
    pub(crate) input: InputSnapshot,
    pub(crate) focus_requests: Vec<FocusRequest>,
    pub(crate) clipboard: Box<dyn Clipboard>,
    clipboard_requested: bool,
    clipboard_read: Option<ClipboardRead>,
    received_clipboard: Option<String>,
    theme: Theme,
    dummies: Store,
    reported_misses: HashSet<(Id, TypeId)>,
    #[cfg(debug_assertions)]
    checked_ids: RefCell<HashSet<Id>>,
}

impl Ui {
    pub fn theme(&self) -> Theme {
        self.theme
    }

    pub fn set_theme(&mut self, theme: Theme) {
        if self.theme != theme {
            self.theme = theme;
            self.request_frame();
        }
    }
}
