//! One person at a time (OFFEN-PLAN 1.6, `docs/archiv/architecture/adr-personen.md`).
//!
//! The file areas and the apps' data every service looks for are those of the **person in
//! front**; those of the others lie in a folder of their own, `<people_root>/<uid>`, which only
//! the launcher reaches (`0700`). When another person signs in the two change hands by name
//! ([`swap`]) – only while no app runs, and written down step by step ([`journal`]): after a
//! crash or a power cut at any moment exactly one person's things lie in place, whole.
//!
//! * The session service says who comes ([`Launcher::person_front`]) and that the person in
//!   front leaves ([`Launcher::person_end`]); it lets nobody in before the launcher answered.
//! * Nobody in front: no app starts, whoever asks, and no file is handed over ([`Gate`]) – what
//!   lies in place then is still the last person's. A device without any account is told so by
//!   the session service ([`Launcher::person_none`]): there apps start without a person.
//! * What was there before people were told apart belongs to the first administrator.
//! * With the files change hands: the rights a person gave the apps ([`grants`]), their shares
//!   ([`crate::places`]), and everything the launcher keeps in memory about them is forgotten.
//! * Shared by all: which apps are installed, their programs, their versions, their user ids.
//!
//! Without `people_root` in the configuration nobody is told apart (tests, development).

mod answer;
mod grants;
pub mod journal;
mod leave;
mod removed;
pub mod swap;
mod trouble;

pub(crate) use answer::{answer, ask_who, personal};

use crate::clean::Owner;
use crate::config::Config;
use crate::error::LaunchError;
use crate::launcher::{lock, Launcher};
use crate::places::SHARES_FILE;
use crate::store::{StateError, Store};
use journal::{Person, Phase};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};
use swap::{InPlace, Step};
use trouble::Trouble;
use ultar_bus::messages::launcher::{PersonFront, PersonOutcome};
use ultar_service::log::{Level, Logger, Record};

/// Largest table of shares taken over from the time before people were told apart.
const MAX_SHARES_FILE: u64 = 1 << 20;

/// Whether apps start and files are handed over.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gate {
    /// People are not told apart here, or this device has no account: nobody could sign in,
    /// and what lies in place is nobody's yet.
    Free,
    /// Nobody is in front.
    Closed,
    /// The person in front leaves: their apps still save, none starts.
    Leaving,
    /// The person whose things lie in place is in front.
    Open,
    /// An exchange could be neither finished nor taken back (the disk refused): nobody gets
    /// what lies in place until that works.
    Broken,
}

/// One exchange at a time, and no file in place opened during it.
#[derive(Default)]
pub struct Turns {
    /// Held by `person_front`, `person_end`, `person_none` and `person_remove`.
    turn: Mutex<()>,
    /// Read by whoever opens a file in place through the launcher, written by an exchange.
    files: RwLock<()>,
}

impl Turns {
    /// Held while a file in place is opened, listed or named.
    pub(crate) fn files(&self) -> RwLockReadGuard<'_, ()> {
        self.files.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn exchange(&self) -> RwLockWriteGuard<'_, ()> {
        self.files.write().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Whose things lie in place.
#[derive(Debug)]
pub struct People {
    /// The folders of the persons who are not in front (`None`: nobody is told apart).
    root: Option<PathBuf>,
    place: InPlace,
    front: Option<Person>,
    gate: Gate,
    /// Counts the persons who left: an answer that comes later is not for the next one.
    era: u64,
    /// The rights the person in front refused apps that asked ([`crate::askright`]).
    pub(crate) refused: crate::askright::Refused,
}

fn io(error: std::io::Error) -> LaunchError {
    LaunchError::Storage(StateError::Io(error.kind()))
}

impl People {
    /// Reads whose things lie in place and finishes what an ended launcher left half done –
    /// before anything else touches the areas or the apps' data.
    pub(crate) fn open(config: &Config, store: &mut Store, logger: &Logger) -> Self {
        let mut people = Self::unread(config);
        if let Err(trouble) = people.recover(store, &mut || {}) {
            logger.emit(trouble.tell(Record::new(Level::Error, "launcher.people_broken")));
        }
        people.finish_removals(logger);
        people
    }

