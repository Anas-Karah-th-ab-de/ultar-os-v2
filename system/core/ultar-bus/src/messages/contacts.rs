//! Contract of the contacts service: the contacts of the person in front.
//!
//! The store belongs to the signed-in person who is in front (`session.state`); with
//! nobody in front the list is empty and nothing can be added. One contact is one name
//! and one number (a person with two numbers is two contacts). Names and numbers are data
//! written by a person, not interface text – and personal data: the bus policy names
//! every identity that may read them (the phone app; `ultar-foreign`, which hands a page
//! only to an Android app the person allowed, `docs/archiv/integration/ultar-contactsd.md`).

use crate::message::{Call, Message, Topic};
use serde::{Deserialize, Serialize};

/// Name of the service on the bus.
pub const SERVICE: &str = "contacts";
/// Most contacts one person keeps.
pub const MAX_CONTACTS: usize = 2000;
/// Longest name in bytes of UTF-8.
pub const MAX_NAME: usize = 96;
/// Longest number in bytes.
pub const MAX_NUMBER: usize = 32;
/// Most contacts one answer to [`List`] carries.
pub const MAX_PAGE: usize = 250;

/// Whether `name` can be stored: 1..=[`MAX_NAME`] bytes, not only spaces, no spaces at
/// its ends and no control characters.
pub fn name_ok(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME
        && name.trim() == name
        && !name.chars().any(char::is_control)
}

/// Whether `number` can be stored: 1..=[`MAX_NUMBER`] bytes of digits, `+`, `*`, `#`,
/// `-`, spaces and the letters of the Ultar prefix (`UOS-`), with at least one digit and
/// no space at its ends – what the call service takes as a number.
pub fn number_ok(number: &str) -> bool {
    let ok_char = |c: char| c.is_ascii_digit() || "+*#- ".contains(c) || "UOS".contains(c);
    !number.is_empty()
        && number.len() <= MAX_NUMBER
        && number.trim() == number
        && number.chars().all(ok_char)
        && number.chars().any(|c| c.is_ascii_digit())
}

/// One contact.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Contact {
    /// Id (never reused for another contact of the same person).
    pub id: u64,
    /// Name as the person wrote it ([`name_ok`]).
    pub name: String,
    /// Number ([`number_ok`]).
    pub number: String,
}

/// Whether a list is the person's.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Status {
    /// The contacts of the person in front.
    Ready,
    /// Nobody is in front: nothing is listed.
    #[default]
    NoUser,
    /// The person's store is damaged or unreadable: nothing is listed, nothing is
    /// overwritten.
    Unavailable,
}

/// `contacts.list` – the contacts from `offset` on, by name (at most [`MAX_PAGE`]).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct List {
    /// Position of the first contact wanted.
    pub offset: u32,
}

/// Answer to [`List`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct ListReply {
    /// Whose list this is.
    pub status: Status,
    /// The contacts of this page.
    pub contacts: Vec<Contact>,
    /// Where the next page starts (`None`: this was the last one).
    pub next: Option<u32>,
    /// How many contacts the person keeps.
    pub total: u32,
}

/// `contacts.get` – one contact.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Get {
    /// Id of the contact.
    pub id: u64,
}

/// Answer to [`Get`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct GetReply {
    /// The contact (`None`: no such contact of the person in front).
    pub contact: Option<Contact>,
}

/// `contacts.add` – a new contact.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Add {
    /// Name ([`name_ok`]).
    pub name: String,
    /// Number ([`number_ok`]).
    pub number: String,
}

/// `contacts.update` – replaces name and number of a contact.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Update {
    /// Id of the contact.
    pub id: u64,
    /// New name ([`name_ok`]).
    pub name: String,
    /// New number ([`number_ok`]).
    pub number: String,
}

/// `contacts.remove` – removes a contact.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Remove {
    /// Id of the contact.
    pub id: u64,
}

/// How [`Add`], [`Update`] or [`Remove`] went.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum ContactsOutcome {
    /// Done and on disk; the id of the contact.
    Done(u64),
    /// The name or the number cannot be stored.
    Invalid,
    /// No such contact.
    Unknown,
    /// Nobody is in front.
    NoUser,
    /// The person keeps [`MAX_CONTACTS`] contacts already.
    Full,
    /// The person's store is damaged or could not be written; nothing changed.
    Unavailable,
}

