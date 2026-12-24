pub(crate) trait Clipboard {
    fn read(&mut self) -> Option<String>;
    fn write(&mut self, text: &str);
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
}

impl Clipboard for MemoryClipboard {
    fn read(&mut self) -> Option<String> {
        self.text.clone()
    }

    fn write(&mut self, text: &str) {
        self.text = Some(text.to_owned());
    }
}

#[cfg(feature = "clipboard")]
trait SharedClipboard {
    fn read(&mut self) -> Result<Option<String>, String>;
    fn write(&mut self, text: &str) -> Result<(), String>;
}

#[cfg(feature = "clipboard")]
struct FallbackClipboard<S> {
    shared: S,
    unshared: Option<String>,
    warned: bool,
}

#[cfg(feature = "clipboard")]
impl<S: SharedClipboard> FallbackClipboard<S> {
    fn new(shared: S) -> Self {
        FallbackClipboard {
            shared,
            unshared: None,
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
impl SharedClipboard for SystemClipboard {
    fn read(&mut self) -> Result<Option<String>, String> {
        match self.open()?.get_text() {
            Ok(text) => Ok(Some(text)),
            Err(arboard::Error::ContentNotAvailable) => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    }

    fn write(&mut self, text: &str) -> Result<(), String> {
        self.open()?
            .set_text(text)
            .map_err(|error| error.to_string())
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
}
