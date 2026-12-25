//! The provider of contacts for Android apps: the contacts service of the system
//! (`ultar-contactsd`, `docs/archiv/integration/ultar-contactsd.md`), asked over the bus.
//!
//! One call, `contacts.list` – the only call of the contacts service the bus policy
//! gives this service. It reads; it never adds, changes or removes a contact. Who gets
//! what was read is decided before the call, in [`crate::devices::contacts_answer`].

use crate::devices::{Contact, ContactsPart, ContactsSource};
use std::time::Duration;
use ultar_bus::messages::contacts::{List, ListReply, Status};
use ultar_bus::Client;

/// Longest wait for the contacts service (it is started by the call when it sleeps).
pub const WAIT: Duration = Duration::from_secs(3);

/// The contacts of the person in front, read from the contacts service.
pub struct BusContacts {
    client: Client,
}

impl BusContacts {
    /// Reads through `client`, the connection of this service.
    pub fn new(client: Client) -> Self {
        Self { client }
    }
}

/// What a `contacts.list` answer hands on. Only a list that is the person's counts:
/// with nobody in front or a damaged store there is nothing to read.
pub fn part_of(reply: ListReply) -> Option<ContactsPart> {
    (reply.status == Status::Ready).then(|| ContactsPart {
        contacts: reply
            .contacts
            .into_iter()
            .map(|c| Contact {
                name: c.name,
                number: c.number,
            })
            .collect(),
        total: reply.total,
    })
}

impl ContactsSource for BusContacts {
    fn contacts(&self, offset: u32) -> Option<ContactsPart> {
        // no answer, a refusal by the bus policy, a service that is not there: nothing
        part_of(self.client.call(&List { offset }, WAIT).ok()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::contacts::Contact as Stored;

    #[test]
    fn only_a_ready_list_is_handed_on() {
        let stored = vec![Stored {
            id: 4,
            name: "منى".into(),
            number: "+963 944".into(),
        }];
        let reply = |status| ListReply {
            status,
            contacts: stored.clone(),
            next: None,
            total: 1,
        };
        let part = part_of(reply(Status::Ready)).unwrap();
        assert_eq!(part.total, 1);
        assert_eq!(
            part.contacts,
            vec![Contact {
                name: "منى".into(),
                number: "+963 944".into()
            }]
        );
        // whatever such an answer carries, none of it is handed on
        assert!(part_of(reply(Status::NoUser)).is_none());
        assert!(part_of(reply(Status::Unavailable)).is_none());
    }
}
