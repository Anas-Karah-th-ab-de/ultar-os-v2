//! One thing at a time (`docs/archiv/architecture/adr-personen.md`): somebody comes in front, or the
//! person in front leaves. Whoever asks meanwhile waits: a sign-in while the apps of the person
//! before still save starts after their end, never beside it.
//!
//! * Somebody comes: the account exists, the parental window is open, and the launcher has put
//!   the person's files and app data in place (`launcher.person_front`). Only then
//!   `session.state` names them. While somebody's session is in front, nobody else comes
//!   ([`SessionOutcome::Occupied`]); the person themselves just comes back.
//! * Nobody is in front: no app starts, whoever asks the launcher. Only of a device without any
//!   account it is told (`launcher.person_none`): there nobody could sign in.
//! * Somebody leaves: the screen is locked first, then the launcher ends the apps
//!   (`launcher.person_end`, every app gets its time to save), then `session.state` names nobody.

use crate::accounts::Accounts;
use crate::parental::{self, Due};
use crate::service::{lock, reply, SessionService, WAIT};
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use ultar_bus::messages::account_local::ListUsers;
use ultar_bus::messages::auth::Users as AuthUsers;
use ultar_bus::messages::launcher::{
    PersonEnd, PersonFront, PersonNone, PersonOutcome, PERSON_CALL_SECONDS,
};
use ultar_bus::messages::session::SessionOutcome;
use ultar_bus::{BusError, Call, Client, ErrorCode, IncomingRequest};
use ultar_service::log::{Level, Record};
use ultar_svckit::serve::Done;
use ultar_svckit::Bus;

/// Longest wait for the launcher: it waits for apps that save.
const LAUNCHER_WAIT: Duration = Duration::from_secs(PERSON_CALL_SECONDS);
/// How long a service that is not on the bus yet is waited for (start of the system, a crash).
const STARTS: Duration = Duration::from_secs(10);
/// Pause between two tries.
const RETRY: Duration = Duration::from_millis(300);
/// Most callers that wait for their turn.
const MAX_WAITING: usize = 8;

/// What is asked for.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum What {
    /// The sign-in screen checked this person's password.
    Come(String),
    /// The person in front signs out.
    Leave,
    /// The person in front leaves for this one (empty: whoever signs in next).
    Switch(String),
    /// This person's session ends without them: the parental window, a removed account.
    End(String),
    /// The launcher does not know who is in front (it started again), or it was said that this
    /// device has no account.
    Again,
}

/// What happens now and what waits, each with the request that waits for its answer.
#[derive(Default)]
pub(crate) struct Turns {
    now: Option<(What, Option<IncomingRequest>)>,
    next: VecDeque<(What, Option<IncomingRequest>)>,
}

impl Turns {
    /// Whether `what` happens or waits already.
    fn has(&self, what: &What) -> bool {
        self.now.iter().chain(&self.next).any(|(w, _)| w == what)
    }
}

/// Calls again while the service is not on the bus yet, for [`STARTS`] at most.
fn call_when_there<C: Call>(client: &Client, call: &C, wait: Duration) -> Option<C::Reply> {
    let until = Instant::now() + STARTS;
    loop {
        match client.call(call, wait) {
            Ok(reply) => return Some(reply),
            Err(BusError::Remote(ErrorCode::UnknownService)) if Instant::now() < until => {
                std::thread::sleep(RETRY);
            }
            Err(_) => return None,
        }
    }
}

/// Has the launcher put the person's files in place.
fn put_in_place(client: &Client, front: &PersonFront) -> SessionOutcome {
    match call_when_there(client, front, LAUNCHER_WAIT).map(|reply| reply.outcome) {
        Some(PersonOutcome::Done) => SessionOutcome::Done,
        Some(PersonOutcome::Unknown) => SessionOutcome::Unavailable,
        // without the launcher nobody knows whose files lie there: nobody comes in
        _ => SessionOutcome::Files,
    }
}

/// Asks the account service who `user` is (its list was not said yet, or is older than `user`).
fn who(client: &Client, user: &str) -> Option<PersonFront> {
    let users = call_when_there(client, &ListUsers {}, WAIT)?.outcome.ok()?;
    Accounts::of(&users).front(user)
}

