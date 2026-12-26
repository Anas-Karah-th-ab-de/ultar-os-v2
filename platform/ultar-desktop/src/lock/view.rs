//! The two stages of the lock screen as widget trees (boards Lock and Login).

use super::{emergency, LockState, SignInError, Stage};
use crate::model::time::{self, LocalTime};
use crate::view::calendar::label_of;
use crate::view::{new_ui, Look, Target, View};
use ultar_bus::messages::auth::Method;
use ultar_bus::messages::notify::Body;
use ultar_i18n::session::clock as clock_text;
use ultar_i18n::Translator;
use ultar_lock_core::notes::Waiting;
use ultar_ui::geom::Size;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::{FontRole, Overflow, TextAlign, Weight};
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    Brick, BrickKind, Button, ButtonVariant, Card, CardTone, Icon, IconButton, InfoBar, Label,
    Picture, Text, TextField, Tone,
};

/// Width of the notification cards and the password field (`g(100)`, `g(84)`).
const CARD_WIDTH: f32 = 100.0 * Space::S4.points();
const FIELD_WIDTH: f32 = 84.0 * Space::S4.points();
/// Longest name typed (the longest shown for an account).
const MAX_NAME: usize = 64;

/// `width`, or what a narrow screen leaves inside the screen's padding.
fn fitting(view: &View, width: f32) -> f32 {
    width.min((view.ui.size().w - 2.0 * Space::S24.points()).max(0.0))
}

/// Builds the screen of the current stage (`None` while hidden).
pub fn build(
    s: &LockState,
    now: (u64, Option<LocalTime>),
    look: Look,
    size: Size,
    tr: &Translator,
) -> Result<Option<View>, UiError> {
    if s.stage == Stage::Hidden {
        return Ok(None);
    }
    let mut ui = new_ui(look, size, tr)?;
    ui.set_background(ColorRole::Ground);
    // emergency.sos_light: the screen flashes SOS while the emergency call runs.
    if s.emergency.sos_active() && s.prefs.sos_light {
        let elapsed = now.0.saturating_sub(s.emergency.started_ms);
        if emergency::sos_light_on(elapsed) {
            ui.set_background(ColorRole::Text);
        }
    }
    ui.set_root_flex(Flex::column().padding(Padding::all(Space::S24)));
    let mut view = View::new(ui);
    let root = view.ui.root();
    let status = view
        .ui
        .add(root, Flex::row().main(MainAlign::End).gap(Space::S12))?;
    view.ui.add(
        status,
        Icon::new(match s.svc.network {
            super::Network::Cable => IconId::Cable,
            super::Network::Wifi => IconId::Wifi,
            super::Network::Offline => IconId::Offline,
        })
        .color(ColorRole::Text),
    )?;
    let middle = Flex::column()
        .gap(Space::S24)
        .main(MainAlign::Center)
        .cross(CrossAlign::Center);
    let middle = view.ui.add_sized(root, middle, Sizing::grow(1))?;
    if s.emergency.open {
        emergency::panel(&mut view, middle, s)?;
    } else {
        match s.stage {
            Stage::Cover => cover(&mut view, middle, s, now.1, tr)?,
            _ => sign_in(&mut view, middle, s, now.0)?,
        }
    }
    bottom(&mut view, root, s)?;
    Ok(Some(view))
}

/// Width of the company logo on the cover (points).
const COVER_LOGO: u16 = 160;

/// Most user cards shown, and how many stand side by side.
const MAX_USER_CARDS: usize = 12;
const CARDS_IN_ROW: usize = 4;
/// Width of one row of cards (points; the card's own size is the kit's).
const CARDS_WIDTH: f32 = 700.0;

/// The product above the clock; the company logo stands small at the bottom (`bottom`).
fn product_line(view: &mut View, middle: NodeId) -> Result<(), UiError> {
    let brand = view.ui.add(
        middle,
        Flex::row().gap(Space::S12).cross(CrossAlign::Center),
    )?;
    view.ui.add(
        brand,
        Brick::new(
            BrickKind::Art(Picture::Mark),
            Label::key("brand.label.mark"),
        ),
    )?;
    view.ui.add(
        brand,
        Text::new(Label::key("brand.product"))
            .spec(TextSpec::new(TypeSize::S20).weight(Weight::Semibold)),
    )?;
    Ok(())
}

