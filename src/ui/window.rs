use super::Ui;

impl Ui {
    pub fn set_title(&mut self, title: impl Into<String>) {
        self.output.title = Some(title.into());
    }

    pub fn set_size(&mut self, width: u32, height: u32) {
        self.output.size = Some([width, height]);
    }
}
