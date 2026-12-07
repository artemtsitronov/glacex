use super::Ui;
use std::time::Duration;

impl Ui {
    /// Runs another frame after `delay`
    pub fn request_frame_in(&mut self, delay: Duration) {
        self.output.wake_after = Some(
            self.output
                .wake_after
                .map_or(delay, |current| current.min(delay)),
        );
    }

    pub fn request_redraw(&mut self) {
        self.request_frame_in(Duration::ZERO);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_earliest_request_in_a_frame_wins() {
        let mut ui = Ui::default();
        assert_eq!(ui.output.wake_after, None);

        ui.request_frame_in(Duration::from_millis(500));
        assert_eq!(ui.output.wake_after, Some(Duration::from_millis(500)));

        ui.request_frame_in(Duration::from_millis(200));
        assert_eq!(ui.output.wake_after, Some(Duration::from_millis(200)));

        // A later request must not push the wake time back.
        ui.request_frame_in(Duration::from_millis(900));
        assert_eq!(ui.output.wake_after, Some(Duration::from_millis(200)));
    }
}