fn cover(
    view: &mut View,
    middle: NodeId,
    s: &LockState,
    t: Option<LocalTime>,
    tr: &Translator,
) -> Result<(), UiError> {
    product_line(view, middle)?;
    let clock = view
        .ui
        .add(middle, Flex::column().cross(CrossAlign::Center))?;
    if let Some(t) = t {
        let time = clock_text(u16::from(t.hour) * 60 + u16::from(t.minute), tr);
        let big = TextSpec::new(TypeSize::S28).weight(Weight::Bold);
        let big = TextSpec {
            role: FontRole::Title,
            ..big
        };
        view.ui.add(
            clock,
            Text::new(Label::data(&time))
                .spec(big)
                .align(TextAlign::Center),
        )?;
        let (date, hijri) = time::lock_lines(t, tr);
        view.ui.add(
            clock,
            Text::new(Label::data(&date)).spec(TextSpec::new(TypeSize::S17)),
        )?;
        let small = Text::new(Label::data(&hijri)).spec(TextSpec::new(TypeSize::S13));
        view.ui.add(clock, small.color(ColorRole::TextMuted))?;
    }
    cover_user(view, middle, s)?;
    let unlock = Button::new(Label::key("lock.unlock"))
        .variant(ButtonVariant::Primary)
        .icon(IconId::Lock);
    let id = view.ui.add(middle, unlock)?;
    view.mark(id, Target::Unlock);
    let _ = view.ui.focus(id);
    waiting_notes(view, middle, s, tr)?;
    media_card(view, middle, s)
}

/// The cover's person (UI plan §3.4): picture and name under the clock, so that one sees
/// whose screen it is before signing in; nothing while the session's user is unknown.
fn cover_user(view: &mut View, middle: NodeId, s: &LockState) -> Result<(), UiError> {
    let Some(user) = s.user.as_ref() else {
        return Ok(());
    };
    let who = view
        .ui
        .add(middle, Flex::row().gap(Space::S8).cross(CrossAlign::Center))?;
    view.ui
        .add(who, Icon::new(IconId::User).color(ColorRole::TextMuted))?;
    let strong = TextSpec::new(TypeSize::S17).weight(Weight::Semibold);
    view.ui
        .add(who, Text::new(Label::data(&user.display_name)).spec(strong))?;
    Ok(())
}

/// Per app how many notifications wait; the newest one's text only where the person allows it
/// (`notifications.lock_screen.show_content`, off by default: DESKTOP-SPEC §5.3).
fn waiting_notes(
    view: &mut View,
    middle: NodeId,
    s: &LockState,
    tr: &Translator,
) -> Result<(), UiError> {
    for waiting in s.notes.iter().take(4) {
        let card = Card {
            flex: Flex::row()
                .gap(Space::S12)
                .cross(CrossAlign::Center)
                .padding(Padding::symmetric(Space::S16, Space::S12)),
            floating: false,
            raised: false,
            tone: CardTone::Plain,
        };
        let width = fitting(view, CARD_WIDTH);
        let card = view.ui.add_sized(middle, card, Sizing::width(width))?;
        // The lock screen has no launcher catalog: the system and base apps keep their
        // name and icon, any other app reads "App" – never its id (R5).
        let (icon, label) = crate::model::apps::named(&[], &waiting.app_id);
        view.ui
            .add(card, Icon::new(icon).color(ColorRole::TextMuted))?;
        let texts = view.ui.add_sized(card, Flex::column(), Sizing::grow(1))?;
        let name = TextSpec::new(TypeSize::S15).weight(Weight::Semibold);
        view.ui.add(texts, Text::new(label).spec(name))?;
        for label in note_lines(waiting, tr) {
            let spec = TextSpec::new(TypeSize::S13).overflow(Overflow::Lines(2));
            let line = Text::new(label).spec(spec).color(ColorRole::TextMuted);
            view.ui.add(texts, line)?;
        }
    }
    Ok(())
}

