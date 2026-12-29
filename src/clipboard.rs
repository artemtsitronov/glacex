#[cfg(test)]
use std::cell::RefCell;
#[cfg(test)]
use std::rc::Rc;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

const LONGEST_READ: Duration = Duration::from_secs(2);
#[cfg(feature = "clipboard")]
const MOST_STUCK_READS: usize = 4;

pub(crate) type ReadResult = Result<Option<String>, String>;
type Answer = Arc<OnceLock<(ReadResult, Instant)>>;
pub(crate) type Wake = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone)]
pub(crate) struct ClipboardRead {
    answer: Answer,
    deadline: Instant,
}

impl ClipboardRead {
    #[cfg(any(test, feature = "clipboard"))]
    fn started(now: Instant) -> ClipboardRead {
        ClipboardRead {
            answer: Arc::default(),
            deadline: now + LONGEST_READ,
        }
    }

    fn answered(result: ReadResult, now: Instant) -> ClipboardRead {
        ClipboardRead {
            answer: Arc::new(OnceLock::from((result, now))),
            deadline: now + LONGEST_READ,
        }
    }

    pub(crate) fn time_left(&self, now: Instant) -> Duration {
        if self.answer.get().is_some() {
            return Duration::ZERO;
        }
        self.deadline.saturating_duration_since(now)
    }

    pub(crate) fn is_late(&self, now: Instant) -> bool {
        self.answer.get().map_or(now, |(_, at)| *at) >= self.deadline
    }

    fn result(&self, now: Instant) -> Option<ReadResult> {
        match self.answer.get() {
            _ if self.is_late(now) => {
                log::warn!(
                    "glacex: another app did not answer a clipboard read within {} seconds, so nothing was read",
                    LONGEST_READ.as_secs()
                );
                Some(Ok(None))
            }
            answer => answer.map(|(result, _)| result.clone()),
        }
    }
}

#[cfg(feature = "clipboard")]
#[derive(Default)]
struct BackgroundReads {
    wake: Option<Wake>,
    unfinished: Arc<()>,
}

#[cfg(feature = "clipboard")]
impl BackgroundReads {
    fn are_stuck(&self) -> bool {
        Arc::strong_count(&self.unfinished) > MOST_STUCK_READS
    }

    fn start(
        &self,
        read: impl FnOnce() -> ReadResult + Send + 'static,
        now: Instant,
    ) -> ClipboardRead {
        if self.are_stuck() {
            return ClipboardRead::answered(Ok(None), now);
        }
        let started = ClipboardRead::started(now);
        let answer = started.answer.clone();
        let (unfinished, wake) = (self.unfinished.clone(), self.wake.clone());
        let thread = std::thread::Builder::new().name("glacex clipboard".to_owned());
        let spawned = thread.spawn(move || {
            let result = read();
            drop(unfinished);
            answer.set((result, Instant::now())).ok();
            if let Some(wake) = wake {
                wake();
            }
        });
        match spawned {
            Ok(_) => started,
            Err(error) => ClipboardRead::answered(Err(error.to_string()), now),
        }
    }
}

pub(crate) trait Clipboard {
    fn wake_with(&mut self, _wake: Wake) {}

    fn start_read(&mut self, now: Instant) -> ClipboardRead {
        ClipboardRead::answered(Ok(self.read()), now)
    }

    fn busy_for(&self, _now: Instant) -> Duration {
        Duration::ZERO
    }

    fn finish_read(&mut self, read: &ClipboardRead, now: Instant) -> Option<String> {
        Some(read.result(now)?.ok().flatten().unwrap_or_default())
    }

    fn start_primary_read(&mut self, now: Instant) -> ClipboardRead {
        ClipboardRead::answered(Ok(self.read_primary()), now)
    }

    fn finish_primary_read(&mut self, read: &ClipboardRead, now: Instant) -> Option<String> {
        Some(read.result(now)?.ok().flatten().unwrap_or_default())
    }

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
    fn wake_with(&mut self, _wake: Wake) {}

