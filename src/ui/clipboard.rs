use super::Ui;

impl Ui {
    pub fn set_clipboard(&mut self, text: impl Into<String>) {
        self.output.clipboard = Some(text.into());
    }

    pub fn clipboard(&mut self) -> Option<String> {
        self.output
            .clipboard
            .clone()
            .or_else(|| self.clipboard.read())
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

    #[test]
    fn set_text_is_readable_at_once_and_after_it_was_applied() {
        let mut ui = Ui::default();
        assert_eq!(ui.clipboard(), None);
        ui.clipboard.write("before");
        assert_eq!(ui.clipboard().as_deref(), Some("before"));
        ui.set_clipboard("after");
        assert_eq!(ui.clipboard().as_deref(), Some("after"));
        ui.apply_clipboard();
        assert_eq!(ui.clipboard.read().as_deref(), Some("after"));
        assert_eq!(ui.clipboard().as_deref(), Some("after"));
    }
}