/// The lines below the app's name: the newest notification's title and text, or only how many
/// there are.
fn note_lines(waiting: &Waiting, tr: &Translator) -> Vec<Label> {
    let n = i64::try_from(waiting.count).unwrap_or(i64::MAX);
    let Some((title, body)) = &waiting.newest else {
        return vec![Label::key_count("lock.notes_hidden", "count", n)];
    };
    let mut lines = vec![label_of(title, tr)];
    match body {
        Body::Empty => {}
        Body::Localized(text) => lines.push(label_of(text, tr)),
        Body::Verbatim(text) => lines.push(Label::data(text)),
    }
    if waiting.count > 1 {
        lines.push(Label::key_count("lock.notes_count", "count", n));
    }
    lines
}

fn error_label(s: &LockState, now: u64, tr: &Translator) -> Option<Label> {
    let wait = s.wait_ms(now);
    match s.error? {
        SignInError::Wrong if wait > 0 => {
            let secs = wait.div_ceil(1000).to_string();
            Some(Label::key_with("lock.error.wait", &[("seconds", &secs)]))
        }
        SignInError::Wrong => Some(Label::key("lock.error.wrong")),
        SignInError::Unavailable => Some(Label::key("lock.error.unavailable")),
        SignInError::NoService => Some(Label::key("lock.error.no_service")),
        SignInError::NoUser => Some(Label::key("lock.error.no_user")),
        SignInError::OtherUser => Some(Label::key("lock.error.other_user")),
        SignInError::Files => Some(Label::key("lock.error.files")),
        SignInError::OutsideHours => Some(Label::key_with(
            "lock.error.outside_hours",
            &[
                ("from", &clock_text(s.prefs.from_min, tr)),
                ("until", &clock_text(s.prefs.until_min, tr)),
            ],
        )),
    }
}

/// "Ultar OS" with the mark, then the accounts (several) or the one user's picture and
/// name; returns that name. Where the accounts are not listed, the field for the name.
fn heading(view: &mut View, middle: NodeId, s: &LockState) -> Result<String, UiError> {
    let brand = view.ui.add(
        middle,
        Flex::row().gap(Space::S12).cross(CrossAlign::Center),
    )?;
    view.ui.add(
        brand,
        Brick::new(
            BrickKind::Mark {
                points: ultar_brand::mark::SCREEN_SIZE as u16,
            },
            Label::key("brand.label.mark"),
        ),
    )?;
    // docs/referenz/MARKE.md §3: the product name beside the mark, weight 600.
    let title = TextSpec {
        role: FontRole::Title,
        ..TextSpec::new(TypeSize::S20).weight(Weight::Semibold)
    };
    view.ui
        .add(brand, Text::new(Label::key("brand.product")).spec(title))?;
    let name = s
        .user
        .as_ref()
        .map_or(String::new(), |u| u.display_name.clone());
    if s.asks_name() {
        let field = TextField::new(Label::key("lock.name")).labelled();
        let width = Sizing::width(fitting(view, FIELD_WIDTH));
        let field = view.ui.add_sized(middle, field.max_len(MAX_NAME), width)?;
        view.mark(field, Target::AccountName);
        view.ui.set_disabled(field, s.busy())?;
        return Ok(String::new());
    }
    if s.offers_people() {
        users(view, middle, s)?;
    } else {
        let who = view.ui.add(
            middle,
            Flex::column().gap(Space::S8).cross(CrossAlign::Center),
        )?;
        view.ui.add(
            who,
            Brick::new(BrickKind::Avatar, Label::key("lock.user_picture")),
        )?;
        let strong = TextSpec::new(TypeSize::S17).weight(Weight::Semibold);
        view.ui
            .add(who, Text::new(Label::data(&name)).spec(strong))?;
        if s.others_wait() {
            let others = Label::key_with("lock.others_wait", &[("user", &name)]);
            let others = Text::new(others).spec(TextSpec::new(TypeSize::S13));
            view.ui.add(who, others.color(ColorRole::TextMuted))?;
        }
    }
    Ok(name)
}

