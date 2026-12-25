//! Saving on a thread of its own: the launcher, the storage or both may take seconds, and
//! the window keeps drawing and taking keys meanwhile.
//!
//! An app that lives in handed-over files owns one [`Saves`]. It gives the bytes as they are
//! at that moment ([`Saves::start`]) and goes on; its event loop asks with [`Saves::ended`]
//! whether the save has ended. Until then the document counts as unsaved, and it stays
//! unsaved when it was changed in between ([`Ended::revision`]).

use crate::Kept;
use std::io;
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};

/// How a save ended. `T` is what the app does afterwards; its default is "nothing".
pub struct Ended<T> {
    /// The file: a save replaces it, so the next one needs this handle. Missing only when
    /// the thread itself was lost.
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
    answer: Receiver<(Kept, io::Result<()>)>,
    revision: u64,
    name: String,
    then: T,
    again: bool,
    new: bool,
}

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
        self.running = Some(Running {
            answer: save_apart(to.kept, bytes),
            revision,
            name: to.name,
            then: to.then,
            again: false,
            new,
        });
    }

    /// How the save under way ended; `None` while it runs or when there is none.
    pub fn ended(&mut self) -> Option<Ended<T>> {
        let (kept, result) = match self.running.as_ref()?.answer.try_recv() {
            Ok((kept, result)) => (Some(kept), result),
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
        if then != T::default() {
            run.then = then;
        }
        true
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

type Work = (Kept, Vec<u8>);

/// [`Kept::save`] on a thread of its own; at once without a launcher or without a thread.
fn save_apart(kept: Kept, bytes: Vec<u8>) -> Receiver<(Kept, io::Result<()>)> {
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
        hand.send((kept, bytes)).err().map(|unsent| unsent.0)
    } else {
        Some((kept, bytes))
    };
    if let Some(work) = here {
        save(work, &done);
    }
    answer
}

fn save((mut kept, bytes): Work, done: &Sender<(Kept, io::Result<()>)>) {
    let result = kept.save(&bytes);
    let _ = done.send((kept, result));
}
