//! What the phone does with the person's contacts: reads them from the contacts service,
//! opens the form, stores and removes (every change is the service's; the list is read
//! again after each one).
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

use crate::app::{AppError, PhoneApp};
use crate::click::Click;
use crate::contacts::{ContactsError, ContactsPort, Draft};
use crate::model::{Dialog, Page};
use crate::port::{CallPort, Host};
use ultar_bus::messages::call::{Way, ULTAR_PREFIX};
use ultar_bus::messages::contacts::Contact;
use ultar_ui::event::ActionKind;
use ultar_ui::ui::NodeId;
use ultar_ui::widgets::{Label, Tone};

impl<P: CallPort, H: Host> PhoneApp<P, H> {
    /// Uses `port` as the contacts service from now on. `loaded`: the list already read
    /// through it (the window's bus thread at start); `None`: it is read now.
    pub fn set_contacts(
        &mut self,
        port: Box<dyn ContactsPort>,
        loaded: Option<Result<Vec<Contact>, ContactsError>>,
    ) -> Result<(), AppError> {
        self.contacts = port;
        match loaded {
            Some(result) => self.take_contacts(result),
            None => self.reload_contacts(),
        }
        self.outdated()
    }

    /// The contacts service said that the contacts changed (`contacts.changed`).
    pub fn contacts_changed(&mut self) -> Result<(), AppError> {
        self.reload_contacts();
        self.outdated()
    }

    /// Reads the contacts again (the service owns them).
    pub(crate) fn reload_contacts(&mut self) {
        let result = self.contacts.list();
        self.take_contacts(result);
    }

    /// What could not be read is not shown: no list from before stands in for it.
    fn take_contacts(&mut self, result: Result<Vec<Contact>, ContactsError>) {
        let book = &mut self.model.book;
        match result {
            Ok(list) => {
                book.list = list;
                book.problem = None;
            }
            Err(problem) => {
                book.list.clear();
                book.problem = Some(problem);
            }
        }
    }

    /// Carries out a click on the contacts surface or in a contact's dialogs; `None`: the
    /// click is not one of them. `Some(true)`: the tree must be rebuilt.
    pub(crate) fn contact_click(
        &mut self,
        node: NodeId,
        click: Click,
        kind: ActionKind,
    ) -> Option<bool> {
        if let Some(done) = self.card_click(click, kind) {
            return Some(done);
        }
        let typed = |app: &Self| app.ui.text(node).map(str::to_owned).unwrap_or_default();
        Some(match (click, kind) {
            (Click::ContactSearch, ActionKind::TextChanged) => {
                self.model.book.search = typed(self);
                true
            }
            (Click::ContactName, ActionKind::TextChanged) => {
                let text = typed(self);
                self.draft(|d| d.name = text)
            }
            (Click::ContactNumber, ActionKind::TextChanged) => {
                let text = typed(self);
                self.draft(|d| d.number = text)
            }
            (Click::ContactName | Click::ContactNumber, ActionKind::Submitted)
            | (Click::ContactSave, ActionKind::Activated) => self.save_contact(),
            (Click::Contacts, ActionKind::Activated) => self.show(Page::Contacts),
            (Click::ContactAdd, ActionKind::Activated) => self.open_form(Draft::default()),
            (Click::ContactEdit(id), ActionKind::Activated) => {
                let draft = self.model.book.get(id).map(Draft::of);
                draft.is_some_and(|d| self.open_form(d))
            }
            (Click::ContactCall(id), ActionKind::Activated) => self.call_contact(id),
            (Click::ContactRemove, ActionKind::Activated) => self.ask_remove(),
            (Click::ContactRemoveConfirm(id), ActionKind::Activated) => self.remove_contact(id),
            (
                Click::ContactSearch
                | Click::ContactName
                | Click::ContactNumber
                | Click::ContactSave
                | Click::Contacts
                | Click::ContactAdd
                | Click::ContactEdit(_)
                | Click::ContactCall(_)
                | Click::ContactRemove
                | Click::ContactRemoveConfirm(_),
                _,
            ) => false,
            _ => return None,
        })
    }

