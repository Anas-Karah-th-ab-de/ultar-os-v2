//! Saving on a thread of its own: the launcher, the storage or both may take seconds, and
//! the window keeps drawing and taking keys meanwhile.
//!
//! An app that lives in handed-over files owns one [`Saves`]. It gives the bytes as they are
//! at that moment ([`Saves::start`]) and goes on; its event loop asks with [`Saves::ended`]
//! whether the save has ended. Until then the document counts as unsaved, and it stays
//! unsaved when it was changed in between ([`Ended::revision`]). A save that takes its time is
//! told of in the window ([`Saves::telling`]). Where already the bytes of a large document take
//! seconds, they are made on that thread, too ([`Saves::start_made`]); one that has a path here
//! is written there by the app's own way ([`Saves::start_own`]).

use crate::Kept;
use std::io;
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

/// How long a save runs before the window tells of it: most are over by then, and a line that
/// only flashes up helps nobody.
pub const TELL_AFTER: Duration = Duration::from_millis(400);

/// How a save ended. `T` is what the app does afterwards; its default is "nothing".
pub struct Ended<T> {
    /// The file: a save replaces it, so the next one needs this handle. Missing after
    /// [`Saves::start_own`], and when the thread itself was lost.
    pub kept: Option<Kept>,
    /// Whether it was saved.
    pub result: io::Result<()>,
    /// The number of the state the bytes were made of (the app's own count).
    pub revision: u64,
    /// The file's name, for the message.
    pub name: String,
    /// What the app does now.
    pub then: T,
    /// "Save" was asked again after the document had changed.
    pub again: bool,
    /// It was a new file, where the document lives from now on.
    pub new: bool,
}

/// The save under way: everything of [`Ended`] that is known at the start.
struct Running<T> {
    answer: Receiver<Answer>,
    revision: u64,
    name: String,
    then: T,
    again: bool,
    new: bool,
    started: Instant,
    /// The person asked for something meanwhile (to save again, to close).
    asked: bool,
    /// What the window tells already: `Some(true)`, that something follows the save.
    told: Option<bool>,
}

impl<T> Running<T> {
    fn of(answer: Receiver<Answer>, revision: u64, (name, then): (String, T)) -> Running<T> {
        Running {
            answer,
            revision,
            name,
            then,
            again: false,
            new: false,
            started: Instant::now(),
            asked: false,
            told: None,
        }
    }
}

/// How the bytes of a save are made.
pub type Make = Box<dyn FnOnce() -> io::Result<Vec<u8>> + Send>;

/// What a save says at its end: the file it was handed, and whether it is saved.
type Answer = (Option<Kept>, io::Result<()>);

/// A new file to save into, chosen while another save still ran.
pub struct Next<T> {
    /// The file.
    pub kept: Kept,
    /// Its name.
    pub name: String,
    /// What the app does once it is saved.
    pub then: T,
}

/// The saves of one window: one at a time.
pub struct Saves<T> {
    running: Option<Running<T>>,
    next: Option<Next<T>>,
}

impl<T> Default for Saves<T> {
    fn default() -> Self {
        Saves {
            running: None,
            next: None,
        }
    }
}

impl<T: Default + PartialEq> Saves<T> {
    /// Whether a save is under way (the window looks for its end more often).
    pub fn running(&self) -> bool {
        self.running.is_some()
    }

    /// Saves `bytes`, the state number `revision`, into `to.kept`; `new`: a file the document
    /// moves into. The app starts none while one is [`Saves::running`]. Without a launcher
    /// (a file saved in place) it is done at once and [`Saves::ended`] says so.
    pub fn start(&mut self, to: Next<T>, bytes: Vec<u8>, revision: u64, new: bool) {
        self.start_made(to, Box::new(move || Ok(bytes)), revision, new);
    }

    /// Like [`Saves::start`] with bytes that are only made there, on the save's thread.
    pub fn start_made(&mut self, to: Next<T>, make: Make, revision: u64, new: bool) {
        let run = Running::of(save_apart(to.kept, make), revision, (to.name, to.then));
        self.running = Some(Running { new, ..run });
    }

    /// Lets `write` save the document called `name`, the state number `revision`, where it has
    /// its place (no file was handed over); `then` follows.
    pub fn start_own<F>(&mut self, (name, then): (String, T), revision: u64, write: F)
    where
        F: FnOnce() -> io::Result<()> + Send + 'static,
    {
        let (done, answer) = channel();
        let run = move || {
            let _ = done.send((None, write()));
        };
        // (without a thread nobody answers: the save has failed)
        let thread = std::thread::Builder::new().name("ultar-save".into());
        let _ = thread.spawn(run);
        self.running = Some(Running::of(answer, revision, (name, then)));
    }

