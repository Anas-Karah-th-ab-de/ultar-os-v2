//! The person's contacts (boards *PhoneContacts* and *CompactContacts*, OFFEN-PLAN 1.8): the
//! list by first letter with its search field and "New contact"; the card of the chosen contact
//! with Call, Video call, Change and Remove. Wide: the list at the start, the page tabs and the
//! card at the end. Compact: the list as a page (the button "New contact" at the end of it),
//! the card as a page of its own with Back. The form of a contact and the question before one
//! is removed are dialogs.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

use super::parts::{cancel, heading, mono, small};
use super::{metrics, section, Builder};
use crate::click::Click;
use crate::contacts::{Draft, FIELD_LIMITS, MAX_ROWS};
use crate::model::{Model, Page};
use crate::when::when_label;
use ultar_bus::messages::call::ULTAR_PREFIX;
use ultar_bus::messages::contacts::Contact;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Padding, Sizing};
use ultar_ui::text::Weight;
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    Badge, Button, ButtonVariant, Card, Dialog as UiDialog, EmptyState, Icon, IconButton, Label,
    List, ListItem, Row, Scroll, Tabs, Text, TextDirection, TextField, Tone,
};

/// Edge of the person's picture on the card (`avatar()` of the boards: a target high).
const PICTURE: u16 = 48;

/// The page tabs Dial, Calls, Contacts (`phone.tab`).
pub(crate) fn page_tabs(b: &mut Builder<'_>, parent: NodeId, page: Page) -> Result<(), UiError> {
    let pages = vec![
        Label::key("phone.tab.dial"),
        Label::key("phone.tab.log"),
        Label::key("phone.tab.contacts"),
    ];
    // filled pills as on the boards PhoneContacts, CompactContacts (label + 2 × 12, 4 apart)
    let tabs = Tabs::new(Label::key("phone.tabs"), pages)
        .pills()
        .selected(match page {
            Page::Dial => 0,
            Page::Log => 1,
            Page::Contacts => 2,
        });
    let tabs = b.click(parent, tabs, Sizing::AUTO, Click::Page)?;
    b.built.page = Some(tabs);
    Ok(())
}

/// The contacts on a wide surface: the list at the start, tabs and card at the end.
pub(crate) fn wide(b: &mut Builder<'_>, body: NodeId, model: &Model) -> Result<(), UiError> {
    let pane = b.flex(
        body,
        Flex::column()
            .padding(Padding::all(Space::S24))
            .gap(Space::S12),
        Sizing::width(metrics::grid(110.0)),
    )?;
    list(b, pane, model)?;
    let detail = section(b, body, Space::S16)?;
    page_tabs(b, detail, Page::Contacts)?;
    match model.book.opened() {
        Some(contact) => card(b, detail, model, contact)?,
        None if model.book.problem.is_none() && !model.book.list.is_empty() => {
            let pick = EmptyState::new(IconId::User, Label::key("phone.contacts.pick"));
            b.add(detail, pick, Sizing::grow(1))?;
        }
        None => {}
    }
    b.add(
        detail,
        small(Label::key("phone.contacts.note")),
        Sizing::AUTO,
    )?;
    Ok(())
}

/// The contacts on a compact surface (below the page tabs): the card of the opened contact
/// as a page, else the list.
pub(crate) fn compact(b: &mut Builder<'_>, col: NodeId, model: &Model) -> Result<(), UiError> {
    let page = section(b, col, Space::S12)?;
    if let Some(contact) = model.book.opened() {
        let back = Button::new(Label::key("phone.contacts.back")).icon(IconId::Back);
        b.click(page, back, Sizing::AUTO, Click::ContactClose)?;
        card(b, page, model, contact)?;
        return b
            .add(page, small(Label::key("phone.contacts.note")), Sizing::AUTO)
            .map(|_| ());
    }
    list(b, page, model)?;
    // "New contact" at the end of the page, where the thumb is (board: lower end corner)
    let end = b.flex(page, Flex::row().main(MainAlign::End), Sizing::AUTO)?;
    let add = Button::new(Label::key("phone.contacts.add"))
        .icon(IconId::Plus)
        .variant(ButtonVariant::Primary);
    let add = b.click(end, add, Sizing::AUTO, Click::ContactAdd)?;
    if model.book.problem.is_some() {
        // nothing can be stored either: the button says so by being off
        b.ui.set_disabled(add, true)?;
    }
    Ok(())
}