fn sign_in(view: &mut View, middle: NodeId, s: &LockState, now: u64) -> Result<(), UiError> {
    let name = heading(view, middle, s)?;
    let label = match (s.method, s.asks_name()) {
        (Method::Password, false) => Label::key_with("lock.password", &[("user", &name)]),
        (Method::Pin, false) => Label::key_with("lock.pin", &[("user", &name)]),
        (Method::Password, true) => Label::key("lock.password.hint"),
        (Method::Pin, true) => Label::key("lock.pin.hint"),
    };
    // Boards Login, LockedOthers: the show button stands beside the field.
    let field = TextField::password(label)
        .labelled()
        .eye_beside()
        .max_len(ultar_bus::messages::auth::MAX_SECRET);
    let field = view
        .ui
        .add_sized(middle, field, Sizing::width(fitting(view, FIELD_WIDTH)))?;
    view.mark(field, Target::Password);
    let busy = s.busy() || s.wait_ms(now) > 0 || s.user.is_none();
    view.ui.set_disabled(field, busy)?;
    let error = error_label(s, now, view.ui.translator());
    view.ui.set_error(field, error)?;
    if !busy {
        let first = view.node(&Target::AccountName).unwrap_or(field);
        view.ui.focus(first)?;
    }
    if s.caps_lock {
        let hint = InfoBar::new(Tone::Warning, Label::key("lock.caps_lock"));
        view.ui
            .add_sized(middle, hint, Sizing::width(FIELD_WIDTH))?;
    }
    let submit = Button::new(Label::key("lock.submit")).variant(ButtonVariant::Primary);
    let submit = view.ui.add(middle, submit)?;
    view.mark(submit, Target::Submit);
    // while it works it turns in full colour (board LoginOpening); a second press does nothing
    view.ui.set_disabled(submit, busy && !s.busy())?;
    view.ui.set_loading(submit, s.busy())?;
    if s.stage == Stage::Opening {
        // the files are put in place; after a change of persons that waits for apps that save
        let opening = Text::new(Label::key("lock.opening")).spec(TextSpec::new(TypeSize::S13));
        view.ui.add(middle, opening.color(ColorRole::TextMuted))?;
    }
    if s.offers_pin() {
        let other = match s.method {
            Method::Password => "lock.use_pin",
            Method::Pin => "lock.use_password",
        };
        let method = Button::new(Label::key(other)).variant(ButtonVariant::Quiet);
        let method = view.ui.add(middle, method)?;
        view.mark(method, Target::Method);
    }
    Ok(())
}

/// Board Login: the accounts as cards; the one signing in is chosen, a click on another
/// chooses that person (login.user: the session service learns who signed in).
fn users(view: &mut View, middle: NodeId, s: &LockState) -> Result<(), UiError> {
    let row = Flex::row().gap(Space::S12);
    let row = if s.users.len() > CARDS_IN_ROW {
        let width = Sizing::width(fitting(view, CARDS_WIDTH));
        let rows = row.wrap().main(MainAlign::Center);
        view.ui.add_sized(middle, rows, width)?
    } else {
        view.ui.add(middle, row)?
    };
    let own = s.user.as_ref().map(|u| u.name.as_str());
    for (i, u) in s.users.iter().take(MAX_USER_CARDS).enumerate() {
        let chosen = Some(u.name.as_str()) == own;
        let card = view.ui.add(
            row,
            Brick::new(BrickKind::UserCard { chosen }, Label::data(&u.display_name)),
        )?;
        view.mark(card, Target::User(i));
    }
    Ok(())
}

fn bottom(view: &mut View, root: NodeId, s: &LockState) -> Result<(), UiError> {
    if s.stage != Stage::Cover {
        return sign_in_tools(view, root, s);
    }
    let maker = view.ui.add(root, Flex::row().main(MainAlign::Center))?;
    view.ui.add(
        maker,
        Brick::new(
            BrickKind::Logo {
                width: COVER_LOGO,
                quiet: false,
            },
            Label::key("brand.label.logo"),
        ),
    )?;
    let row = view.ui.add(
        root,
        Flex::row()
            .main(MainAlign::SpaceBetween)
            .cross(CrossAlign::Center),
    )?;
    let sos = Button::new(Label::key("lock.emergency")).icon(IconId::Sos);
    let sos = view.ui.add(row, sos)?;
    view.mark(sos, Target::Emergency);
    // emergency.on_lock_screen: the person switches the button on in Settings.
    if !s.prefs.emergency_on {
        view.ui.set_disabled(sos, true)?;
        view.ui
            .set_tooltip(sos, Some(Label::key("lock.reason.emergency_off")))?;
    }
    // "Encrypted · start chain checked" only when the system proved both (S25).
    if s.svc.secured {
        let line = Text::new(Label::key("desk.lock.secured"))
            .spec(TextSpec::new(TypeSize::S13))
            .color(ColorRole::Protected);
        let line = view.ui.add(row, line)?;
        view.mark(line, Target::LockSecured);
    }
    // "SSH access on" while the developer access's switch is on (OFFEN-PLAN 7.6).
    if s.svc.ssh {
        let line = Text::new(Label::key("desk.lock.ssh"))
            .spec(TextSpec::new(TypeSize::S13))
            .color(ColorRole::Warning);
        let line = view.ui.add(row, line)?;
        view.mark(line, Target::LockSsh);
    }
    let off = Button::new(Label::key("lock.power_off")).icon(IconId::Power);
    let off = view.ui.add(row, off)?;
    view.mark(off, Target::EmergencyOff);
    power_gate(view, off, s)?;
    Ok(())
}