    fn unread(config: &Config) -> Self {
        Self {
            root: config.paths.apps.people_root.clone(),
            place: InPlace {
                areas: config.paths.areas_root.clone(),
                appdata: config.paths.data_root.clone(),
            },
            front: None,
            gate: match config.paths.apps.people_root {
                None => Gate::Free,
                Some(_) => Gate::Closed,
            },
            era: 0,
            refused: crate::askright::Refused::default(),
        }
    }

    /// Whether people are told apart here.
    pub(crate) fn told_apart(&self) -> bool {
        self.root.is_some()
    }

    /// Whether the things in place are whole, one person's (or nobody's yet).
    pub(crate) fn whole(&self) -> bool {
        self.gate != Gate::Broken
    }

    /// Whether an app may start now.
    pub(crate) fn may_start(&self) -> bool {
        matches!(self.gate, Gate::Free | Gate::Open)
    }

    /// Which files in place a clean-up for `uid` may take: those of their user id where nobody is
    /// told apart, otherwise all of them while they are in front (`None`: they are not).
    pub(crate) fn cleaned_for(&self, uid: u32) -> Option<Owner> {
        if !self.told_apart() {
            return Some(Owner::Only(uid));
        }
        let in_front = self.front.as_ref().is_some_and(|p| p.uid == uid);
        (in_front && self.gate == Gate::Open).then_some(Owner::InPlace)
    }

    /// Whether what happens once for a person who signed in may happen for `user`: they are in
    /// front, and the settings in effect (`values` says whose) are theirs.
    fn served(&self, user: &str, values: Option<&str>) -> bool {
        let named = |p: &Person| p.name == user && values == Some(user);
        !self.told_apart() || (self.gate == Gate::Open && self.front.as_ref().is_some_and(named))
    }

    /// Whether files in place may be opened for somebody now.
    pub(crate) fn files_open(&self) -> bool {
        matches!(self.gate, Gate::Free | Gate::Open | Gate::Leaving)
    }

    /// The table of the shares of the person whose things lie in place.
    pub(crate) fn shares_file(&self, state_dir: &Path) -> PathBuf {
        match (&self.root, &self.front) {
            (Some(root), Some(front)) => root.join(front.uid.to_string()).join(SHARES_FILE),
            _ => state_dir.join(SHARES_FILE),
        }
    }

    /// The tables of the shares of everybody else who has one.
    pub(crate) fn others_shares(&self) -> Vec<PathBuf> {
        let entries = self.root.as_ref().and_then(|r| std::fs::read_dir(r).ok());
        let front = self.front.as_ref().map(|p| p.uid);
        (entries.into_iter().flatten().flatten())
            .filter(|e| {
                let uid = e.file_name().to_str().and_then(|n| n.parse::<u32>().ok());
                uid.is_some() && uid != front
            })
            .map(|e| e.path().join(SHARES_FILE))
            .filter(|file| file.is_file())
            .collect()
    }

    /// The first part of an exchange is taken back, the second is finished; what stopped it, when
    /// neither works ([`Gate::Broken`]).
    fn recover(&mut self, store: &mut Store, step: Step<'_>) -> Result<(), Trouble> {
        let Some(root) = self.root.clone() else {
            return Ok(());
        };
        let recovered = (|| {
            let state = |error: std::io::Error| Trouble::at("state", error);
            swap::private(&root).map_err(state)?;
            self.place.ensure().map_err(state)?;
            let front = match journal::read(&root).map_err(state)? {
                None => return Ok(None),
                Some(Phase::Front(front)) => return Ok(Some(front)),
                Some(Phase::Out(from, _)) => from,
                Some(Phase::In(to)) => to,
            };
            self.bring(&root, store, &front, step)?;
            Ok::<_, Trouble>(Some(front))
        })();
        let (front, gate, done) = match recovered {
            Ok(front) => (front, Gate::Closed, Ok(())),
            Err(trouble) => (None, Gate::Broken, Err(trouble)),
        };
        (self.front, self.gate) = (front, gate);
        done
    }

