use super::Ui;

impl Ui {
    pub fn set_title(&mut self, title: impl Into<String>) {
        self.output.title = Some(title.into());
    }

    pub fn set_size(&mut self, size: [u32; 2]) {
        self.output.size = Some(size);
    }
}
