//! The bus side of the contacts service.

use crate::book::Book;
use std::path::PathBuf;
use ultar_bus::messages::account_local::RemovedAccounts;
use ultar_bus::messages::contacts::{
    Add, Changed, ContactsOutcome, ContactsReply, Get, GetReply, List, ListReply, Remove, Status,
    Update, SERVICE,
};
use ultar_bus::messages::session::SessionState;
use ultar_bus::{Call, ErrorCode, IncomingRequest, RawEvent, Topic};
use ultar_service::log::{Level, Record};
use ultar_svckit::store::{self, StoreError};
use ultar_svckit::{Bus, Service};

/// Longest account name used as a file name.
const MAX_NAME: usize = 32;

/// The contacts service.
pub struct ContactsService {
    dir: PathBuf,
    user: Option<String>,
    /// The book of `user`; `Err` while its file is damaged or unreadable.
    book: Result<Book, ()>,
}

/// An account name that is safe as a file name.
pub fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

impl ContactsService {
    /// Books are kept below `dir`.
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            user: None,
            book: Ok(Book::default()),
        }
    }

    fn path(&self, user: &str) -> PathBuf {
        self.dir.join(format!("{user}.contacts"))
    }

    fn switch_to(&mut self, user: Option<String>, bus: &Bus<'_, Self>) {
        // a name that is no file name is nobody: nothing is read, nothing is written
        let user = user.filter(|u| safe_name(u));
        if user == self.user {
            return;
        }
        self.book = match &user {
            None => Ok(Book::default()),
            Some(name) => match store::load::<Book>(&self.path(name)) {
                Ok(book) if book.is_valid() => Ok(book.sorted()),
                Err(StoreError::Missing) => Ok(Book::default()),
                _ => {
                    bus.log(Record::new(Level::Error, "contactsd.book_damaged"));
                    Err(())
                }
            },
        };
        self.user = user;
        bus.publish(&Changed {});
    }

    /// Changes a copy of the book, writes it and only then keeps it: what is answered
    /// "done" is on disk, and a failed write leaves the book as it was.
    fn change(
        &mut self,
        bus: &Bus<'_, Self>,
        edit: impl FnOnce(&mut Book) -> ContactsOutcome,
    ) -> ContactsOutcome {
        let Some(user) = self.user.clone() else {
            return ContactsOutcome::NoUser;
        };
        let Ok(book) = &self.book else {
            return ContactsOutcome::Unavailable;
        };
        let mut next = book.clone();
        let outcome = edit(&mut next);
        if !matches!(outcome, ContactsOutcome::Done(_)) {
            return outcome;
        }
        if store::save(&self.path(&user), &next).is_err() {
            bus.log(Record::new(Level::Error, "contactsd.not_saved"));
            return ContactsOutcome::Unavailable;
        }
        self.book = Ok(next);
        bus.publish(&Changed {});
        outcome
    }

    fn list(&self, list: List) -> ListReply {
        match (&self.user, &self.book) {
            (None, _) => ListReply::default(),
            (Some(_), Ok(book)) => book.page(list.offset),
            (Some(_), Err(())) => ListReply {
                status: Status::Unavailable,
                ..ListReply::default()
            },
        }
    }

    fn get(&self, get: Get) -> GetReply {
        let contact = match (&self.user, &self.book) {
            (Some(_), Ok(book)) => book.get(get.id).cloned(),
            _ => None,
        };
        GetReply { contact }
    }

    /// Answers a changing call with what `edit` made of the decoded request.
    fn answer<C: Call<Reply = ContactsReply>>(
        &mut self,
        request: IncomingRequest,
        bus: &Bus<'_, Self>,
        edit: impl FnOnce(&mut Book, C) -> ContactsOutcome,
    ) {
        let _ = match request.decode::<C>() {
            Ok(call) => {
                let outcome = self.change(bus, |b| edit(b, call));
                request.reply(&ContactsReply { outcome })
            }
            Err(_) => request.fail(ErrorCode::BadPayload),
        };
    }
}

impl Service for ContactsService {
    fn name(&self) -> &'static str {
        SERVICE
    }

    fn subscriptions(&self) -> Vec<&'static str> {
        vec![SessionState::TOPIC, RemovedAccounts::TOPIC]
    }

    fn start(&mut self, _bus: &Bus<'_, Self>) {}

    fn request(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        match request.method() {
            m if m == List::METHOD => {
                let _ = match request.decode::<List>() {
                    Ok(list) => request.reply(&self.list(list)),
                    Err(_) => request.fail(ErrorCode::BadPayload),
                };
            }
            m if m == Get::METHOD => {
                let _ = match request.decode::<Get>() {
                    Ok(get) => request.reply(&self.get(get)),
                    Err(_) => request.fail(ErrorCode::BadPayload),
                };
            }
            m if m == Add::METHOD => self.answer(request, bus, Book::add),
            m if m == Update::METHOD => self.answer(request, bus, Book::update),
            m if m == Remove::METHOD => {
                self.answer(request, bus, |b: &mut Book, r: Remove| b.remove(r.id));
            }
            _ => {
                let _ = request.fail(ErrorCode::UnknownMethod);
            }
        }
    }

    fn event(&mut self, event: RawEvent, bus: &Bus<'_, Self>) {
        if let Some(names) = ultar_svckit::person::removed(&event) {
            // (never the person in front: a signed-in account cannot be removed)
            for name in names.iter().filter(|name| safe_name(name)) {
                let _ = std::fs::remove_file(self.path(name));
            }
        } else if let Ok(state) = event.decode::<SessionState>() {
            self.switch_to(state.user, bus);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_names_become_file_names() {
        assert!(safe_name("amal") && safe_name("a_b-1"));
        for bad in ["", "-x", "../x", "a/b", "Amal", "a.b", &"x".repeat(33)] {
            assert!(!safe_name(bad), "{bad}");
        }
    }
}
