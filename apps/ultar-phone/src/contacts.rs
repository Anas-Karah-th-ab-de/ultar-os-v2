//! The person's contacts in the phone: the connection to the contacts service
//! ([`ContactsPort`], over the bus in production: [`BusContacts`]), what the phone knows
//! of them ([`Book`]) and the rules of the form a contact is written in ([`Draft`]).
//!
//! The contacts service owns the contacts (`ultar_bus::messages::contacts`,
//! `docs/archiv/integration/ultar-contactsd.md`); the phone lists them, looks names up by number
//! and sends every change there. Nothing is kept by the phone itself.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

use crate::model::ascii_digit;
use std::time::Duration;
use ultar_bus::messages::contacts::{
    name_ok, number_ok, Add, Contact, ContactsOutcome, List, Remove, Status, Update, MAX_CONTACTS,
    MAX_NAME, MAX_NUMBER, MAX_PAGE,
};
use ultar_bus::Client;

/// Most contacts the list shows at once (the rest is found with the search field): a row
/// is several nodes of the tree, and the tree is bounded.
pub const MAX_ROWS: usize = 200;

/// Why the contacts could not be read or changed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ContactsError {
    /// The contacts service could not be reached.
    Unreachable,
    /// Nobody is signed in in front of the device.
    NoUser,
    /// The person's store is damaged or could not be written.
    Unavailable,
    /// The name or the number cannot be stored.
    Invalid,
    /// The person keeps as many contacts as fit.
    Full,
    /// The contact is no longer there.
    Gone,
}

impl ContactsError {
    /// Key of the text that tells the person.
    pub fn key(self) -> &'static str {
        match self {
            ContactsError::Unreachable => "phone.contacts.error.service",
            ContactsError::NoUser => "phone.contacts.error.no_user",
            ContactsError::Unavailable => "phone.contacts.error.store",
            ContactsError::Invalid => "phone.contacts.error.invalid",
            ContactsError::Full => "phone.contacts.error.full",
            ContactsError::Gone => "phone.contacts.error.gone",
        }
    }
}

/// Connection to the contacts service.
pub trait ContactsPort {
    /// Every contact of the person in front, by name.
    fn list(&mut self) -> Result<Vec<Contact>, ContactsError>;
    /// Stores a new contact (`id` `None`) or replaces name and number of the contact `id`;
    /// the contact's id.
    fn save(&mut self, id: Option<u64>, name: &str, number: &str) -> Result<u64, ContactsError>;
    /// Removes the contact `id`.
    fn remove(&mut self, id: u64) -> Result<(), ContactsError>;
}

/// No contacts service (no bus yet, or none on this system): every request says so.
pub struct NoContacts;

impl ContactsPort for NoContacts {
    fn list(&mut self) -> Result<Vec<Contact>, ContactsError> {
        Err(ContactsError::Unreachable)
    }
    fn save(&mut self, _: Option<u64>, _: &str, _: &str) -> Result<u64, ContactsError> {
        Err(ContactsError::Unreachable)
    }
    fn remove(&mut self, _: u64) -> Result<(), ContactsError> {
        Err(ContactsError::Unreachable)
    }
}

/// The contacts service over the bus.
pub struct BusContacts {
    bus: Client,
    timeout: Duration,
}

fn done(outcome: ContactsOutcome) -> Result<u64, ContactsError> {
    match outcome {
        ContactsOutcome::Done(id) => Ok(id),
        ContactsOutcome::Invalid => Err(ContactsError::Invalid),
        ContactsOutcome::Unknown => Err(ContactsError::Gone),
        ContactsOutcome::NoUser => Err(ContactsError::NoUser),
        ContactsOutcome::Full => Err(ContactsError::Full),
        ContactsOutcome::Unavailable => Err(ContactsError::Unavailable),
    }
}

/// Reads every page with `page` (the call `contacts.list` at an offset). A page that does
/// not move on, or more pages than a full store has, ends the reading with what a damaged
/// answer deserves: nothing.
pub fn read_all(
    mut page: impl FnMut(u32) -> Option<ultar_bus::messages::contacts::ListReply>,
) -> Result<Vec<Contact>, ContactsError> {
    let (mut all, mut offset) = (Vec::new(), 0u32);
    for _ in 0..=MAX_CONTACTS / MAX_PAGE {
        let reply = page(offset).ok_or(ContactsError::Unreachable)?;
        match reply.status {
            Status::Ready => {}
            Status::NoUser => return Err(ContactsError::NoUser),
            Status::Unavailable => return Err(ContactsError::Unavailable),
        }
        all.extend(reply.contacts);
        match reply.next {
            None => return Ok(all),
            Some(next) if next > offset && all.len() <= MAX_CONTACTS => offset = next,
            Some(_) => break,
        }
    }
    Err(ContactsError::Unavailable)
}

