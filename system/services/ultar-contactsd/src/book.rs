//! One person's contacts, without the bus.

use serde::{Deserialize, Serialize};
use ultar_bus::messages::contacts::{
    name_ok, number_ok, Add, Contact, ContactsOutcome, ListReply, Status, Update, MAX_CONTACTS,
    MAX_PAGE,
};

/// One person's contacts, kept in the order they are listed in: by name without regard
/// to case, then by id.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Book {
    next_id: u64,
    contacts: Vec<Contact>,
}

fn order(contact: &Contact) -> (String, u64) {
    (contact.name.to_lowercase(), contact.id)
}

impl Book {
    /// A book read from disk is checked before it is used: its size, every name and
    /// number, and that no id is used twice or lies ahead of the counter.
    pub fn is_valid(&self) -> bool {
        let mut ids: Vec<u64> = self.contacts.iter().map(|c| c.id).collect();
        ids.sort_unstable();
        self.contacts.len() <= MAX_CONTACTS
            && ids.windows(2).all(|w| w[0] != w[1])
            && self.contacts.iter().all(|c| {
                c.id >= 1 && c.id <= self.next_id && name_ok(&c.name) && number_ok(&c.number)
            })
    }

    /// The book in listing order (a file written by hand or by an older version may be
    /// in another one).
    #[must_use]
    pub fn sorted(mut self) -> Self {
        self.contacts.sort_by_cached_key(order);
        self
    }

    /// How many contacts the book holds.
    pub fn len(&self) -> usize {
        self.contacts.len()
    }

    /// Whether the book holds no contact.
    pub fn is_empty(&self) -> bool {
        self.contacts.is_empty()
    }

    /// The page that starts at `offset` (at most [`MAX_PAGE`] contacts).
    pub fn page(&self, offset: u32) -> ListReply {
        let total = self.contacts.len();
        let from = usize::try_from(offset).unwrap_or(usize::MAX).min(total);
        let to = from.saturating_add(MAX_PAGE).min(total);
        ListReply {
            status: Status::Ready,
            contacts: self.contacts[from..to].to_vec(),
            next: (to < total).then(|| u32::try_from(to).unwrap_or(u32::MAX)),
            total: u32::try_from(total).unwrap_or(u32::MAX),
        }
    }

    /// The contact `id`.
    pub fn get(&self, id: u64) -> Option<&Contact> {
        self.contacts.iter().find(|c| c.id == id)
    }

    /// Adds a contact (checked).
    pub fn add(&mut self, add: Add) -> ContactsOutcome {
        if !name_ok(&add.name) || !number_ok(&add.number) {
            return ContactsOutcome::Invalid;
        }
        if self.contacts.len() >= MAX_CONTACTS {
            return ContactsOutcome::Full;
        }
        let Some(id) = self.next_id.checked_add(1) else {
            return ContactsOutcome::Full;
        };
        self.next_id = id;
        self.contacts.push(Contact {
            id,
            name: add.name,
            number: add.number,
        });
        self.contacts.sort_by_cached_key(order);
        ContactsOutcome::Done(id)
    }

    /// Replaces name and number of a contact (checked).
    pub fn update(&mut self, update: Update) -> ContactsOutcome {
        if !name_ok(&update.name) || !number_ok(&update.number) {
            return ContactsOutcome::Invalid;
        }
        let Some(contact) = self.contacts.iter_mut().find(|c| c.id == update.id) else {
            return ContactsOutcome::Unknown;
        };
        contact.name = update.name;
        contact.number = update.number;
        self.contacts.sort_by_cached_key(order);
        ContactsOutcome::Done(update.id)
    }