    /// How the save under way ended; `None` while it runs or when there is none.
    pub fn ended(&mut self) -> Option<Ended<T>> {
        let (kept, result) = match self.running.as_ref()?.answer.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => (None, Err(io::ErrorKind::BrokenPipe.into())),
        };
        let run = self.running.take()?;
        Some(Ended {
            kept,
            result,
            revision: run.revision,
            name: run.name,
            then: run.then,
            again: run.again,
            new: run.new,
        })
    }

    /// A new file that came while a save is under way: it is saved into afterwards.
    pub fn wait(&mut self, next: Next<T>) {
        if let Some(older) = self.next.replace(next) {
            older.kept.discard_apart();
        }
    }

    /// The new file that waited, once the save before has ended.
    pub fn waited(&mut self) -> Option<Next<T>> {
        self.next.take()
    }

    /// Whether the save under way holds the whole state `revision`: then `then` follows it
    /// and nobody is asked about "unsaved changes". Asked a second time it says no, so the
    /// question comes after all: a launcher that does not answer must not hold the person.
    pub fn covers(&mut self, revision: u64, then: T) -> bool {
        let run = self.running.as_mut();
        match run.filter(|r| r.revision == revision && r.then == T::default()) {
            Some(run) => {
                run.then = then;
                run.asked = true;
                true
            }
            None => false,
        }
    }

    /// "Save" (then `then`) while a save is under way: what changed since is saved after it
    /// ([`Ended::again`]). `false`: none is under way.
    pub fn again(&mut self, revision: u64, then: T) -> bool {
        let Some(run) = self.running.as_mut() else {
            return false;
        };
        run.again |= run.revision != revision;
        run.asked = true;
        if then != T::default() {
            run.then = then;
        }
        true
    }

    /// The save the window tells of – its file's name and what follows it: one that takes its
    /// time ([`TELL_AFTER`]), or any the person waits for (they asked to save again or to close
    /// and must see why nothing happens yet).
    pub fn telling(&self) -> Option<(&str, &T)> {
        let run = self.running.as_ref()?;
        let tells = run.asked || run.started.elapsed() >= TELL_AFTER;
        tells.then_some((run.name.as_str(), &run.then))
    }

    /// Whether [`Saves::telling`] says something else than at the last question: the window
    /// writes its line anew.
    pub fn told(&mut self) -> bool {
        let now = self.telling().map(|(_, then)| *then != T::default());
        let run = self.running.as_mut().filter(|run| run.told != now);
        run.map(|run| run.told = now).is_some()
    }

    /// Another document is shown: the end of the save under way no longer concerns it (its
    /// thread finishes it).
    pub fn forget(&mut self) {
        *self = Saves::default();
    }
}

impl Kept {
    /// Another handle on the same file and launcher, to save with while the document keeps
    /// its own.
    pub fn twin(&self) -> io::Result<Kept> {
        Ok(Kept::new(self.file.try_clone()?, self.bus.clone()))
    }

    /// Like [`Kept::discard`], without waiting for the launcher.
    pub fn discard_apart(self) {
        if self.bus.is_some() {
            let thread = std::thread::Builder::new().name("ultar-save".into());
            let _ = thread.spawn(move || self.discard());
        }
    }
}

type Work = (Kept, Make);

/// [`Kept::save`] on a thread of its own; at once without a launcher or without a thread.
fn save_apart(kept: Kept, make: Make) -> Receiver<Answer> {
    let (done, answer) = channel();
    let (hand, work) = channel::<Work>();
    let tell = done.clone();
    let run = move || {
        if let Ok(work) = work.recv() {
            save(work, &tell);
        }
    };
    let thread = std::thread::Builder::new().name("ultar-save".into());
    let apart = kept.bus.is_some() && thread.spawn(run).is_ok();
    let here = if apart {
        hand.send((kept, make)).err().map(|unsent| unsent.0)
    } else {
        Some((kept, make))
    };
    if let Some(work) = here {
        save(work, &done);
    }
    answer
}

fn save((mut kept, make): Work, done: &Sender<Answer>) {
    let result = make().and_then(|bytes| kept.save(&bytes));
    let _ = done.send((Some(kept), result));
}
