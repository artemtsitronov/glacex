use std::time::{Duration, Instant};

use super::Ui;

impl Ui {
    pub fn set_clipboard(&mut self, text: impl Into<String>) {
        self.output.clipboard = Some(text.into());
    }

    pub fn request_clipboard(&mut self) {
        self.clipboard_requested = true;
    }

    pub fn received_clipboard(&self) -> Option<String> {
        self.received_clipboard.clone()
    }

    pub(crate) fn receive_clipboard(&mut self, now: Instant) {
        let read = self.clipboard_read.as_ref();
        self.received_clipboard = read.and_then(|read| self.clipboard.finish_read(read, now));
        if self.received_clipboard.is_some() {
            self.clipboard_read = None;
        }
    }

    pub(crate) fn start_clipboard_read(&mut self, now: Instant) -> Option<Duration> {
        if self.clipboard_requested && self.clipboard_read.is_none() {
            let busy_for = self.clipboard.busy_for(now);
            if !busy_for.is_zero() {
                return Some(busy_for);
            }
            self.clipboard_read = Some(self.clipboard.start_read(now));
        }
        self.clipboard_requested = false;
        self.clipboard_read.as_ref().map(|read| read.time_left(now))
    }

    pub(crate) fn apply_clipboard(&mut self) {
        if let Some(text) = self.output.clipboard.take() {
            self.clipboard.write(&text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipboard::SlowClipboard;

    #[test]
    fn set_text_is_readable_after_it_was_applied() {
        let mut ui = Ui::default();
        ui.clipboard.write("before");
        ui.set_clipboard("after");
        assert_eq!(ui.clipboard.read().as_deref(), Some("before"));
        ui.apply_clipboard();
        assert_eq!(ui.clipboard.read().as_deref(), Some("after"));
    }

    #[test]
    fn every_request_is_answered_once_for_one_update_without_waiting() {
        for (answer, received) in [(Some("text"), "text"), (None, "")] {
            let slow = SlowClipboard::default();
            let mut ui = Ui {
                clipboard: Box::new(slow.clone()),
                ..Ui::default()
            };
            let now = Instant::now();
            assert_eq!(ui.start_clipboard_read(now), None);
            for _ in 0..2 {
                ui.request_clipboard();
                assert!(ui.start_clipboard_read(now) > Some(Duration::ZERO));
                ui.receive_clipboard(now);
                assert_eq!(ui.received_clipboard(), None);
            }
            assert_eq!(slow.waiting(), 1);
            slow.answer(answer);
            assert_eq!(ui.start_clipboard_read(now), Some(Duration::ZERO));
            ui.receive_clipboard(now);
            assert_eq!(ui.received_clipboard().as_deref(), Some(received));
            ui.request_clipboard();
            assert!(ui.start_clipboard_read(now) > Some(Duration::ZERO));
            ui.receive_clipboard(now);
            assert_eq!(ui.received_clipboard(), None);
            assert_eq!(slow.waiting(), 1);
        }
    }

    #[test]
    fn a_request_without_an_answer_in_time_receives_nothing_and_ignores_a_late_one() {
        let slow = SlowClipboard::default();
        let mut ui = Ui {
            clipboard: Box::new(slow.clone()),
            ..Ui::default()
        };
        let now = Instant::now();
        ui.request_clipboard();
        let left = ui.start_clipboard_read(now).unwrap();
        ui.receive_clipboard(now + left - Duration::from_millis(1));
        assert_eq!(ui.received_clipboard(), None);
        ui.receive_clipboard(now + left);
        assert_eq!(ui.received_clipboard().as_deref(), Some(""));
        slow.answer(Some("late"));
        ui.receive_clipboard(now + left);
        assert_eq!(ui.received_clipboard(), None);
    }

    #[test]
    fn a_request_reads_the_text_set_in_the_same_update() {
        let mut ui = Ui::default();
        ui.clipboard.write("before");
        ui.request_clipboard();
        ui.set_clipboard("after");
        ui.apply_clipboard();
        let now = Instant::now();
        assert_eq!(ui.start_clipboard_read(now), Some(Duration::ZERO));
        ui.receive_clipboard(now);
        assert_eq!(ui.received_clipboard().as_deref(), Some("after"));
    }
}