impl BusContacts {
    /// A port over `bus`; every request waits at most `timeout`.
    pub fn new(bus: Client, timeout: Duration) -> BusContacts {
        BusContacts { bus, timeout }
    }
}

impl ContactsPort for BusContacts {
    fn list(&mut self) -> Result<Vec<Contact>, ContactsError> {
        read_all(|offset| self.bus.call(&List { offset }, self.timeout).ok())
    }

    fn save(&mut self, id: Option<u64>, name: &str, number: &str) -> Result<u64, ContactsError> {
        let (name, number) = (name.to_owned(), number.to_owned());
        let reply = match id {
            None => self.bus.call(&Add { name, number }, self.timeout),
            Some(id) => self.bus.call(&Update { id, name, number }, self.timeout),
        };
        done(reply.map_err(|_| ContactsError::Unreachable)?.outcome)
    }

    fn remove(&mut self, id: u64) -> Result<(), ContactsError> {
        let reply = self.bus.call(&Remove { id }, self.timeout);
        done(reply.map_err(|_| ContactsError::Unreachable)?.outcome).map(|_| ())
    }
}

/// A number as it is compared: without spaces and dashes.
pub fn plain(number: &str) -> String {
    number.chars().filter(|c| !matches!(c, ' ' | '-')).collect()
}

/// Whether two numbers are the same (compared without spaces and dashes).
pub fn same_number(a: &str, b: &str) -> bool {
    plain(a) == plain(b)
}

/// What the phone knows of the person's contacts.
#[derive(Clone, Debug, Default)]
pub struct Book {
    /// The contacts, by name (the service's order).
    pub list: Vec<Contact>,
    /// Why the list is not the person's contacts (`None`: it is).
    pub problem: Option<ContactsError>,
    /// What the search field holds.
    pub search: String,
    /// The contact whose card shows (`phone.contacts.open`; `None`: none chosen).
    pub open: Option<u64>,
}

impl Book {
    /// The chosen contact, while it is still in the list.
    pub fn opened(&self) -> Option<&Contact> {
        self.open.and_then(|id| self.get(id))
    }

    /// The contact with the id `id`.
    pub fn get(&self, id: u64) -> Option<&Contact> {
        self.list.iter().find(|c| c.id == id)
    }

    /// The name the person gave `number` (compared without spaces and dashes).
    pub fn name_of(&self, number: &str) -> Option<&str> {
        let wanted = plain(number);
        self.list
            .iter()
            .find(|c| plain(&c.number) == wanted)
            .map(|c| c.name.as_str())
    }

    /// The contacts the search leaves: the name contains the words typed (without regard
    /// to case) or the number contains the digits typed.
    pub fn found(&self) -> Vec<&Contact> {
        let text = self.search.trim().to_lowercase();
        let digits = plain(
            &text
                .chars()
                .map(|c| ascii_digit(c).unwrap_or(c))
                .collect::<String>(),
        );
        self.list
            .iter()
            .filter(|c| {
                text.is_empty()
                    || c.name.to_lowercase().contains(&text)
                    || plain(&c.number).to_lowercase().contains(&digits)
            })
            .collect()
    }
}

/// The form a contact is written in.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Draft {
    /// The contact that is changed (`None`: a new one).
    pub id: Option<u64>,
    /// Name as typed.
    pub name: String,
    /// Number as typed.
    pub number: String,
}

impl Draft {
    /// A form for a new contact with this number.
    pub fn new(number: &str) -> Draft {
        Draft {
            id: None,
            name: String::new(),
            number: number.to_owned(),
        }
    }

    /// The form of an existing contact.
    pub fn of(contact: &Contact) -> Draft {
        Draft {
            id: Some(contact.id),
            name: contact.name.clone(),
            number: contact.number.clone(),
        }
    }

    /// Name and number as they are stored: the name without spaces at its ends, the
    /// number with digits 0–9 (Arabic-Indic digits are mapped); `None`: the service would
    /// refuse them.
    pub fn checked(&self) -> Option<(String, String)> {
        let name = self.name.trim().to_owned();
        let number: String = self
            .number
            .trim()
            .chars()
            .map(|c| ascii_digit(c).unwrap_or(c))
            .collect();
        (name_ok(&name) && number_ok(&number)).then_some((name, number))
    }
}

