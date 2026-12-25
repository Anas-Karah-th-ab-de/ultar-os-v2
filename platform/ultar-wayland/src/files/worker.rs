//! The thread that reads and writes whole files: it makes the copies the program opens and brings
//! back what it saved ([`super::kept`]). It reaches the launcher through the serving thread.

use super::kept::{Copies, Saver};
use std::fs::File;
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::cellfiles::{Answer, Ask};

/// Longest wait for the launcher's answer to a save.
const SAVE_WAIT: Duration = Duration::from_secs(10);
/// How often the copies are looked at while there are any.
const LOOK: Duration = Duration::from_millis(250);
/// The numbers of the questions about saves; the portal's count up from 1.
pub const SAVE_MARK: u32 = 1 << 31;

/// What is to be done.
pub enum Job {
    /// The person chose `file` for the question `id`.
    File {
        /// The question.
        id: u32,
        /// The file's name.
        name: String,
        /// The file, open.
        file: File,
        /// It was made to save into.
        new: bool,
    },
    /// The question ended; whether it was refused.
    End(u32, bool),
}

/// What was done.
pub enum Done {
    /// Where the program finds the file (`None`: it could not be copied).
    File(u32, Option<PathBuf>),
    /// [`Job::End`].
    End(u32, bool),
}

/// A question of the worker for the launcher.
pub struct Question {
    /// What it asks.
    pub ask: Ask,
    /// The descriptor that goes along.
    pub file: Option<File>,
    /// Where the answer goes.
    pub answer: Sender<(Answer, Option<File>)>,
}

/// The serving thread's side.
pub struct Worker {
    /// Closed when no more comes: the worker saves what is left and ends.
    pub jobs: Sender<Job>,
    /// What it has done.
    pub done: Receiver<Done>,
    /// What it wants to know.
    pub questions: Receiver<Question>,
    /// Readable when one of the two has something; closed when the worker is over.
    pub bell: UnixStream,
    /// Breaks off a copy that is being made for the program.
    pub stop: Arc<AtomicBool>,
}

/// The worker's side.
struct Desk {
    done: Sender<Done>,
    questions: Sender<Question>,
    bell: UnixStream,
    last: u32,
}

impl Worker {
    /// Starts the thread with the copies of this run.
    pub fn start(mut copies: Copies) -> std::io::Result<Self> {
        let (bell, rings) = UnixStream::pair()?;
        // a bell nobody has answered yet is loud enough
        rings.set_nonblocking(true)?;
        let ((jobs, todo), (done, results)) = (channel(), channel());
        let (questions, asked) = channel();
        let mut desk = Desk {
            done,
            questions,
            bell: rings,
            last: 0,
        };
        let stop = copies.stop();
        std::thread::Builder::new()
            .name("ultar-wayland-copy".into())
            .spawn(move || desk.work(&todo, &mut copies))?;
        Ok(Self {
            jobs,
            done: results,
            questions: asked,
            bell,
            stop,
        })
    }
}

impl Desk {
    fn ring(&mut self) {
        let _ = self.bell.write(&[1]);
    }

    fn say(&mut self, done: Done) {
        let _ = self.done.send(done);
        self.ring();
    }

    fn work(&mut self, jobs: &Receiver<Job>, copies: &mut Copies) {
        if copies.found() {
            // what is kept at the end needs no word: the launcher looks when the cell is gone
            let id = self.number();
            self.asked(Ask::Kept { id }, None);
        }
        loop {
            let job = match copies.any() {
                true => jobs.recv_timeout(LOOK),
                false => jobs.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match job {
                Ok(Job::File {
                    id,
                    name,
                    file,
                    new,
                }) => {
                    let path = copies.add(&name, file, new);
                    if let Err(e) = &path {
                        eprintln!("ultar-wayland: the chosen file could not be copied: {e}");
                    }
                    self.say(Done::File(id, path.ok()));
                }
                Ok(Job::End(id, refused)) => self.say(Done::End(id, refused)),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            copies.save(self, false);
        }
        copies.finish(self);
    }

    /// Asks the launcher and waits for its answer.
    fn asked(&mut self, ask: Ask, file: Option<File>) -> Option<(Answer, Option<File>)> {
        let (answer, answered) = channel();
        let question = Question { ask, file, answer };
        self.questions.send(question).ok()?;
        self.ring();
        answered.recv_timeout(SAVE_WAIT).ok()
    }

    fn number(&mut self) -> u32 {
        self.last = self.last.wrapping_add(1) | SAVE_MARK;
        self.last
    }
}

impl Saver for Desk {
    fn save(&mut self, proof: &File, write: &mut dyn FnMut(&mut File) -> bool) -> Option<File> {
        let id = self.number();
        let (answer, copy) = self.asked(Ask::Begin { id }, Some(proof.try_clone().ok()?))?;
        let (Answer::Copy { ticket }, Some(mut copy)) = (answer, copy) else {
            return None;
        };
        let keep = write(&mut copy);
        let id = self.number();
        let (answer, _) = self.asked(Ask::End { id, ticket, keep }, None)?;
        (answer == Answer::Saved(true)).then_some(copy)
    }
}
