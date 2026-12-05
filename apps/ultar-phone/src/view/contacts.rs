//! The person's contacts: the list with its search field (beside the dial pad on a wide
//! surface, a page of its own on a compact one), the form of a contact and the question
//! before one is removed. The contacts are not on the boards yet; the surface follows the
//! history's layout (heading row, a card of rows, an empty state).
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

use super::parts::{cancel, heading, mono, small};
use super::{section, Builder};
use crate::click::Click;
use crate::contacts::{Draft, FIELD_LIMITS, MAX_ROWS};
use crate::model::Model;
use ultar_bus::messages::contacts::Contact;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Padding, Sizing};
use ultar_ui::text::Weight;
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    Button, ButtonVariant, Card, Dialog as UiDialog, EmptyState, Icon, IconButton, Label, Scroll,
    Text, TextDirection, TextField,
};

/// The contacts surface.
pub(crate) fn list(b: &mut Builder<'_>, parent: NodeId, model: &Model) -> Result<(), UiError> {
    let col = section(b, parent, Space::S12)?;
    let head = b.flex(
        col,
        Flex::row().gap(Space::S16).cross(CrossAlign::Center),
        Sizing::AUTO,
    )?;
    let title = heading(
        Label::key("phone.contacts.heading"),
        TypeSize::S20,
        Weight::Bold,
    );
    b.add(head, title, Sizing::grow(1))?;
    if !b.compact() {
        // beside the dial pad the history and the contacts share one place
        let back = IconButton::new(IconId::Clock, Label::key("phone.contacts.back"));
        b.click(head, back, Sizing::AUTO, Click::ContactsBack)?;
    }
    let add = Button::new(Label::key("phone.contacts.add")).icon(IconId::Plus);
    let add = b.click(head, add, Sizing::AUTO, Click::ContactAdd)?;
    let book = &model.book;
    if let Some(problem) = book.problem {
        // nothing can be stored either: the button says so by being off
        b.ui.set_disabled(add, true)?;
        let state = EmptyState::new(IconId::Users, Label::key(problem.key()));
        b.add(col, state, Sizing::grow(1))?;
        return Ok(());
    }
    if book.list.is_empty() {
        let state = EmptyState::new(IconId::Users, Label::key("phone.contacts.empty"));
        b.add(col, state, Sizing::grow(1))?;
        return Ok(());
    }
    let search = TextField::new(Label::key("phone.contacts.search"))
        .placeholder(Label::key("phone.contacts.search"))
        .text(&book.search);
    b.click(col, search, Sizing::AUTO, Click::ContactSearch)?;
    let found = book.found();
    if found.is_empty() {
        let state = EmptyState::new(IconId::Search, Label::key("phone.contacts.none_found"));
        b.add(col, state, Sizing::grow(1))?;
        return Ok(());
    }
    // The list scrolls on its own, as the history does.
    let scroll = Scroll::new().name(Label::key("phone.contacts.heading"));
    let scroll = b.add(col, scroll, Sizing::grow(1))?;
    let card = b.add(scroll, Card::new().flex(Flex::column()), Sizing::AUTO)?;
    for contact in found.iter().take(MAX_ROWS) {
        row(b, card, contact)?;
    }
    if found.len() > MAX_ROWS {
        b.add(col, small(Label::key("phone.contacts.more")), Sizing::AUTO)?;
    }
    Ok(())
}

fn row(b: &mut Builder<'_>, card: NodeId, contact: &Contact) -> Result<(), UiError> {
    let flex = Flex::row()
        .padding(Padding::symmetric(Space::S16, Space::S8))
        .gap(Space::S12)
        .cross(CrossAlign::Center);
    let row = b.flex(card, flex, Sizing::AUTO)?;
    let icon = Icon::new(IconId::User).color(ColorRole::TextMuted);
    b.add(row, icon, Sizing::AUTO)?;
    let texts = b.flex(row, Flex::column(), Sizing::grow(1))?;
    let name = heading(Label::data(&contact.name), TypeSize::S15, Weight::Medium);
    b.add(texts, name, Sizing::AUTO)?;
    let number = mono(Label::data(&contact.number), TypeSize::S13).color(ColorRole::TextMuted);
    b.add(texts, number, Sizing::AUTO)?;
    let name = [("name", contact.name.as_str())];
    let call = IconButton::new(IconId::Phone, Label::key_with("phone.callback", &name));
    b.click(row, call, Sizing::AUTO, Click::ContactCall(contact.id))?;
    let edit = IconButton::new(IconId::More, Label::key_with("phone.contacts.edit", &name));
    b.click(row, edit, Sizing::AUTO, Click::ContactEdit(contact.id))?;
    Ok(())
}

/// The form of a new or an existing contact.
pub(crate) fn form(b: &mut Builder<'_>, root: NodeId, draft: &Draft) -> Result<NodeId, UiError> {
    let key = if draft.id.is_some() {
        "phone.contacts.change"
    } else {
        "phone.contacts.new"
    };
    let column = Flex::column().gap(Space::S12);
    let d = b.add(
        root,
        UiDialog::new(Label::key(key)).flex(column),
        Sizing::AUTO,
    )?;
    let name = TextField::new(Label::key("phone.contacts.name"))
        .labelled()
        .max_len(FIELD_LIMITS.0)
        .text(&draft.name);
    b.click(d, name, Sizing::AUTO, Click::ContactName)?;
    let number = TextField::new(Label::key("phone.contacts.number"))
        .labelled()
        .direction(TextDirection::Ltr)
        .max_len(FIELD_LIMITS.1)
        .text(&draft.number);
    b.click(d, number, Sizing::AUTO, Click::ContactNumber)?;
    let row = b.flex(
        d,
        Flex::row().gap(Space::S8).main(MainAlign::End),
        Sizing::AUTO,
    )?;
    if draft.id.is_some() {
        let remove = Button::new(Label::key("phone.contacts.remove"))
            .icon(IconId::Trash)
            .variant(ButtonVariant::Danger);
        b.click(row, remove, Sizing::AUTO, Click::ContactRemove)?;
    }
    cancel(b, row, d)?;
    let save = Button::new(Label::key("phone.contacts.save")).variant(ButtonVariant::Primary);
    let save = b.click(row, save, Sizing::AUTO, Click::ContactSave)?;
    b.ui.set_default_action(d, Some(save))?;
    Ok(d)
}

/// The question before the contact `id` is removed.
pub(crate) fn remove(
    b: &mut Builder<'_>,
    root: NodeId,
    id: u64,
    name: &str,
) -> Result<NodeId, UiError> {
    let title = Label::key_with("phone.contacts.remove.title", &[("name", name)]);
    let column = Flex::column().gap(Space::S12);
    let d = b.add(root, UiDialog::new(title).flex(column), Sizing::AUTO)?;
    let body = Text::new(Label::key("phone.contacts.remove.body"));
    b.add(d, body, Sizing::AUTO)?;
    let row = b.flex(
        d,
        Flex::row().gap(Space::S8).main(MainAlign::End),
        Sizing::AUTO,
    )?;
    cancel(b, row, d)?;
    let ok = Button::new(Label::key("phone.contacts.remove.confirm"))
        .icon(IconId::Trash)
        .variant(ButtonVariant::Danger);
    b.click(row, ok, Sizing::AUTO, Click::ContactRemoveConfirm(id))?;
    Ok(d)
}
