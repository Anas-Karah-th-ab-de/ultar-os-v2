//! Clicks of the start surface (UI plan §3.4 "Start"): opening it (Super, the start button,
//! the search button, Super+A), a pinned app (open, its menu, dragged onto another), "All
//! apps" and back, an entry of "Recent", the person. What is opened from here is written
//! into the kept history (`search.history`), which "Recent" shows.

use super::bar::{launch, SETTINGS};
use super::history::{open_record, remember};
use super::sheets::open_app;
use super::{Effect, Opening, Outcome, Shell};
use crate::model::history::Record;
use crate::model::start::{self, StartView};
use crate::model::Open;
use crate::view::start_parts::item;
use crate::view::Target;
use ultar_ui::event::ActionKind;

/// Opens the start surface on `page`; a second press of the same key closes it.
pub(super) fn toggle(s: &mut Shell, page: StartView) -> Outcome {
    if s.d.open == Open::Start(page) || (page == StartView::Home && is_open(s)) {
        return s.close();
    }
    show(s, page)
}

/// The search button (and Super+S): the start surface with the caret in its field; never
/// closes it.
pub(super) fn search(s: &mut Shell) -> Outcome {
    show(s, StartView::Home)
}

fn is_open(s: &Shell) -> bool {
    matches!(s.d.open, Open::Start(_))
}

fn show(s: &mut Shell, page: StartView) -> Outcome {
    s.d.open = Open::Start(page);
    s.d.overview.query.clear();
    s.d.places.picking = false;
    let mut out = Outcome::surfaces();
    // The person's shown name, once (the session's name until the account service said).
    let more = &mut s.d.svc.more;
    if more.account.is_none() && !more.account_asked && s.d.presence.bus {
        more.account_asked = true;
        out.effects
            .push(Effect::Service(crate::model::services::Call::Account));
    }
    out
}

/// An app opened from the start surface; it goes into "Recent".
fn open_and_remember(s: &mut Shell, app: &str) -> Outcome {
    let mut out = open_app(s, app);
    out.effects.extend(remember(s, Record::App(app.to_owned())));
    out
}

/// A click of the start surface; `None`: not one of its own.
pub(super) fn on_popup(s: &mut Shell, target: &Target, kind: &ActionKind) -> Option<Outcome> {
    if !is_open(s) {
        return None;
    }
    Some(match (target, kind) {
        (Target::StartPin(app), ActionKind::Activated) => open_and_remember(s, &app.clone()),
        (Target::StartPin(app), ActionKind::MenuChosen(id)) => pin_chosen(s, &app.clone(), *id),
        (Target::AppItem(app), ActionKind::Activated) => open_and_remember(s, &app.clone()),
        (Target::StartAll, ActionKind::Activated) => page(s, StartView::All),
        (Target::StartHome, ActionKind::Activated) => page(s, StartView::Home),
        (Target::Recent(i), ActionKind::Activated) => {
            let kept = s.d.overview.sources.history;
            let entry = start::recent(&s.d.overview.history, kept)
                .get(*i)
                .map(|r| (*r).clone());
            match entry {
                Some(record) => open_record(s, &record),
                None => Outcome::none(),
            }
        }
        (Target::StartUser, ActionKind::Activated) => {
            launch(s, SETTINGS, Opening::settings_page("accounts"))
        }
        _ => return None,
    })
}

fn page(s: &mut Shell, page: StartView) -> Outcome {
    s.d.open = Open::Start(page);
    s.d.overview.query.clear();
    Outcome {
        effects: Vec::new(),
        bar: false,
        popup: true,
    }
}

/// The pins changed: the surface again, and they are kept.
fn pins_changed(changed: bool) -> Outcome {
    if !changed {
        return Outcome::none();
    }
    Outcome {
        effects: vec![Effect::StartPins],
        bar: false,
        popup: true,
    }
}

/// An item of a pinned app's menu.
fn pin_chosen(s: &mut Shell, app: &str, id: u32) -> Outcome {
    let pins = &mut s.d.places.start;
    match id {
        item::OPEN => open_and_remember(s, app),
        item::UNPIN => pins_changed(start::unpin(pins, app)),
        item::EARLIER => pins_changed(start::step(pins, app, -1)),
        item::LATER => pins_changed(start::step(pins, app, 1)),
        _ => Outcome::none(),
    }
}

/// "Pin to Start" / "Unpin from Start" of an app's menu (all apps, the app grid).
pub(super) fn toggle_pin(s: &mut Shell, app: &str) -> Outcome {
    let pins = &mut s.d.places.start;
    let changed = if pins.iter().any(|p| p == app) {
        start::unpin(pins, app)
    } else {
        start::pin(pins, app)
    };
    pins_changed(changed)
}

impl Shell {
    /// A drag on the start surface ended on another node: a pinned app dropped onto another
    /// pinned app takes its place.
    pub fn on_drop(&mut self, from: &Target, onto: &Target) -> Outcome {
        match (from, onto) {
            (Target::StartPin(app), Target::StartPin(other)) if is_open(self) => {
                pins_changed(start::move_onto(&mut self.d.places.start, app, other))
            }
            _ => Outcome::none(),
        }
    }
}
