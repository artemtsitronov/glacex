#[cfg(all(feature = "clipboard", unix, not(target_os = "macos")))]
use std::time::{Duration, Instant};

pub(crate) trait Clipboard {
    fn read(&mut self) -> Option<String>;
    fn write(&mut self, text: &str);
    fn read_primary(&mut self) -> Option<String>;
    fn write_primary(&mut self, text: &str);
    fn forget_primary(&mut self) {}
}

impl Default for Box<dyn Clipboard> {
    fn default() -> Self {
        Box::new(MemoryClipboard::default())
    }
}

pub(crate) fn system_clipboard() -> Box<dyn Clipboard> {
    #[cfg(feature = "clipboard")]
    return Box::new(FallbackClipboard::new(SystemClipboard::default()));
    #[cfg(not(feature = "clipboard"))]
    return Box::default();
}

#[derive(Default)]
struct MemoryClipboard {
    text: Option<String>,
    primary: Option<String>,
}

impl Clipboard for MemoryClipboard {
    fn read(&mut self) -> Option<String> {
        self.text.clone()
    }

    fn write(&mut self, text: &str) {
        self.text = Some(text.to_owned());
    }

    fn read_primary(&mut self) -> Option<String> {
        self.primary.clone()
    }

    fn write_primary(&mut self, text: &str) {
        self.primary = Some(text.to_owned());
    }

    fn forget_primary(&mut self) {
        self.primary = None;
    }
}

#[cfg(feature = "clipboard")]
pub(crate) trait SharedClipboard {
    fn read(&mut self) -> Result<Option<String>, String>;
    fn write(&mut self, text: &str) -> Result<(), String>;

    fn read_primary(&mut self) -> Result<Option<String>, String> {
        Ok(None)
    }

    fn write_primary(&mut self, _text: &str) -> Result<(), String> {
        Err("there is no primary selection".to_owned())
    }
}

#[cfg(feature = "clipboard")]
pub(crate) struct FallbackClipboard<S> {
    shared: S,
    unshared: Option<String>,
    own_primary: Option<String>,
    warned: bool,
}

#[cfg(feature = "clipboard")]
impl<S: SharedClipboard> FallbackClipboard<S> {
    pub(crate) fn new(shared: S) -> Self {
        FallbackClipboard {
            shared,
            unshared: None,
            own_primary: None,
            warned: false,
        }
    }

    fn warn(&mut self, error: &str) {
        if !std::mem::replace(&mut self.warned, true) {
            eprintln!(
                "glacex: the system clipboard is unavailable, so copy and paste only work inside this app: {error}"
            );
        }
    }
}

#[cfg(feature = "clipboard")]
impl<S: SharedClipboard> Clipboard for FallbackClipboard<S> {
    fn read(&mut self) -> Option<String> {
        if self.unshared.is_some() {
            return self.unshared.clone();
        }
        self.shared.read().unwrap_or_else(|error| {
            self.warn(&error);
            None
        })
    }

    fn write(&mut self, text: &str) {
        self.unshared = None;
        if let Err(error) = self.shared.write(text) {
            self.warn(&error);
            self.unshared = Some(text.to_owned());
        }
    }

    fn read_primary(&mut self) -> Option<String> {
        let Some(text) = self.shared.read_primary().ok()? else {
            return self.own_primary.clone();
        };
        self.own_primary.take_if(|own| *own != text);
        Some(text)
    }

    fn write_primary(&mut self, text: &str) {
        self.shared.write_primary(text).ok();
        self.own_primary = Some(text.to_owned());
    }

    fn forget_primary(&mut self) {
        self.own_primary = None;
    }
}

#[cfg(feature = "clipboard")]
#[derive(Default)]
struct SystemClipboard {
    opened: Option<arboard::Clipboard>,
}

#[cfg(feature = "clipboard")]
impl SystemClipboard {
    fn open(&mut self) -> Result<&mut arboard::Clipboard, String> {
        if self.opened.is_none() {
            let clipboard = arboard::Clipboard::new().map_err(|error| error.to_string())?;
            self.opened = Some(clipboard);
        }
        self.opened
            .as_mut()
            .ok_or_else(|| "it could not be opened".to_owned())
    }
}

