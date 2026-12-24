use super::Ui;
use crate::id::{Id, IntoId};
use crate::input::FocusRequest;

impl Ui {
    pub fn is_focused(&self, id: impl IntoId) -> bool {
        self.input.focused == Some(id.into_id())
    }

    pub fn focused(&self) -> Option<Id> {
        self.input.focused
    }

    pub fn focus(&mut self, id: impl IntoId) {
        self.focus_requests.push(FocusRequest::Focus(id.into_id()));
    }

    pub fn blur(&mut self) {
        self.focus_requests.push(FocusRequest::Blur);
    }

    pub fn focus_next(&mut self) {
        self.focus_requests.push(FocusRequest::Next);
    }

    pub fn focus_previous(&mut self) {
        self.focus_requests.push(FocusRequest::Previous);
    }
}
