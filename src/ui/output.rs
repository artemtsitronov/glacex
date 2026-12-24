use std::time::Duration;

#[derive(Default)]
pub(crate) struct Output {
    pub(crate) title: Option<String>,
    pub(crate) clipboard: Option<String>,
    pub(crate) size: Option<[u32; 2]>,
    pub(crate) wake_after: Option<Duration>,
}