    /// Puts the things of `to` in place, where nothing of anybody else lies any more.
    fn bring(
        &self,
        root: &Path,
        store: &mut Store,
        to: &Person,
        step: Step<'_>,
    ) -> Result<(), Trouble> {
        let state = |error: std::io::Error| Trouble::at("state", error);
        step();
        journal::write(root, &Phase::In(to.clone())).map_err(state)?;
        swap::into(root, &self.place, to.uid, step).map_err(|e| Trouble::at("place", e))?;
        step();
        let home = swap::home(root, to.uid).map_err(state)?;
        grants::apply(&home, store).map_err(|e| Trouble::at("rights", e))?;
        step();
        journal::write(root, &Phase::Front(to.clone())).map_err(state)
    }

    /// `from` leaves its place to `to` (no app runs).
    fn exchange(
        &self,
        root: &Path,
        store: &mut Store,
        (from, to): (&Person, &Person),
        step: Step<'_>,
    ) -> Result<(), Trouble> {
        let state = |error: std::io::Error| Trouble::at("state", error);
        step();
        let home = swap::home(root, from.uid).map_err(state)?;
        grants::save(&home, store).map_err(|e| Trouble::at("rights", e))?;
        step();
        journal::write(root, &Phase::Out(from.clone(), to.clone())).map_err(state)?;
        swap::out(root, &self.place, from.uid, step).map_err(|e| Trouble::at("away", e))?;
        self.bring(root, store, to, step)
    }

    /// Everything in place becomes the things of `owner`: a device that did not tell people
    /// apart, or a new one. The shares kept until now are theirs too.
    fn adopt(&self, root: &Path, state_dir: &Path, owner: &Person) -> std::io::Result<()> {
        let home = swap::home(root, owner.uid)?;
        let before = state_dir.join(SHARES_FILE);
        if let Ok(shares) = crate::atomic::read(&before, MAX_SHARES_FILE) {
            crate::atomic::write(&home.join(SHARES_FILE), &shares, 0o600)?;
        }
        journal::write(root, &Phase::Front(owner.clone()))?;
        let _ = std::fs::remove_file(before);
        Ok(())
    }

    /// This device has no account: what lies in place may be used (not once it is somebody's).
    fn without_accounts(&mut self) -> bool {
        let nobodys = self.front.is_none() && self.gate == Gate::Closed;
        if nobodys {
            self.gate = Gate::Free;
        }
        self.gate == Gate::Free
    }

    /// Whether `call` is the person whose things lie in place already.
    fn is_front(&self, call: &PersonFront) -> bool {
        let same = |p: &Person| match call.uid {
            Some(uid) => uid == p.uid,
            None => !p.name.is_empty() && p.name == call.user,
        };
        self.gate != Gate::Broken && self.front.as_ref().is_some_and(same)
    }

    /// The person in front came (back): their apps start again.
    fn let_in(&mut self, name: &str) {
        self.gate = Gate::Open;
        let (Some(root), Some(front)) = (&self.root, &mut self.front) else {
            return;
        };
        if front.name != name {
            // the first administrator of a device from before: known by number until now
            front.name = name.to_owned();
            let _ = journal::write(root, &Phase::Front(front.clone()));
        }
    }

    /// Puts the things of `to` in place; on a device from before, what lies there is first
    /// given to `owner`.
    fn hand_over(
        &mut self,
        store: &mut Store,
        state_dir: &Path,
        (to, owner): (&Person, u32),
        step: Step<'_>,
    ) -> Result<(), Trouble> {
        let Some(root) = self.root.clone() else {
            return Ok(());
        };
        if self.gate == Gate::Broken {
            self.recover(store, step)?;
        }
        let front = match self.front.clone() {
            Some(front) => front,
            None => {
                let name = if owner == to.uid { &to.name } else { "" };
                let owner = Person {
                    uid: owner,
                    name: name.to_owned(),
                };
                step();
                let adopted = self.adopt(&root, state_dir, &owner);
                adopted.map_err(|e| Trouble::at("adopt", e))?;
                self.front = Some(owner.clone());
                owner
            }
        };
        if front.uid == to.uid {
            return Ok(());
        }
        let done = self.exchange(&root, store, (&front, to), step);
        if done.is_ok() {
            self.front = Some(to.clone());
        } else {
            // take it back now; what cannot be taken back stays closed to everybody
            let _ = self.recover(store, step);
        }
        done
    }
}

impl Launcher {
    /// `call.user` signed in (`launcher.person_front`): their files and app data are put in
    /// place, then apps start again. Every other person's apps are ended before.
    pub fn person_front(&self, call: &PersonFront) -> PersonOutcome {
        self.person_front_at(call, &mut || {})
    }

