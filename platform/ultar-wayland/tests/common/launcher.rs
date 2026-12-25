//! A stand-in for the launcher at the other end of the files channel (the real one:
//! `ultar-launcher` `tests/handover_cell.rs`).
#![allow(dead_code)]

use std::fs::File;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use ultar_bus::cellfiles::{answer, Answer, Ask, Channel};
use ultar_bus::messages::filepick::Purpose;

/// What the stand-in for the launcher does with a question.
#[derive(Clone)]
pub enum Choice {
    /// Hands `path` over, to read only or to edit; a missing file is made.
    File(PathBuf, bool),
    /// Hands several over, to edit.
    Files(Vec<PathBuf>),
    /// Makes the file with the suggested name in this folder.
    New(PathBuf),
    Nothing,
    Refuse,
}

/// The stand-in, on a thread of its own until the bridge closes its end.
pub struct Launcher {
    /// What was asked, in this order.
    pub asked: Arc<Mutex<Vec<Ask>>>,
}

struct Desk {
    channel: Channel,
    /// The files handed over, and the save that is under way (its ticket, the file).
    given: Vec<PathBuf>,
    saving: Option<(u64, PathBuf)>,
    tickets: u64,
}

fn copy_of(path: &Path) -> PathBuf {
    path.with_extension("copy")
}

impl Launcher {
    /// Answers the first question with the first of `choices` and so on, the last one for ever;
    /// `saves`: what the program changed may be saved. The bridge's end of the channel.
    pub fn start(choices: Vec<Choice>, saves: bool) -> (Self, UnixStream) {
        let (own, bridge) = UnixStream::pair().unwrap();
        let asked: Arc<Mutex<Vec<Ask>>> = Arc::default();
        let heard = Arc::clone(&asked);
        std::thread::spawn(move || {
            let mut desk = Desk {
                channel: Channel::new(own),
                given: Vec::new(),
                saving: None,
                tickets: 0,
            };
            let mut choices = choices.into_iter().peekable();
            while let Ok(next) = desk.channel.next_ask() {
                let Some((ask, fd)) = next else { continue };
                heard.lock().unwrap().push(ask.clone());
                match ask {
                    Ask::Pick { id, purpose, name } => {
                        let choice = choices.peek().cloned().unwrap_or(Choice::Refuse);
                        if choices.len() > 1 {
                            choices.next();
                        }
                        desk.pick(id, purpose, &name, &choice);
                    }
                    Ask::Begin { id } => desk.begin(id, saves, &File::from(fd.unwrap())),
                    Ask::End { id, ticket, keep } => desk.end(id, ticket, keep),
                    Ask::Kept { id } => {
                        answer(desk.channel.stream(), id, &Answer::Saved(true), None).unwrap();
                    }
                }
            }
        });
        (Self { asked }, bridge)
    }

    /// The names the program suggested and what it asked for.
    pub fn questions(&self) -> Vec<(Purpose, String)> {
        let asked = self.asked.lock().unwrap();
        let picks = asked.iter().filter_map(|ask| match ask {
            Ask::Pick { purpose, name, .. } => Some((*purpose, name.clone())),
            _ => None,
        });
        picks.collect()
    }
}

impl Desk {
    fn say(&self, id: u32, what: &Answer, file: Option<&File>) {
        let _ = answer(self.channel.stream(), id, what, file.map(AsFd::as_fd));
    }

    fn give(&mut self, id: u32, path: &Path, edit: bool, new: bool) {
        let mut options = File::options();
        options.read(!new).write(edit || new).create(new);
        let file = options.open(path).unwrap();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        self.given.push(path.to_owned());
        self.say(id, &Answer::Chosen { name }, Some(&file));
    }

    fn pick(&mut self, id: u32, purpose: Purpose, name: &str, choice: &Choice) {
        match choice {
            Choice::File(path, edit) => self.give(id, path, *edit, purpose == Purpose::Save),
            Choice::New(folder) => self.give(id, &folder.join(name), true, true),
            Choice::Files(paths) => {
                assert_eq!(purpose, Purpose::Several);
                paths
                    .iter()
                    .for_each(|path| self.give(id, path, true, false));
                self.say(id, &Answer::Cancelled, None);
            }
            Choice::Nothing => self.say(id, &Answer::Cancelled, None),
            Choice::Refuse => self.say(id, &Answer::Refused, None),
        }
    }

    /// The person's file whose open descriptor the bridge showed.
    fn shown(&self, file: &File) -> Option<PathBuf> {
        use std::os::unix::fs::MetadataExt;
        let key = |m: std::fs::Metadata| (m.dev(), m.ino());
        let shown = file.metadata().map(key).ok()?;
        let given = self.given.iter();
        given
            .filter(|p| p.metadata().map(key).ok() == Some(shown))
            .last()
            .cloned()
    }

    fn begin(&mut self, id: u32, saves: bool, file: &File) {
        let Some(path) = self.shown(file).filter(|_| saves) else {
            return self.say(id, &Answer::Refused, None);
        };
        self.tickets += 1;
        let copy = File::create(copy_of(&path)).unwrap();
        self.saving = Some((self.tickets, path));
        let ticket = self.tickets;
        self.say(id, &Answer::Copy { ticket }, Some(&copy));
    }

    fn end(&mut self, id: u32, ticket: u64, keep: bool) {
        let Some((under_way, path)) = self.saving.take() else {
            return self.say(id, &Answer::Refused, None);
        };
        assert_eq!(ticket, under_way);
        if keep {
            std::fs::rename(copy_of(&path), &path).unwrap();
        }
        self.say(id, &Answer::Saved(keep), None);
    }
}