    fn start_read(&mut self, now: Instant) -> ClipboardRead {
        ClipboardRead::answered(self.read(), now)
    }

    fn start_primary_read(&mut self, now: Instant) -> ClipboardRead {
        ClipboardRead::answered(self.read_primary(), now)
    }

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
    own_primary_at_read: Option<String>,
    latest_read: Option<ClipboardRead>,
    warned: bool,
}

#[cfg(feature = "clipboard")]
impl<S: SharedClipboard> FallbackClipboard<S> {
    pub(crate) fn new(shared: S) -> Self {
        FallbackClipboard {
            shared,
            unshared: None,
            own_primary: None,
            own_primary_at_read: None,
            latest_read: None,
            warned: false,
        }
    }

    fn choose_primary(&mut self, found: ReadResult, own: Option<String>) -> Option<String> {
        let Some(text) = found.ok()? else {
            return own;
        };
        if self.own_primary == own {
            self.own_primary.take_if(|own| *own != text);
        }
        Some(text)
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
    fn wake_with(&mut self, wake: Wake) {
        self.shared.wake_with(wake);
    }

    fn start_read(&mut self, now: Instant) -> ClipboardRead {
        let read = match &self.unshared {
            Some(text) => ClipboardRead::answered(Ok(Some(text.clone())), now),
            None => self.shared.start_read(now),
        };
        self.latest_read = Some(read.clone());
        read
    }

    fn busy_for(&self, now: Instant) -> Duration {
        let read = self.latest_read.as_ref();
        read.map_or(Duration::ZERO, |read| read.time_left(now))
    }

    fn finish_read(&mut self, read: &ClipboardRead, now: Instant) -> Option<String> {
        let text = read.result(now)?.unwrap_or_else(|error| {
            self.warn(&error);
            None
        });
        Some(text.unwrap_or_default())
    }

    fn start_primary_read(&mut self, now: Instant) -> ClipboardRead {
        let read = self.shared.start_primary_read(now);
        self.own_primary_at_read = self.own_primary.clone();
        self.latest_read = Some(read.clone());
        read
    }

    fn finish_primary_read(&mut self, read: &ClipboardRead, now: Instant) -> Option<String> {
        let found = read.result(now)?;
        let own = self.own_primary_at_read.take();
        if read.is_late(now) {
            return Some(String::new());
        }
        Some(self.choose_primary(found, own).unwrap_or_default())
    }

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
        let found = self.shared.read_primary();
        self.choose_primary(found, self.own_primary.clone())
    }

    fn write_primary(&mut self, text: &str) {
        self.shared.write_primary(text).ok();
        self.own_primary = Some(text.to_owned());
    }

    fn forget_primary(&mut self) {
        self.own_primary = None;
        self.own_primary_at_read = None;
    }
}

#[cfg(feature = "clipboard")]
#[derive(Default)]
struct SystemClipboard {
    opened: Option<arboard::Clipboard>,
    reads: BackgroundReads,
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
    fn wake_with(&mut self, wake: Wake) {
        self.reads.wake = Some(wake);
    }