/// Longest name and number the form's fields take (bytes).
pub const FIELD_LIMITS: (usize, usize) = (MAX_NAME, MAX_NUMBER);

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::contacts::ListReply;

    fn contact(id: u64, name: &str, number: &str) -> Contact {
        Contact {
            id,
            name: name.into(),
            number: number.into(),
        }
    }

    #[test]
    fn every_page_is_read_and_a_bad_answer_gives_nothing() {
        let people: Vec<Contact> = (0..7).map(|i| contact(i + 1, "n", "1")).collect();
        let page = |offset: u32, size: usize, status| {
            let from = (offset as usize).min(people.len());
            let to = (from + size).min(people.len());
            Some(ListReply {
                status,
                contacts: people[from..to].to_vec(),
                next: (to < people.len()).then_some(to as u32),
                total: people.len() as u32,
            })
        };
        assert_eq!(read_all(|o| page(o, 3, Status::Ready)).unwrap(), people);
        assert_eq!(read_all(|_| None), Err(ContactsError::Unreachable));
        assert_eq!(
            read_all(|o| page(o, 3, Status::NoUser)),
            Err(ContactsError::NoUser)
        );
        assert_eq!(
            read_all(|o| page(o, 3, Status::Unavailable)),
            Err(ContactsError::Unavailable)
        );
        // a service that never ends its list is not read for ever
        let stuck = |_: u32| {
            Some(ListReply {
                status: Status::Ready,
                contacts: vec![contact(1, "n", "1")],
                next: Some(0),
                total: 9,
            })
        };
        assert_eq!(read_all(stuck), Err(ContactsError::Unavailable));
        // a later page that fails drops the first ones too
        let half = |o: u32| {
            if o == 0 {
                page(o, 3, Status::Ready)
            } else {
                None
            }
        };
        assert_eq!(read_all(half), Err(ContactsError::Unreachable));
    }

    #[test]
    fn outcomes_become_errors_the_person_is_told() {
        assert_eq!(done(ContactsOutcome::Done(4)), Ok(4));
        let all = [
            (ContactsOutcome::Invalid, ContactsError::Invalid),
            (ContactsOutcome::Unknown, ContactsError::Gone),
            (ContactsOutcome::NoUser, ContactsError::NoUser),
            (ContactsOutcome::Full, ContactsError::Full),
            (ContactsOutcome::Unavailable, ContactsError::Unavailable),
        ];
        for (outcome, error) in all {
            assert_eq!(done(outcome), Err(error));
            assert!(error.key().starts_with("phone.contacts.error."));
        }
        let mut none = NoContacts;
        assert_eq!(none.list(), Err(ContactsError::Unreachable));
        assert_eq!(none.save(None, "a", "1"), Err(ContactsError::Unreachable));
        assert_eq!(none.remove(1), Err(ContactsError::Unreachable));
    }

    #[test]
    fn names_are_found_by_number_and_contacts_by_search() {
        let book = Book {
            list: vec![
                contact(1, "Badr Ali", "+963 944-000 111"),
                contact(2, "منى", "UOS-1234-5678"),
            ],
            ..Book::default()
        };
        assert_eq!(book.name_of("+963944000111"), Some("Badr Ali"));
        assert_eq!(book.name_of("UOS-1234-5678"), Some("منى"));
        assert_eq!(book.name_of("UOS12345678"), Some("منى"));
        // a part of a number is not that number
        assert_eq!(book.name_of("944000111"), None);
        assert_eq!(book.name_of(""), None);
        let found = |search: &str| {
            let b = Book {
                search: search.into(),
                ..book.clone()
            };
            b.found().iter().map(|c| c.id).collect::<Vec<_>>()
        };
        assert_eq!(found(""), [1, 2]);
        assert_eq!(found("  badr "), [1]);
        assert_eq!(found("من"), [2]);
        assert_eq!(found("944 000"), [1]);
        assert_eq!(found("٩٤٤"), [1]);
        assert_eq!(found("uos-1234"), [2]);
        assert!(found("nobody").is_empty());
    }

    #[test]
    fn a_form_is_checked_as_the_service_checks() {
        let draft = |name: &str, number: &str| Draft {
            id: None,
            name: name.into(),
            number: number.into(),
        };
        assert_eq!(
            draft("  منى الحلبي ", " ٠٩٤٤ 111 ").checked(),
            Some(("منى الحلبي".into(), "0944 111".into()))
        );
        assert_eq!(
            draft("Badr", "UOS-1234-5678").checked(),
            Some(("Badr".into(), "UOS-1234-5678".into()))
        );
        for (name, number) in [("", "1"), ("  ", "1"), ("a", ""), ("a", "abc"), ("a", "+")] {
            assert_eq!(draft(name, number).checked(), None, "{name:?} {number:?}");
        }
        let long = "x".repeat(FIELD_LIMITS.0 + 1);
        assert_eq!(draft(&long, "1").checked(), None);
        assert_eq!(Draft::new("112").number, "112");
        assert_eq!(Draft::of(&contact(3, "a", "1")).id, Some(3));
    }
}
