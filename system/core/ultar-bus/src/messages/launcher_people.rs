//! Whose files and app data are in place (part of the launcher's contract, see
//! [`super::launcher`]; `docs/archiv/architecture/adr-personen.md`, OFFEN-PLAN 1.6).
//!
//! One person at a time: the person's file areas and the data of their apps lie where every
//! service looks for them; those of the others are put away where only the launcher reaches
//! them. The session service says who comes ([`PersonFront`]) and that the person in front
//! leaves ([`PersonEnd`]); it tells the rest of the system about a new person only after the
//! launcher answered [`PersonOutcome::Done`]. The account service has the files of a removed
//! account deleted or handed on ([`PersonRemove`]).
//!
//! Apps belong to somebody's session: while nobody is signed in none starts, whoever asks
//! ([`ERROR_NOBODY`]) – except on a device without any account, where nobody could sign in
//! ([`PersonNone`]).
//!
//! Besides the call itself the launcher asks for a pseudo method: [`SESSION_METHOD`] for what
//! the session service says, [`PEOPLE_METHOD`] for [`PersonRemove`] – one policy line that names
//! a call by mistake does not make its caller the one who says whose files are shown.

use super::account_local::RemoveData;
use super::launcher::SERVICE;
use crate::message::{Call, Message, Topic};
use serde::{Deserialize, Serialize};

/// Pseudo method of the session service: `person_front`, `person_end`, `person_none`.
pub const SESSION_METHOD: &str = "session";
/// Pseudo method of the account service: `person_remove`.
pub const PEOPLE_METHOD: &str = "people";
/// Error code: nobody is signed in, so no app starts (its files and data would be those of
/// the person who used the device last).
pub const ERROR_NOBODY: u32 = 17;
/// How long a caller waits for [`PersonEnd`] and [`PersonFront`]: every app has its time to
/// save – a minute, while it brings a file back to the person –, then the time until its cell is
/// ended by force.
pub const PERSON_CALL_SECONDS: u64 = 90;

/// `launcher.person_front` – `user` signed in: their files and app data are put in place (those
/// of the person before are put away first), then apps start again. The apps of the person
/// before have ended before that ([`PersonEnd`]); any that still runs is ended here.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct PersonFront {
    /// Account name.
    pub user: String,
    /// The person's kernel user id, never given to another account; `None`: the account
    /// service has not said it – then only the person whose files are in place already comes in.
    pub uid: Option<u32>,
    /// The first administrator's user id: who owns what lies there on a device that did not
    /// tell people apart before.
    pub owner: Option<u32>,
}

/// How a call about a person went.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum PersonOutcome {
    /// Done: the person's files are in place (removed or handed on, for [`PersonRemove`]).
    Done,
    /// An app of the person before did not end: nothing was exchanged.
    AppsRun,
    /// The account service has not said who this is, and it is not the person whose files are
    /// in place.
    Unknown,
    /// The files could not be exchanged or removed (the disk refused); nobody's apps start.
    Failed,
    /// The person is signed in: their account cannot be removed.
    InFront,
}

/// Answer to [`PersonFront`] and [`PersonRemove`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct PersonReply {
    /// The result.
    pub outcome: PersonOutcome,
}

/// `launcher.person_end` – the person in front leaves (signing out, switching users): every
/// app is asked to end, gets its usual time to save and is ended by force after it; from now
/// on no app starts until the next [`PersonFront`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PersonEnd {}

/// Answer to [`PersonEnd`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PersonEnded {
    /// How many programs of apps ended.
    pub ended: u32,
    /// How many did not (their cells are watched; nobody else's files come while they run).
    pub left: u32,
}

/// `launcher.person_none` – this device has no account at all (a phone set up without one):
/// nobody can sign in, so apps start without. Refused ([`PersonOutcome::Unknown`]) once somebody
/// signed in here; the first person who does gets what lies there ([`PersonFront::owner`]).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PersonNone {}

/// `launcher.person_remove` – an account was removed: its app data goes, its files are deleted
/// or handed on to `heir`, below their documents in a folder named after the person.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct PersonRemove {
    /// The removed account's user id.
    pub uid: u32,
    /// The person's shown name (the folder's name for [`RemoveData::Keep`]).
    pub name: String,
    /// What happens to the files.
    pub data: RemoveData,
    /// The administrator who gets the files ([`RemoveData::Keep`]).
    pub heir: Option<u32>,
}

/// `launcher.person_wanted` – the launcher came (back) on the bus and does not know whether the
/// person whose files are in place is in front: while somebody's session runs, the session
/// service says it again ([`PersonFront`]); until then no app starts.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PersonWanted {}

impl Topic for PersonWanted {
    const TOPIC: &'static str = "launcher.person_wanted";
}

macro_rules! people {
    ($($t:ty),*; $($c:ty => $m:literal, $r:ty);*) => {
        $(impl Message for $t { const VERSION: u16 = 1; })*
        $(impl Call for $c {
            const SERVICE: &'static str = SERVICE;
            const METHOD: &'static str = $m;
            type Reply = $r;
        })*
    };
}
people!(
    PersonFront, PersonReply, PersonEnd, PersonEnded, PersonNone, PersonRemove, PersonWanted;
    PersonFront => "person_front", PersonReply;
    PersonEnd => "person_end", PersonEnded;
    PersonNone => "person_none", PersonReply;
    PersonRemove => "person_remove", PersonReply
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn the_calls_round_trip_and_name_their_methods() {
        let front = PersonFront {
            user: "leila".into(),
            uid: Some(1002),
            owner: Some(1000),
        };
        let back: PersonFront = decode(&encode(&front).unwrap()).unwrap();
        assert_eq!(back, front);
        let remove = PersonRemove {
            uid: 1002,
            name: "ليلى".into(),
            data: RemoveData::Keep,
            heir: Some(1000),
        };
        let back: PersonRemove = decode(&encode(&remove).unwrap()).unwrap();
        assert_eq!(back, remove);
        let ended = PersonEnded { ended: 3, left: 0 };
        assert_eq!(
            decode::<PersonEnded>(&encode(&ended).unwrap()).unwrap(),
            ended
        );
        assert_eq!(
            [
                <PersonFront as Call>::METHOD,
                <PersonEnd as Call>::METHOD,
                <PersonNone as Call>::METHOD,
                <PersonRemove as Call>::METHOD
            ],
            ["person_front", "person_end", "person_none", "person_remove"]
        );
    }

    #[test]
    fn the_error_code_is_its_own() {
        use crate::messages::launcher as l;
        let others = [
            l::ERROR_DECLINED,
            l::ERROR_NO_SPACE,
            l::ERROR_PROTECTED,
            l::ERROR_BUSY,
        ];
        assert!(!others.contains(&ERROR_NOBODY));
    }
}
