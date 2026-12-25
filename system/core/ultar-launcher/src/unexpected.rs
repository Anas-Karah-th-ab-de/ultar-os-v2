//! An app that ends without anybody having asked it to: the person saw it vanish, or saw nothing
//! at all, and only the log knew why. They are told now – that it "closed unexpectedly", or that
//! it "could not be opened" when it never showed a window –, with a button that opens it again.
//!
//! Nothing is said of an end that was wanted: the person closed the app or left (the launcher
//! asked it to end then), it ended with code 0, or somebody sent it `SIGTERM`. What the person
//! closed by its window the launcher knows from the shell ([`crate::windows`]). Nor of an app that
//! refused a file and told them why itself ([`EXIT_TOLD`]).

use crate::appid::AppId;
use crate::error::LaunchError;
use crate::instances::Key;
use crate::launcher::{lock, Launcher};
use crate::windows::Fate;
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_bus::messages::launcher::{Exit, Role, EXIT_TOLD};
use ultar_bus::messages::notify::{Action, Body, Category, Post, Urgency, OPEN_APP};
use ultar_bus::messages::shell::ShellWindows;
use ultar_bus::{Text, TextArg};
use ultar_service::log::{Level, Record};

/// So long after the end the launcher decides: what the shell says of the last windows is on its
/// way then.
const SETTLED: Duration = Duration::from_secs(1);
/// How long the notification service may take.
const WAIT: Duration = Duration::from_secs(5);

/// What the person is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Word {
    /// It was in use and is gone.
    Crashed,
    /// It ended before it showed a window.
    Ended,
    /// The system could not start it.
    NotStarted,
    /// As many apps run as may.
    TooMany,
}

impl Word {
    /// Stable lower-case word (the log, the text keys).
    const fn word(self) -> &'static str {
        match self {
            Self::Crashed => "crashed",
            Self::Ended => "ended",
            Self::NotStarted => "not_started",
            Self::TooMany => "too_many",
        }
    }

    /// The notification about `app`, which the person knows as `name`.
    fn post(self, app: &AppId, name: String) -> Post {
        let (title, again) = match self {
            Self::Crashed => ("launcher.fell.crashed", "launcher.fell.again"),
            _ => ("launcher.fell.not_opened", "launcher.fell.retry"),
        };
        let body = format!("launcher.fell.{}.why", self.word());
        Post {
            urgency: Urgency::Normal,
            category: Category::System,
            app_id: app.as_str().to_owned(),
            title: Text::key(title).with(TextArg::Verbatim(name)),
            body: Body::Localized(Text::key(&body)),
            actions: vec![Action {
                id: OPEN_APP.to_owned(),
                label: Text::key(again),
            }],
        }
    }
}

/// Whether `app`, which ended like this, fell: not one that is done, nor one that did what
/// `SIGTERM` asks for (143: said by the program around it), nor one of the system that told the
/// person itself why it goes. (To a program of another system that number means nothing.)
fn fell(app: &AppId, exit: Exit) -> bool {
    let told = exit == Exit::Code(EXIT_TOLD.into()) && !app.as_str().starts_with("foreign.");
    !told && !matches!(exit, Exit::Code(0 | 143) | Exit::Signal(15))
}

/// Whether `app`, which was in use, crashed. A program for Windows says with its code whatever
/// it likes, also when the person quits it: only a signal is a crash there (128 and its number,
/// as the program around it says). An Android app that is done may end itself with `SIGKILL`.
fn crashed(app: &AppId, exit: Exit) -> bool {
    match app.as_str() {
        id if id.starts_with("foreign.exe-") => {
            matches!(exit, Exit::Signal(_) | Exit::Code(129..=192))
        }
        id if id.starts_with("foreign.apk-") => !matches!(exit, Exit::Signal(9) | Exit::Code(137)),
        _ => true,
    }
}