/// Answer to [`Add`], [`Update`] and [`Remove`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct ContactsReply {
    /// The result.
    pub outcome: ContactsOutcome,
}

/// `contacts.changed` – the contacts of the person in front changed (or the person did).
/// It carries nothing: whoever may read asks again.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Changed {}

macro_rules! version_one {
    ($($t:ty),*) => { $( impl Message for $t { const VERSION: u16 = 1; } )* };
}
version_one!(
    Contact,
    List,
    ListReply,
    Get,
    GetReply,
    Add,
    Update,
    Remove,
    ContactsReply,
    Changed
);

macro_rules! call {
    ($t:ty, $m:literal, $r:ty) => {
        impl Call for $t {
            const SERVICE: &'static str = SERVICE;
            const METHOD: &'static str = $m;
            type Reply = $r;
        }
    };
}
call!(List, "list", ListReply);
call!(Get, "get", GetReply);
call!(Add, "add", ContactsReply);
call!(Update, "update", ContactsReply);
call!(Remove, "remove", ContactsReply);

impl Topic for Changed {
    const TOPIC: &'static str = "contacts.changed";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn messages_round_trip() {
        let contact = Contact {
            id: 7,
            name: "منى الحلبي".into(),
            number: "+963 944 000 111".into(),
        };
        let reply = ListReply {
            status: Status::Ready,
            contacts: vec![contact.clone()],
            next: Some(250),
            total: 251,
        };
        assert_eq!(
            decode::<ListReply>(&encode(&reply).unwrap()).unwrap(),
            reply
        );
        let update = Update {
            id: 7,
            name: contact.name.clone(),
            number: "UOS-1234-5678".into(),
        };
        assert_eq!(decode::<Update>(&encode(&update).unwrap()).unwrap(), update);
        let got = GetReply {
            contact: Some(contact),
        };
        assert_eq!(decode::<GetReply>(&encode(&got).unwrap()).unwrap(), got);
        for outcome in [
            ContactsOutcome::Done(7),
            ContactsOutcome::Invalid,
            ContactsOutcome::Unknown,
            ContactsOutcome::NoUser,
            ContactsOutcome::Full,
            ContactsOutcome::Unavailable,
        ] {
            let r = ContactsReply { outcome };
            assert_eq!(decode::<ContactsReply>(&encode(&r).unwrap()).unwrap(), r);
        }
    }

    #[test]
    fn a_full_page_fits_a_frame() {
        let contacts = (0..MAX_PAGE as u64)
            .map(|id| Contact {
                id,
                name: "ن".repeat(MAX_NAME / 2),
                number: "9".repeat(MAX_NUMBER),
            })
            .collect();
        let reply = ListReply {
            status: Status::Ready,
            contacts,
            next: None,
            total: MAX_PAGE as u32,
        };
        let bytes = encode(&reply).unwrap();
        assert!(bytes.len() < (crate::wire::DEFAULT_MAX_FRAME / 4) as usize);
    }

    #[test]
    fn names_and_numbers_are_checked() {
        for good in ["Mona", "منى الحلبي", "a", &"x".repeat(MAX_NAME)] {
            assert!(name_ok(good), "{good}");
        }
        for bad in [
            "",
            " ",
            " Mona",
            "Mona ",
            "a\nb",
            "a\u{7}",
            &"x".repeat(MAX_NAME + 1),
        ] {
            assert!(!name_ok(bad), "{bad:?}");
        }
        for good in [
            "112",
            "+963 944 000 111",
            "UOS-1234-5678",
            "*100#",
            "0944-000111",
        ] {
            assert!(number_ok(good), "{good}");
        }
        let long = "1".repeat(MAX_NUMBER + 1);
        for bad in [
            "",
            "+",
            "abc",
            "12a",
            " 12",
            "12 ",
            "١٢٣",
            "12\n",
            "*#",
            long.as_str(),
        ] {
            assert!(!number_ok(bad), "{bad:?}");
        }
    }
}