    /// Removes a contact.
    pub fn remove(&mut self, id: u64) -> ContactsOutcome {
        match self.contacts.iter().position(|c| c.id == id) {
            Some(i) => {
                self.contacts.remove(i);
                ContactsOutcome::Done(id)
            }
            None => ContactsOutcome::Unknown,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::contacts::{MAX_NAME, MAX_NUMBER};

    fn add(name: &str, number: &str) -> Add {
        Add {
            name: name.into(),
            number: number.into(),
        }
    }

    fn names(book: &Book) -> Vec<String> {
        book.page(0).contacts.into_iter().map(|c| c.name).collect()
    }

    #[test]
    fn add_update_remove_and_the_order_by_name() {
        let mut b = Book::default();
        assert_eq!(b.add(add("Zaid", "0944 111")), ContactsOutcome::Done(1));
        assert_eq!(
            b.add(add("amal", "UOS-1234-5678")),
            ContactsOutcome::Done(2)
        );
        assert_eq!(
            b.add(add("Badr", "+963944000222")),
            ContactsOutcome::Done(3)
        );
        // two contacts may share a name or a number: one entry is one name and one number
        assert_eq!(b.add(add("Badr", "011 222")), ContactsOutcome::Done(4));
        assert_eq!(names(&b), ["amal", "Badr", "Badr", "Zaid"]);
        assert_eq!(b.get(3).unwrap().number, "+963944000222");
        let update = Update {
            id: 1,
            name: "Abu Zaid".into(),
            number: "0944 999".into(),
        };
        assert_eq!(b.update(update.clone()), ContactsOutcome::Done(1));
        assert_eq!(names(&b), ["Abu Zaid", "amal", "Badr", "Badr"]);
        assert_eq!(b.get(1).unwrap().number, "0944 999");
        assert_eq!(
            b.update(Update { id: 99, ..update }),
            ContactsOutcome::Unknown
        );
        assert_eq!(b.remove(2), ContactsOutcome::Done(2));
        assert_eq!(b.remove(2), ContactsOutcome::Unknown);
        assert!(b.get(2).is_none());
        // an id is never given to another contact
        assert_eq!(b.add(add("amal", "1")), ContactsOutcome::Done(5));
        assert!(b.is_valid() && b.len() == 4 && !b.is_empty());
    }

    #[test]
    fn what_cannot_be_stored_changes_nothing() {
        let mut b = Book::default();
        assert_eq!(b.add(add("Mona", "112")), ContactsOutcome::Done(1));
        let before = b.clone();
        let long_name = "x".repeat(MAX_NAME + 1);
        let long_number = "1".repeat(MAX_NUMBER + 1);
        for (name, number) in [
            ("", "112"),
            ("  ", "112"),
            ("a\nb", "112"),
            (long_name.as_str(), "112"),
            ("Mona", ""),
            ("Mona", "abc"),
            ("Mona", "12;34"),
            ("Mona", "+"),
            ("Mona", long_number.as_str()),
        ] {
            assert_eq!(
                b.add(add(name, number)),
                ContactsOutcome::Invalid,
                "{name:?} {number:?}"
            );
            let update = Update {
                id: 1,
                name: name.into(),
                number: number.into(),
            };
            assert_eq!(b.update(update), ContactsOutcome::Invalid);
        }
        assert_eq!(b, before);
    }

    #[test]
    fn the_limit_and_the_pages() {
        let mut b = Book::default();
        for i in 0..MAX_CONTACTS {
            let outcome = b.add(add(&format!("n{i:04}"), &format!("{i}")));
            assert_eq!(outcome, ContactsOutcome::Done(i as u64 + 1));
        }
        assert_eq!(b.add(add("one more", "1")), ContactsOutcome::Full);
        assert!(b.is_valid());
        let (mut offset, mut seen) = (0u32, Vec::new());
        loop {
            let page = b.page(offset);
            assert_eq!(page.total as usize, MAX_CONTACTS);
            assert!(page.contacts.len() <= MAX_PAGE && !page.contacts.is_empty());
            seen.extend(page.contacts.into_iter().map(|c| c.name));
            match page.next {
                Some(next) => {
                    assert_eq!(next as usize, seen.len());
                    offset = next;
                }
                None => break,
            }
        }
        assert_eq!(seen.len(), MAX_CONTACTS);
        assert!(
            seen.windows(2).all(|w| w[0] < w[1]),
            "every contact once, in order"
        );
        // past the end: an empty last page, never a panic
        for far in [MAX_CONTACTS as u32, u32::MAX] {
            let page = b.page(far);
            assert!(page.contacts.is_empty() && page.next.is_none());
        }
        // removing one makes room again
        assert_eq!(b.remove(1), ContactsOutcome::Done(1));
        assert!(matches!(
            b.add(add("one more", "1")),
            ContactsOutcome::Done(_)
        ));
    }

    #[test]
    fn a_book_from_disk_is_checked() {
        let contact = |id, name: &str, number: &str| Contact {
            id,
            name: name.into(),
            number: number.into(),
        };
        let good = Book {
            next_id: 2,
            contacts: vec![contact(2, "b", "2"), contact(1, "a", "1")],
        };
        assert!(good.is_valid());
        assert_eq!(names(&good.clone().sorted()), ["a", "b"]);
        for contacts in [
            vec![contact(3, "a", "1")],
            vec![contact(0, "a", "1")],
            vec![contact(1, "a", "1"), contact(1, "b", "2")],
            vec![contact(1, "a\u{0}", "1")],
            vec![contact(1, "a", "x")],
        ] {
            let bad = Book {
                next_id: 2,
                contacts,
            };
            assert!(!bad.is_valid(), "{bad:?}");
        }
        let too_many = Book {
            next_id: u64::MAX,
            contacts: (1..=MAX_CONTACTS as u64 + 1)
                .map(|id| contact(id, "a", "1"))
                .collect(),
        };
        assert!(!too_many.is_valid());
    }
}