/// (Name, administrator) of every account the credential store has.
fn credentials(client: &Client) -> Option<Vec<(String, bool)>> {
    let users = client.call(&AuthUsers {}, WAIT).ok()?.users;
    Some(users.into_iter().map(|u| (u.name, u.admin)).collect())
}

/// Somebody signed in: checks the account and puts the files in place. `front`: who it is, as
/// far as the account service said it (`None`: it is asked); `back`: the session is theirs.
fn come(
    client: &Client,
    (user, back): (&str, bool),
    shut: bool,
    front: Option<PersonFront>,
) -> SessionOutcome {
    let Some(known) = credentials(client) else {
        return SessionOutcome::Unavailable;
    };
    match known.iter().find(|(name, _)| name == user) {
        None => return SessionOutcome::Unknown,
        // users.parental: a standard user signs in only in the window (the lock screen refuses
        // too; this is the second check)
        Some((_, false)) if shut => return SessionOutcome::Refused,
        Some(_) if back => return SessionOutcome::Done,
        Some(_) => {}
    }
    match front.or_else(|| who(client, user)) {
        Some(front) => put_in_place(client, &front),
        None => SessionOutcome::Unavailable,
    }
}

/// The person in front leaves; `to`: for whom (`Some("")`: anybody). How many apps did not end.
fn leave(client: &Client, to: Option<&str>, active: bool) -> (SessionOutcome, u32) {
    if let Some(user) = to.filter(|user| !user.is_empty()) {
        match credentials(client) {
            None => return (SessionOutcome::Unavailable, 0),
            Some(known) if !known.iter().any(|(name, _)| name == user) => {
                return (SessionOutcome::Unknown, 0);
            }
            Some(_) => {}
        }
    }
    // the sign-in screen must cover the desktop before anything ends
    if !lock(client) {
        return (SessionOutcome::Unavailable, 0);
    }
    if !active {
        return (SessionOutcome::Done, 0);
    }
    // (no launcher: its cells ended with it, and it lets nobody in before it is asked again)
    let ended = client.call(&PersonEnd {}, LAUNCHER_WAIT);
    (SessionOutcome::Done, ended.map_or(0, |ended| ended.left))
}

impl SessionService {
    /// `what` happens as soon as what was asked before is done.
    pub(crate) fn turn(
        &mut self,
        what: What,
        request: Option<IncomingRequest>,
        bus: &Bus<'_, Self>,
    ) {
        if request.is_none() && self.turns.has(&what) {
            return;
        }
        if self.turns.next.len() >= MAX_WAITING {
            bus.log(Record::new(Level::Warn, "sessiond.busy"));
            return answer(request, SessionOutcome::Unavailable);
        }
        self.turns.next.push_back((what, request));
        self.next_turn(bus);
    }

    fn next_turn(&mut self, bus: &Bus<'_, Self>) {
        while self.turns.now.is_none() {
            let Some((what, request)) = self.turns.next.pop_front() else {
                return;
            };
            match self.begin(&what, bus) {
                Some(outcome) => answer(request, outcome),
                None => self.turns.now = Some((what, request)),
            }
        }
    }

    /// Begins `what` on a helper thread; `Some`: it is answered already.
    fn begin(&mut self, what: &What, bus: &Bus<'_, Self>) -> Option<SessionOutcome> {
        let active = self.sessions.active().map(str::to_owned);
        let started = match what {
            What::Come(user) => match &active {
                Some(front) if front != user => return Some(SessionOutcome::Occupied),
                front => self.begin_come(user, front.is_some(), bus),
            },
            What::Leave if active.is_none() => return Some(SessionOutcome::Invalid),
            What::End(user) if active.as_ref() != Some(user) => return Some(SessionOutcome::Done),
            What::Leave | What::End(_) => Self::begin_leave(None, true, bus),
            What::Switch(to) => Self::begin_leave(Some(to.clone()), active.is_some(), bus),
            What::Again => match active {
                Some(user) => self.begin_again(&user, bus),
                None if self.accounts.is_none() => Self::begin_without_accounts(bus),
                None => return Some(SessionOutcome::Done),
            },
        };
        if !started {
            bus.log(Record::new(Level::Warn, "sessiond.busy"));
        }
        (!started).then_some(SessionOutcome::Unavailable)
    }