#[cfg(feature = "clipboard")]
fn found_text(read: Result<String, arboard::Error>) -> Result<Option<String>, String> {
    match read {
        Ok(text) => Ok(Some(text)),
        Err(arboard::Error::ContentNotAvailable) => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

#[cfg(all(feature = "clipboard", unix, not(target_os = "macos")))]
const LONGEST_EMPTY_ANSWER: Duration = Duration::from_secs(1);

#[cfg(all(feature = "clipboard", unix, not(target_os = "macos")))]
fn found_primary(
    read: Result<String, arboard::Error>,
    waited: Duration,
) -> Result<Option<String>, String> {
    match read {
        Err(arboard::Error::ClipboardNotSupported) => Ok(None),
        Err(error) if waited > LONGEST_EMPTY_ANSWER => Err(error.to_string()),
        read => found_text(read),
    }
}

#[cfg(feature = "clipboard")]
impl SharedClipboard for SystemClipboard {
    fn read(&mut self) -> Result<Option<String>, String> {
        found_text(self.open()?.get_text())
    }

    fn write(&mut self, text: &str) -> Result<(), String> {
        self.open()?
            .set_text(text)
            .map_err(|error| error.to_string())
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    fn read_primary(&mut self) -> Result<Option<String>, String> {
        use arboard::{GetExtLinux, LinuxClipboardKind::Primary};
        let Ok(opened) = self.open() else {
            return Ok(None);
        };
        let start = Instant::now();
        let read = opened.get().clipboard(Primary).text();
        found_primary(read, start.elapsed())
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    fn write_primary(&mut self, text: &str) -> Result<(), String> {
        use arboard::{LinuxClipboardKind::Primary, SetExtLinux};
        let set = self.open()?.set().clipboard(Primary);
        set.text(text).map_err(|error| error.to_string())
    }
}

#[cfg(all(test, feature = "clipboard"))]
mod tests {
    use super::*;

    #[derive(Default)]
    struct FakeShared {
        text: Option<String>,
        fails: bool,
    }

    impl SharedClipboard for FakeShared {
        fn read(&mut self) -> Result<Option<String>, String> {
            Ok(self.text.clone())
        }
        fn write(&mut self, text: &str) -> Result<(), String> {
            if self.fails {
                return Err("denied".to_owned());
            }
            self.text = Some(text.to_owned());
            Ok(())
        }
    }

    #[test]
    fn text_that_could_not_be_shared_is_kept_until_sharing_works_again() {
        let mut clipboard = FallbackClipboard::new(FakeShared::default());
        clipboard.write("old");
        clipboard.shared.fails = true;
        clipboard.write("new");
        assert_eq!(clipboard.read().as_deref(), Some("new"));

        clipboard.shared.fails = false;
        clipboard.write("shared");
        clipboard.shared.text = Some("from another app".to_owned());
        assert_eq!(clipboard.read().as_deref(), Some("from another app"));
    }

    #[test]
    fn a_missing_primary_selection_works_inside_the_app_and_apart_from_the_clipboard() {
        let mut clipboard = FallbackClipboard::new(FakeShared::default());
        clipboard.write("copied");
        assert_eq!(clipboard.read_primary(), None);
        clipboard.write_primary("selected");
        assert_eq!(clipboard.read_primary().as_deref(), Some("selected"));
        assert_eq!(clipboard.read().as_deref(), Some("copied"));
        assert!(!clipboard.warned);
    }

    struct FakePrimary(Result<Option<String>, String>);

    impl SharedClipboard for FakePrimary {
        fn read(&mut self) -> Result<Option<String>, String> {
            Ok(None)
        }
        fn write(&mut self, _text: &str) -> Result<(), String> {
            Ok(())
        }
        fn read_primary(&mut self) -> Result<Option<String>, String> {
            self.0.clone()
        }
        fn write_primary(&mut self, _text: &str) -> Result<(), String> {
            Ok(())
        }
    }

    fn system_has(text: &str) -> Result<Option<String>, String> {
        Ok(Some(text.to_owned()))
    }

    #[test]
    fn the_primary_selection_of_the_system_wins_and_a_different_text_forgets_our_copy() {
        let mut clipboard = FallbackClipboard::new(FakePrimary(system_has("ours")));
        clipboard.write_primary("ours");
        assert_eq!(clipboard.read_primary().as_deref(), Some("ours"));
        clipboard.shared.0 = Ok(None);
        assert_eq!(clipboard.read_primary().as_deref(), Some("ours"));

        clipboard.shared.0 = system_has("theirs");
        assert_eq!(clipboard.read_primary().as_deref(), Some("theirs"));
        clipboard.shared.0 = Ok(None);
        assert_eq!(clipboard.read_primary(), None);
    }

    #[test]
    fn our_copy_of_the_primary_selection_is_not_used_when_reading_fails() {
        let mut clipboard = FallbackClipboard::new(FakePrimary(Err("denied".to_owned())));
        clipboard.write_primary("ours");
        assert_eq!(clipboard.read_primary(), None);
        clipboard.shared.0 = Ok(None);
        assert_eq!(clipboard.read_primary().as_deref(), Some("ours"));
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn only_a_quick_answer_without_text_counts_as_an_empty_primary_selection() {
        use arboard::Error::*;
        let quick = Duration::from_millis(5);
        let timed_out = Duration::from_secs(4);
        let unknown = Unknown {
            description: "broken".to_owned(),
        };
        assert_eq!(found_primary(Err(ContentNotAvailable), quick), Ok(None));
        assert_eq!(found_primary(Err(ClipboardNotSupported), quick), Ok(None));
        assert!(found_primary(Err(ContentNotAvailable), timed_out).is_err());
        for error in [ClipboardOccupied, ConversionFailure, unknown] {
            assert!(found_primary(Err(error), quick).is_err());
        }
        let slow_text = found_primary(Ok("text".to_owned()), timed_out);
        assert_eq!(slow_text, system_has("text"));
    }
}