/// What to say when an app was not started; `None`: who asked says it, or nobody needs to hear.
fn refused(error: LaunchError) -> Option<Word> {
    match error {
        LaunchError::Limit => Some(Word::TooMany),
        // (its cell was there and ended: said at its end)
        LaunchError::StartFailed => None,
        LaunchError::NoOpen | LaunchError::Invalid => None,
        LaunchError::ShuttingDown | LaunchError::Nobody => None,
        _ => Some(Word::NotStarted),
    }
}

impl Launcher {
    /// The shell said which apps have windows.
    pub(crate) fn windows_report(&self, said: &ShellWindows) {
        let mut core = lock(&self.core);
        core.sleep.windows.report(said, Instant::now());
    }

    /// The person hears about the app of `key` from somebody else.
    pub(crate) fn told_elsewhere(&self, key: &Key) {
        let mut core = lock(&self.core);
        core.sleep.windows.may_tell(&key.0, Instant::now());
    }

    /// The app of `key` ended as `exit` says after it `ran`, and nobody had asked it to.
    pub(crate) fn ended_by_itself(self: &Arc<Self>, key: &Key, exit: Exit, ran: Duration) {
        if key.1 != Role::Ui || !fell(&key.0, exit) {
            return;
        }
        let ended = Instant::now();
        self.aside(&key.0, move |launcher, app| {
            std::thread::sleep(SETTLED);
            launcher.tell_fate(app, exit, (ran, ended));
        });
    }

    /// `launcher.start` of the shell for `app` was refused: the person touched an icon, and
    /// nothing happened.
    pub(crate) fn start_refused(self: &Arc<Self>, app: &str, role: Role, error: LaunchError) {
        let word = refused(error).filter(|_| role == Role::Ui);
        if let (Some(word), Ok(app)) = (word, AppId::new(app)) {
            self.aside(&app, move |launcher, app| launcher.tell(app, word));
        }
    }

    /// Does `work` on a thread of its own: who hears of an end has little stack and other work.
    fn aside(self: &Arc<Self>, app: &AppId, work: impl FnOnce(&Launcher, &AppId) + Send + 'static) {
        let (launcher, app) = (Arc::clone(self), app.clone());
        let _ = std::thread::Builder::new()
            .name("ultar-launcher-fell".into())
            .spawn(move || work(&launcher, &app));
    }

    fn tell_fate(&self, app: &AppId, exit: Exit, (ran, ended): (Duration, Instant)) {
        let fate = {
            let core = lock(&self.core);
            // opened again meanwhile: the person saw it
            let key = (app.clone(), Role::Ui);
            let runs = core.instances.get(&key).map(|i| i.state.is_active());
            let fate = core.sleep.windows.fate(app, ran, ended);
            fate.filter(|_| runs != Some(true))
        };
        match (fate, exit) {
            (None, _) => {}
            (Some(Fate::Crashed), _) if !crashed(app, exit) => {}
            (Some(Fate::Crashed), _) => self.tell(app, Word::Crashed),
            (Some(Fate::NeverOpened), Exit::Setup(_)) => self.tell(app, Word::NotStarted),
            (Some(Fate::NeverOpened), _) => self.tell(app, Word::Ended),
        }
    }

    /// Tells the person `word` about `app`, unless nobody is there or they heard of it just now.
    fn tell(&self, app: &AppId, word: Word) {
        let bus = lock(&self.bus).clone();
        let may = {
            let mut core = lock(&self.core);
            let here = !core.stopping && core.people.may_start();
            here && core.sleep.windows.may_tell(app, Instant::now())
        };
        let (true, Some(bus)) = (may, bus) else {
            return;
        };
        let post = word.post(app, self.named(app.as_str()).name);
        let told = bus.call(&post, WAIT).is_ok();
        self.logger.emit(
            Record::new(Level::Warn, "launcher.fell")
                .id_or_invalid("app", app.as_str())
                .word("how", word.word())
                .flag("told", told),
        );
    }
}

#[cfg(test)]
#[path = "unexpected_tests.rs"]
mod tests;