    fn begin_come(&self, user: &str, back: bool, bus: &Bus<'_, Self>) -> bool {
        let (user, front) = (user.to_owned(), self.accounts.front(user));
        let shut = self.parental.due(parental::minute_now()) == Due::End;
        bus.later(move |client| {
            let outcome = come(client, (&user, back), shut, front);
            let done: Done<Self> = Box::new(move |s: &mut Self, bus: &Bus<'_, Self>| {
                if outcome == SessionOutcome::Done && !back {
                    s.came(&user, bus);
                }
                s.end_turn(outcome, bus);
            });
            done
        })
    }

    fn begin_leave(to: Option<String>, active: bool, bus: &Bus<'_, Self>) -> bool {
        bus.later(move |client| {
            let (outcome, left) = leave(client, to.as_deref(), active);
            let done: Done<Self> = Box::new(move |s: &mut Self, bus: &Bus<'_, Self>| {
                if left > 0 {
                    let record = Record::new(Level::Error, "sessiond.apps_not_ended");
                    bus.log(record.count("apps", u64::from(left)));
                }
                if outcome == SessionOutcome::Done && active {
                    s.sessions.sign_out();
                    s.changed(bus);
                    bus.log(Record::new(Level::Info, "sessiond.signed_out"));
                }
                s.end_turn(outcome, bus);
            });
            done
        })
    }

    /// The launcher does not know who is in front any more: it is told again. Their apps ended
    /// with it; when it cannot put their files in place no app starts (fail closed).
    fn begin_again(&self, user: &str, bus: &Bus<'_, Self>) -> bool {
        let (user, front) = (user.to_owned(), self.accounts.front(user));
        bus.later(move |client| {
            // (without the account service by name: only whose files are in place already)
            let front = front.or_else(|| who(client, &user)).unwrap_or(PersonFront {
                user,
                ..PersonFront::default()
            });
            let outcome = put_in_place(client, &front);
            let done: Done<Self> = Box::new(move |s: &mut Self, bus: &Bus<'_, Self>| {
                if outcome != SessionOutcome::Done {
                    bus.log(Record::new(Level::Error, "sessiond.files_not_in_place"));
                }
                s.end_turn(outcome, bus);
            });
            done
        })
    }

    /// Nobody has an account here, as the account service said: when the credential store has
    /// none either, the launcher starts apps without a person.
    fn begin_without_accounts(bus: &Bus<'_, Self>) -> bool {
        bus.later(move |client| {
            let none = credentials(client).is_some_and(|known| known.is_empty());
            let told = none.then(|| call_when_there(client, &PersonNone {}, WAIT));
            let done = told
                .flatten()
                .is_some_and(|r| r.outcome == PersonOutcome::Done);
            let outcome = if done {
                SessionOutcome::Done
            } else {
                SessionOutcome::Unavailable
            };
            let done: Done<Self> =
                Box::new(move |s: &mut Self, bus: &Bus<'_, Self>| s.end_turn(outcome, bus));
            done
        })
    }

    fn came(&mut self, user: &str, bus: &Bus<'_, Self>) {
        self.warned.retain(|warned| warned != user);
        if self.sessions.sign_in(user).is_ok() {
            self.changed(bus);
            bus.log(Record::new(Level::Info, "sessiond.signed_in"));
        }
        // (removed while their files were put in place)
        self.end_removed(bus);
    }

    fn end_turn(&mut self, outcome: SessionOutcome, bus: &Bus<'_, Self>) {
        if let Some((_, request)) = self.turns.now.take() {
            answer(request, outcome);
        }
        self.next_turn(bus);
    }

    /// Ends the session of a person whose account was removed.
    pub(crate) fn end_removed(&mut self, bus: &Bus<'_, Self>) {
        let gone = |user: &&str| self.accounts.is_removed(user);
        if let Some(user) = self.sessions.active().filter(gone).map(str::to_owned) {
            self.turn(What::End(user), None, bus);
        }
    }
}

fn answer(request: Option<IncomingRequest>, outcome: SessionOutcome) {
    if let Some(request) = request {
        reply(request, outcome);
    }
}