/// Board Login: input language, accessibility and power at the end edge.
fn sign_in_tools(view: &mut View, root: NodeId, s: &LockState) -> Result<(), UiError> {
    super::access::menu(view, root, s)?;
    super::power::menu(view, root, s)?;
    let end = view.ui.add(
        root,
        Flex::row()
            .gap(Space::S8)
            .main(MainAlign::End)
            .cross(CrossAlign::Center),
    )?;
    let (names, active) = &s.layouts;
    if names.len() > 1 {
        let current = names.get(usize::from(*active)).cloned().unwrap_or_default();
        let chip = Brick::new(
            BrickKind::Chip,
            Label::key(format!("desk.kbd.short.{current}")),
        )
        .named(Label::key(format!("desk.kbd.name.{current}")));
        let id = view.ui.add(end, chip)?;
        view.mark(id, Target::Keyboard);
    }
    super::access::button(view, end, s)?;
    let power = view.ui.add(
        end,
        IconButton::new(IconId::Power, Label::key("desk.qs.power")),
    )?;
    view.mark(power, Target::PowerMenu);
    power_gate(view, power, s)?;
    Ok(())
}

/// lock.media: what plays (title, artist) and its three buttons, from `media.state`;
/// absent while nothing plays.
fn media_card(view: &mut View, parent: NodeId, s: &LockState) -> Result<(), UiError> {
    let Some((title, artist, playing, back, on)) = &s.svc.media else {
        return Ok(());
    };
    let flex = Flex::row()
        .gap(Space::S12)
        .cross(CrossAlign::Center)
        .padding(Padding::symmetric(Space::S16, Space::S12));
    let card = Card::padded().flex(flex);
    let width = fitting(view, CARD_WIDTH);
    let card = view.ui.add_sized(parent, card, Sizing::width(width))?;
    let texts = view
        .ui
        .add_sized(card, Flex::column().gap(Space::S4), Sizing::grow(1))?;
    let spec = TextSpec::new(TypeSize::S15).weight(Weight::Semibold);
    view.ui
        .add(texts, Text::new(Label::data(title)).spec(spec))?;
    let small = Text::new(Label::data(artist)).spec(TextSpec::new(TypeSize::S13));
    view.ui.add(texts, small.color(ColorRole::TextMuted))?;
    let play = if *playing {
        (IconId::Pause, "lock.media.pause")
    } else {
        (IconId::Play, "lock.media.play")
    };
    let buttons = [
        (IconId::Prev, "lock.media.prev", *back),
        (play.0, play.1, true),
        (IconId::Next, "lock.media.next", *on),
    ];
    for (i, (icon, key, can)) in buttons.into_iter().enumerate() {
        let id = view.ui.add(card, IconButton::new(icon, Label::key(key)))?;
        view.mark(id, Target::Media(i as u8));
        view.ui.set_disabled(id, !can)?;
    }
    Ok(())
}

/// lock.power: enabled when the power service can switch the device off.
pub(super) fn power_gate(view: &mut View, id: NodeId, s: &LockState) -> Result<(), UiError> {
    if !s.svc.power_off {
        view.ui.set_disabled(id, true)?;
        view.ui
            .set_tooltip(id, Some(Label::key("lock.reason.no_power")))?;
    }
    Ok(())
}