    /// Whether the autostart apps and the daily clean-up of `user` are due now, while the
    /// settings in effect are those of `values`.
    pub(crate) fn serves(&self, user: &str, values: Option<&str>) -> bool {
        lock(&self.core).people.served(user, values)
    }

    /// [`Self::person_front`]; `step` is called before every change on the disk.
    #[doc(hidden)]
    pub fn person_front_at(&self, call: &PersonFront, step: Step<'_>) -> PersonOutcome {
        let _turn = lock(&self.turns.turn);
        let brought = self.bring_in_front(call, step);
        let (level, outcome) = match &brought {
            Ok(outcome) => (Level::Info, *outcome),
            Err(_) => (Level::Error, PersonOutcome::Failed),
        };
        let mut record = Record::new(level, "launcher.person_front")
            .count("uid", u64::from(call.uid.unwrap_or(0)))
            .word("outcome", word(outcome));
        if let Err(trouble) = brought {
            // whether the things of the person before lie in place again
            let taken_back = lock(&self.core).people.whole();
            record = trouble.tell(record).flag("taken_back", taken_back);
        }
        self.logger.emit(record);
        outcome
    }

    /// The session service says that this device has no account (`launcher.person_none`):
    /// nobody could sign in, so apps start without – until the first person does.
    pub fn person_none(&self) -> PersonOutcome {
        let _turn = lock(&self.turns.turn);
        let outcome = if lock(&self.core).people.without_accounts() {
            PersonOutcome::Done
        } else {
            PersonOutcome::Unknown
        };
        let record = Record::new(Level::Info, "launcher.person_none");
        self.logger.emit(record.word("outcome", word(outcome)));
        outcome
    }

    /// `Err`: the things of `call.user` could not be put in place ([`PersonOutcome::Failed`]).
    fn bring_in_front(&self, call: &PersonFront, step: Step<'_>) -> Result<PersonOutcome, Trouble> {
        {
            let mut core = lock(&self.core);
            if core.people.root.is_none() {
                return Ok(PersonOutcome::Done);
            }
            if !journal::is_account(&call.user) {
                return Ok(PersonOutcome::Unknown);
            }
            if core.people.is_front(call) {
                core.people.let_in(&call.user);
                return Ok(PersonOutcome::Done);
            }
        }
        let person = |uid: u32| uid > 0 && !lock(&self.core).config.uids.contains(uid);
        let Some(uid) = call.uid.filter(|uid| person(*uid)) else {
            return Ok(PersonOutcome::Unknown);
        };
        let owner = call.owner.filter(|uid| person(*uid));
        if owner.is_none() && lock(&self.core).people.front.is_none() {
            // whose the things are that lie there is not known: nobody gets them
            return Ok(PersonOutcome::Unknown);
        }
        if self.person_leaves().left > 0 {
            return Ok(PersonOutcome::AppsRun);
        }
        let to = Person {
            uid,
            name: call.user.clone(),
        };
        // nobody opens a file in place through the launcher while the names change
        let _files = self.turns.exchange();
        let mut guard = lock(&self.core);
        let core = &mut *guard;
        let state_dir = core.config.paths.state_dir.clone();
        let done = core.people.hand_over(
            &mut core.store,
            &state_dir,
            (&to, owner.unwrap_or(uid)),
            step,
        );
        self.person_changed(core);
        done?;
        core.people.let_in(&call.user);
        Ok(PersonOutcome::Done)
    }
}

pub(crate) fn word(outcome: PersonOutcome) -> &'static str {
    match outcome {
        PersonOutcome::Done => "done",
        PersonOutcome::AppsRun => "apps_run",
        PersonOutcome::Unknown => "unknown",
        PersonOutcome::Failed => "failed",
        PersonOutcome::InFront => "in_front",
    }
}

#[cfg(test)]
#[path = "crash_tests.rs"]
mod crash_tests;