    fn start_read(&mut self, now: Instant) -> ClipboardRead {
        let read = || SystemClipboard::default().read();
        self.reads.start(read, now)
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    fn start_primary_read(&mut self, now: Instant) -> ClipboardRead {
        if self.reads.are_stuck() {
            return ClipboardRead::answered(Err("too many reads are stuck".to_owned()), now);
        }
        let read = || SystemClipboard::default().read_primary();
        self.reads.start(read, now)
    }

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

#[cfg(test)]
#[derive(Clone, Default)]
pub(crate) struct SlowClipboard {
    reads: Rc<RefCell<Vec<Answer>>>,
    latest_read: Rc<RefCell<Option<ClipboardRead>>>,
}

#[cfg(test)]
impl SlowClipboard {
    pub(crate) fn waiting(&self) -> usize {
        self.reads.borrow().len()
    }

    pub(crate) fn answer(&self, text: Option<&str>) {
        let read = self.reads.borrow_mut().remove(0);
        let result = Ok(text.map(str::to_owned));
        read.set((result, Instant::now())).unwrap();
    }
}

#[cfg(test)]
impl Clipboard for SlowClipboard {
    fn start_read(&mut self, now: Instant) -> ClipboardRead {
        let read = ClipboardRead::started(now);
        self.reads.borrow_mut().push(read.answer.clone());
        *self.latest_read.borrow_mut() = Some(read.clone());
        read
    }

    fn busy_for(&self, now: Instant) -> Duration {
        let read = self.latest_read.borrow();
        read.as_ref()
            .map_or(Duration::ZERO, |read| read.time_left(now))
    }

    fn start_primary_read(&mut self, now: Instant) -> ClipboardRead {
        self.start_read(now)
    }

    fn read(&mut self) -> Option<String> {
        None
    }

    fn write(&mut self, _text: &str) {}

    fn read_primary(&mut self) -> Option<String> {
        None
    }

    fn write_primary(&mut self, _text: &str) {}
}

#[cfg(all(test, feature = "clipboard"))]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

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

    #[test]
    fn a_background_read_wakes_the_window_and_only_counts_within_its_limit() {
        let (woken, wakes) = channel();
        let reads = BackgroundReads {
            wake: Some(Arc::new(move || woken.send(()).unwrap())),
            ..BackgroundReads::default()
        };
        for (late, expected) in [(false, system_has("text")), (true, Ok(None))] {
            let (answer, asked) = channel();
            let now = Instant::now();
            let started = if late { now - LONGEST_READ } else { now };
            let read = reads.start(move || asked.recv().unwrap(), started);
            if !late {
                assert_eq!(read.result(now), None);
                assert_eq!(read.time_left(now), LONGEST_READ);
                let soon = now + LONGEST_READ - Duration::from_millis(1);
                assert_eq!(read.result(soon), None);
                assert_eq!(read.time_left(soon), Duration::from_millis(1));
            }
            answer.send(system_has("text")).unwrap();
            wakes.recv_timeout(LONGEST_READ).unwrap();
            assert_eq!(read.time_left(now), Duration::ZERO);
            assert_eq!(read.result(now), Some(expected));
        }
    }

    #[test]
    fn stuck_reads_are_given_up_and_after_four_nothing_is_read_until_one_ends() {
        let (woken, wakes) = channel();
        let reads = BackgroundReads {
            wake: Some(Arc::new(move || woken.send(()).unwrap())),
            ..BackgroundReads::default()
        };
        let now = Instant::now();
        let mut stuck = Vec::new();
        for _ in 0..MOST_STUCK_READS {
            let (answer, asked) = channel();
            let read = reads.start(move || asked.recv().unwrap(), now);
            assert_eq!(read.result(now), None);
            assert_eq!(read.result(now + LONGEST_READ), Some(Ok(None)));
            stuck.push(answer);
        }
        let refused = reads.start(|| unreachable!(), now);
        assert_eq!(refused.result(now), Some(Ok(None)));

        stuck[0].send(system_has("late")).unwrap();
        wakes.recv_timeout(LONGEST_READ).unwrap();
        let read = reads.start(|| system_has("text"), Instant::now());
        wakes.recv_timeout(LONGEST_READ).unwrap();
        assert_eq!(read.result(now), Some(system_has("text")));
    }

    #[test]
    fn a_read_finds_unshared_text_and_answers_a_failure_with_nothing() {
        let now = Instant::now();
        let mut clipboard = FallbackClipboard::new(FakeShared::default());
        clipboard.shared.fails = true;
        clipboard.write("unshared");
        let read = clipboard.start_read(now);
        let text = clipboard.finish_read(&read, now);
        assert_eq!(text.as_deref(), Some("unshared"));

        let mut clipboard = FallbackClipboard::new(FakeShared::default());
        let failed = ClipboardRead::answered(Err("denied".to_owned()), now);
        let text = clipboard.finish_read(&failed, now);
        assert_eq!(text.as_deref(), Some(""));
        assert!(clipboard.warned);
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

    #[test]
    fn a_background_read_of_the_primary_selection_uses_our_copy_only_if_it_is_empty() {
        let now = Instant::now();
        for (found, expected) in [
            (system_has("theirs"), "theirs"),
            (Ok(None), "ours"),
            (Err("denied".to_owned()), ""),
        ] {
            let mut clipboard = FallbackClipboard::new(FakePrimary(found));
            clipboard.write_primary("ours");
            let read = clipboard.start_primary_read(now);
            let text = clipboard.finish_primary_read(&read, now);
            assert_eq!(text.as_deref(), Some(expected));
        }

        let mut clipboard = FallbackClipboard::new(FakePrimary(Ok(None)));
        clipboard.write_primary("ours");
        clipboard.start_primary_read(now);
        let unanswered = ClipboardRead::started(now);
        assert_eq!(clipboard.finish_primary_read(&unanswered, now), None);
        let text = clipboard.finish_primary_read(&unanswered, now + LONGEST_READ);
        assert_eq!(text.as_deref(), Some(""));

        let read = clipboard.start_primary_read(now);
        clipboard.forget_primary();
        let text = clipboard.finish_primary_read(&read, now);
        assert_eq!(text.as_deref(), Some(""));
    }

    struct NeverAnswers;

    impl SharedClipboard for NeverAnswers {
        fn start_read(&mut self, now: Instant) -> ClipboardRead {
            ClipboardRead::started(now)
        }
        fn start_primary_read(&mut self, now: Instant) -> ClipboardRead {
            ClipboardRead::started(now)
        }
        fn read(&mut self) -> Result<Option<String>, String> {
            Ok(None)
        }
        fn write(&mut self, _text: &str) -> Result<(), String> {
            Ok(())
        }
    }

    #[test]
    fn both_kinds_of_reads_keep_the_clipboard_busy_until_their_limit() {
        let now = Instant::now();
        let start: [fn(&mut dyn Clipboard, Instant) -> ClipboardRead; 2] = [
            |clipboard, now| clipboard.start_read(now),
            |clipboard, now| clipboard.start_primary_read(now),
        ];
        for start in start {
            let mut clipboard = FallbackClipboard::new(NeverAnswers);
            assert_eq!(clipboard.busy_for(now), Duration::ZERO);
            start(&mut clipboard, now);
            assert_eq!(clipboard.busy_for(now), LONGEST_READ);
            assert_eq!(clipboard.busy_for(now + LONGEST_READ), Duration::ZERO);
        }
    }

    #[test]
    fn a_selection_made_during_a_read_is_not_mixed_up_with_its_answer() {
        let now = Instant::now();
        for (found, expected) in [(system_has("theirs"), "theirs"), (Ok(None), "before")] {
            let mut clipboard = FallbackClipboard::new(FakePrimary(found));
            clipboard.write_primary("before");
            let read = clipboard.start_primary_read(now);
            clipboard.write_primary("after");
            let text = clipboard.finish_primary_read(&read, now);
            assert_eq!(text.as_deref(), Some(expected));
            clipboard.shared.0 = Ok(None);
            assert_eq!(clipboard.read_primary().as_deref(), Some("after"));
        }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn a_middle_click_after_four_stuck_reads_fails_instead_of_finding_nothing() {
        let mut system = SystemClipboard::default();
        let stuck = [(); MOST_STUCK_READS].map(|()| system.reads.unfinished.clone());
        let now = Instant::now();
        let refused = system.start_primary_read(now).result(now).unwrap();
        assert!(refused.is_err());
        drop(stuck);
        assert!(!system.reads.are_stuck());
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
