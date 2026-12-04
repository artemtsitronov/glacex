type Cause = Box<dyn std::error::Error + Send + Sync>;

#[non_exhaustive]
pub enum Error {
    EventLoop(Cause),
    Window(Cause),
    Gpu(Cause),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::EventLoop(cause) => write!(f, "Oh no! Event loop wouldn't start: {cause}"),
            Error::Window(cause) => write!(f, "Aw man, I couldn't create a window: {cause}"),
            Error::Gpu(cause) => write!(f, "This stupid GPU won't setup: {cause}"),
        }
    }
}

impl std::fmt::Debug for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(self, f)
    }
}

impl std::error::Error for Error {}