/// Heading (wide: with "New contact"), search field and the list by first letter.
fn list(b: &mut Builder<'_>, col: NodeId, model: &Model) -> Result<(), UiError> {
    let head = b.flex(
        col,
        Flex::row().gap(Space::S8).cross(CrossAlign::Center),
        Sizing::AUTO,
    )?;
    let title = heading(
        Label::key("phone.contacts.heading"),
        TypeSize::S20,
        Weight::Bold,
    );
    b.add(head, title, Sizing::grow(1))?;
    let book = &model.book;
    if !b.compact() {
        let add = IconButton::new(IconId::Plus, Label::key("phone.contacts.add"));
        let add = b.click(head, add, Sizing::AUTO, Click::ContactAdd)?;
        if book.problem.is_some() {
            b.ui.set_disabled(add, true)?;
        }
    }
    if let Some(problem) = book.problem {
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
    let more = found.len() > MAX_ROWS;
    rows(b, col, model, found)?;
    if more {
        b.add(col, small(Label::key("phone.contacts.more")), Sizing::AUTO)?;
    }
    Ok(())
}

/// The rows under their first letter; the list scrolls on its own, as the history does.
fn rows(
    b: &mut Builder<'_>,
    col: NodeId,
    model: &Model,
    found: Vec<&Contact>,
) -> Result<(), UiError> {
    let book = &model.book;
    let scroll = Scroll::new().name(Label::key("phone.contacts.heading"));
    let scroll = b.add(col, scroll, Sizing::grow(1))?;
    let card = b.add(scroll, Card::new().flex(Flex::column()), Sizing::AUTO)?;
    let shown: Vec<&Contact> = found.into_iter().take(MAX_ROWS).collect();
    for (letter, people) in groups(&shown) {
        let flex = Flex::row().padding(Padding::symmetric(Space::S16, Space::S4));
        let band = b.add(
            card,
            Card::region(ColorRole::Bar, ultar_ui::widgets::BarEdge::Bottom).flex(flex),
            Sizing::AUTO,
        )?;
        b.add(band, small(Label::data(&letter)), Sizing::AUTO)?;
        let group = b.add(card, List::new().name(Label::data(&letter)), Sizing::AUTO)?;
        for contact in people {
            let mut item = ListItem::new(Label::data(&contact.name))
                .icon(IconId::User)
                .sublabel(Label::data(&contact.number));
            if book.open == Some(contact.id) {
                item = item.selected();
            }
            b.click(group, item, Sizing::AUTO, Click::ContactOpen(contact.id))?;
        }
    }
    Ok(())
}

/// The contacts by the first letter of their name (upper case for Latin names), in the
/// order of the list.
pub(crate) fn groups<'a>(people: &[&'a Contact]) -> Vec<(String, Vec<&'a Contact>)> {
    let mut out: Vec<(String, Vec<&'a Contact>)> = Vec::new();
    for c in people {
        let letter: String = c
            .name
            .trim()
            .chars()
            .next()
            .map(|ch| ch.to_uppercase().collect())
            .unwrap_or_default();
        match out.iter_mut().find(|(l, _)| *l == letter) {
            Some((_, group)) => group.push(c),
            None => out.push((letter, vec![c])),
        }
    }
    out
}

/// The card of a contact: picture, name, number, Call and Video call, the last call,
/// Change and Remove.
fn card(b: &mut Builder<'_>, parent: NodeId, model: &Model, c: &Contact) -> Result<(), UiError> {
    let card = b.add(parent, Card::new().flex(Flex::column()), Sizing::AUTO)?;
    let top = b.flex(
        card,
        Flex::column()
            .padding(Padding::all(Space::S24))
            .gap(Space::S12)
            .cross(CrossAlign::Center),
        Sizing::AUTO,
    )?;
    let picture = Icon::new(IconId::User)
        .sized(PICTURE)
        .color(ColorRole::TextMuted);
    b.add(top, picture, Sizing::AUTO)?;
    let name = heading(Label::data(&c.name), TypeSize::S28, Weight::Bold);
    b.add(top, name, Sizing::AUTO)?;
    b.add(
        top,
        mono(Label::data(&c.number), TypeSize::S17),
        Sizing::AUTO,
    )?;
    let ultar = c.number.starts_with(ULTAR_PREFIX);
    if ultar {
        let badge = Badge::new(Label::key("phone.contacts.ultar"))
            .tone(Tone::Success)
            .with(IconId::Secure);
        b.add(top, badge, Sizing::AUTO)?;
    }
    call_buttons(b, top, c, ultar)?;
    last_call(b, card, model, c)?;
    change_rows(b, card, c)
}

/// Call and Video call (a video call needs an Ultar number, as on the dial pad).
fn call_buttons(b: &mut Builder<'_>, top: NodeId, c: &Contact, ultar: bool) -> Result<(), UiError> {
    let who = [("name", c.name.as_str())];
    let buttons = b.flex(top, Flex::row().gap(Space::S8), Sizing::AUTO)?;
    let call = Button::new(Label::key("phone.contacts.call.short"))
        .icon(IconId::Phone)
        .variant(ButtonVariant::Primary);
    let call = b.click(buttons, call, Sizing::AUTO, Click::ContactCall(c.id))?;
    b.name(call, Label::key_with("phone.contacts.call", &who))?;
    let video = Button::new(Label::key("phone.contacts.video.short")).icon(IconId::Video);
    let video = b.click(buttons, video, Sizing::AUTO, Click::ContactVideo(c.id))?;
    b.name(video, Label::key_with("phone.contacts.video", &who))?;
    if !ultar {
        b.ui.set_disabled(video, true)?;
    }
    Ok(())
}

/// The newest call with the contact's number from the history.
fn last_call(b: &mut Builder<'_>, card: NodeId, model: &Model, c: &Contact) -> Result<(), UiError> {
    let last = model
        .log
        .iter()
        .filter(|e| crate::contacts::same_number(&e.number, &c.number))
        .max_by_key(|e| e.when_s);
    let last_text = match last {
        Some(e) => {
            let dir = match (e.direction, e.missed) {
                (_, true) => "phone.dir.missed",
                (ultar_bus::messages::call::Direction::Incoming, false) => "phone.dir.in",
                (ultar_bus::messages::call::Direction::Outgoing, false) => "phone.dir.out",
            };
            let tr = b.ui.translator();
            let dir = Label::key(dir).resolve(tr).into_owned();
            let when = when_label(e.when_s, model.wall.s, model.wall.utc_offset_s, tr)
                .resolve(tr)
                .into_owned();
            Label::key_with("phone.contacts.last.sub", &[("dir", &dir), ("when", &when)])
        }
        None => Label::key("phone.contacts.last.none"),
    };
    let row = Row::new(Label::key("phone.contacts.last")).sublabel(last_text);
    b.add(card, row, Sizing::AUTO).map(|_| ())
}

/// The rows "Change contact" and "Remove" of the card.
fn change_rows(b: &mut Builder<'_>, card: NodeId, c: &Contact) -> Result<(), UiError> {
    let who = [("name", c.name.as_str())];
    let row = Row::new(Label::key("phone.contacts.change"))
        .sublabel(Label::key("phone.contacts.change.sub"));
    let row = b.add(card, row, Sizing::AUTO)?;
    let edit = Button::new(Label::key("phone.contacts.edit.short"));
    let edit = b.click(row, edit, Sizing::AUTO, Click::ContactEdit(c.id))?;
    b.name(edit, Label::key_with("phone.contacts.edit", &who))?;
    let row = Row::new(Label::key("phone.contacts.remove"))
        .sublabel(Label::key("phone.contacts.remove.sub"))
        .last();
    let row = b.add(card, row, Sizing::AUTO)?;
    let remove = Button::new(Label::key("phone.contacts.remove"))
        .icon(IconId::Trash)
        .variant(ButtonVariant::Danger);
    let remove = b.click(row, remove, Sizing::AUTO, Click::ContactForget(c.id))?;
    b.name(remove, Label::key_with("phone.contacts.forget", &who))?;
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