    /// The list rows and the card of a contact (boards PhoneContacts, CompactContacts).
    fn card_click(&mut self, click: Click, kind: ActionKind) -> Option<bool> {
        let activated = kind == ActionKind::Activated;
        Some(match click {
            Click::ContactOpen(id) => {
                activated && {
                    self.model.book.open = Some(id);
                    true
                }
            }
            Click::ContactClose => {
                activated && {
                    self.model.book.open = None;
                    true
                }
            }
            Click::ContactVideo(id) => activated && self.video_contact(id),
            Click::ContactForget(id) => activated && self.ask_forget(id),
            _ => return None,
        })
    }

    fn show(&mut self, page: Page) -> bool {
        self.model.page = page;
        true
    }

    fn open_form(&mut self, draft: Draft) -> bool {
        self.model.dialog = Some(Dialog::Contact(draft));
        true
    }

    /// Changes the open form; the field already shows what was typed, so nothing is
    /// rebuilt.
    fn draft(&mut self, change: impl FnOnce(&mut Draft)) -> bool {
        if let Some(Dialog::Contact(draft)) = &mut self.model.dialog {
            change(draft);
        }
        false
    }

    fn fail(&mut self, problem: ContactsError) -> bool {
        self.notify(Tone::Danger, Label::key(problem.key()));
        true
    }

    /// Stores the open form. What cannot be stored is said and the form stays open.
    fn save_contact(&mut self) -> bool {
        let Some(Dialog::Contact(draft)) = self.model.dialog.clone() else {
            return false;
        };
        let Some((name, number)) = draft.checked() else {
            return self.fail(ContactsError::Invalid);
        };
        match self.contacts.save(draft.id, &name, &number) {
            Ok(id) => {
                self.model.dialog = None;
                // the stored contact's card shows (a new one is chosen at once)
                self.model.book.open = Some(id);
                self.reload_contacts();
                self.notify(Tone::Success, Label::key("phone.contacts.saved"));
                true
            }
            Err(problem) => {
                if problem == ContactsError::Gone {
                    // removed meanwhile: the form has nothing to change any more
                    self.model.dialog = None;
                    self.reload_contacts();
                }
                self.fail(problem)
            }
        }
    }

    /// Asks before the contact `id` is removed (button "Remove" of its card).
    fn ask_forget(&mut self, id: u64) -> bool {
        let Some(name) = self.model.book.get(id).map(|c| c.name.clone()) else {
            return false;
        };
        self.model.dialog = Some(Dialog::RemoveContact { id, name });
        true
    }

    /// A video call to the contact `id`: only an Ultar number has one (the card shows the
    /// button disabled for any other).
    fn video_contact(&mut self, id: u64) -> bool {
        let Some(number) = self.model.book.get(id).map(|c| c.number.clone()) else {
            return false;
        };
        if !number.starts_with(ULTAR_PREFIX) {
            return false;
        }
        self.dial(Way::Ultar, number, true)
    }

    /// Asks before the contact of the open form is removed.
    fn ask_remove(&mut self) -> bool {
        let Some(Dialog::Contact(Draft { id: Some(id), .. })) = self.model.dialog else {
            return false;
        };
        let Some(name) = self.model.book.get(id).map(|c| c.name.clone()) else {
            return false;
        };
        self.model.dialog = Some(Dialog::RemoveContact { id, name });
        true
    }

    fn remove_contact(&mut self, id: u64) -> bool {
        if !matches!(self.model.dialog, Some(Dialog::RemoveContact { id: asked, .. }) if asked == id)
        {
            return false;
        }
        self.model.dialog = None;
        let result = self.contacts.remove(id);
        self.reload_contacts();
        match result {
            // gone already is what the person wanted
            Ok(()) | Err(ContactsError::Gone) => {
                self.notify(Tone::Success, Label::key("phone.contacts.removed"));
                true
            }
            Err(problem) => self.fail(problem),
        }
    }

    /// Calls a contact on the way its number belongs to.
    fn call_contact(&mut self, id: u64) -> bool {
        let Some(number) = self.model.book.get(id).map(|c| c.number.clone()) else {
            return false;
        };
        let way = if number.starts_with(ULTAR_PREFIX) {
            Way::Ultar
        } else {
            self.model.cellular_way()
        };
        self.dial(way, number, false)
    }
}
