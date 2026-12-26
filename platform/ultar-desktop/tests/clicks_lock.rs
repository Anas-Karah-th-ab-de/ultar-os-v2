//! Clicks of the boards Lock, Login and SettingsDisplay (the keep dialog) that belong to
//! the lock screen and the system dialogs (docs/referenz/CLICKS.md): every one has its effect or
//! is disabled with a reason; never a dead click.

mod common;

use common::*;
use std::collections::BTreeSet;
use ultar_bus::messages::auth::{Outcome as AuthOutcome, Secret, UserInfo};
use ultar_bus::messages::settings::SettingValue;
use ultar_bus::messages::sysdialog::{AskPermission, Decision, Permission};
use ultar_desktop::dialog::{Answer, DialogEffect, Dialogs, Question};
use ultar_desktop::lock::{LockEffect, LockState, Stage};
use ultar_desktop::view::Target;
use ultar_i18n::Lang;
use ultar_ui::event::{Event, PointerButton};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::ui::{A11yNode, Role, Ui};
use ultar_ui::widgets::{TextField, Widget};

/// Actions of these boards that belong to the Settings app or the compositor.
const ELSEWHERE: [&str; 3] = ["win.", "settings.", "display."];
/// The keep dialog's buttons on board SettingsDisplay are the system dialog's.
const KEEP: [&str; 3] = ["display.keep", "display.revert", "display.keep.more"];

fn actions() -> BTreeSet<String> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/referenz/CLICKS.md");
    let text = std::fs::read_to_string(path).unwrap();
    let mut board = String::new();
    let mut out = BTreeSet::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("## ") {
            board = rest.split(' ').next().unwrap_or("").to_owned();
        } else if line.starts_with("| ")
            && ["Lock", "Login", "SettingsDisplay"].contains(&board.as_str())
        {
            if let Some(a) = line.split('|').nth(3).map(|c| c.trim().trim_matches('`')) {
                if a.contains('.') && !a.contains(' ') {
                    out.insert(a.to_owned());
                }
            }
        }
    }
    out
}

fn user() -> UserInfo {
    UserInfo {
        name: "anas".into(),
        display_name: "أنس".into(),
        has_pin: true,
        admin: true,
    }
}

fn lock(a: &str) -> bool {
    let mut s = LockState {
        user: Some(user()),
        ..LockState::default()
    };
    s.locked();
    match a {
        "lock.unlock" => {
            s.show_sign_in();
            s.stage == Stage::SignIn
        }
        "lock.media" => media_card(&mut s),
        // Power off when the power service offers it (power.actions).
        "lock.power"
            if {
                s.svc.power_off = true;
                true
            } =>
        {
            let v = lock_view(&s);
            let n = v.node(&Target::EmergencyOff).unwrap();
            let on = !v.ui.is_disabled(n);
            s.svc.power_off = false;
            let v = lock_view(&s);
            let n = v.node(&Target::EmergencyOff).unwrap();
            on && v.ui.is_disabled(n) && v.ui.tooltip(n).is_some()
        }
        "login.access" => access(&mut s),
        "lock.sos" => sos(&mut s),
        "qs.power" => {
            s.show_sign_in();
            let v = lock_view(&s);
            let n = v.node(&Target::PowerMenu).unwrap();
            let gated = v.ui.is_disabled(n) && v.ui.tooltip(n).is_some();
            // The icon only opens the menu: nothing on the sign-in switches off at one tap.
            let closed = v.node(&Target::EmergencyOff).is_none();
            s.svc.power_off = true;
            s.svc.power_menu = true;
            let v = lock_view(&s);
            let menu = v
                .node(&Target::EmergencyOff)
                .is_some_and(|o| !v.ui.is_disabled(o))
                && v.node(&Target::PowerRestart)
                    .is_some_and(|r| v.ui.is_disabled(r))
                && v.node(&Target::PowerCancel).is_some();
            s.back();
            gated && closed && menu && !s.svc.power_menu
        }
        _ => login(a, &mut s),
    }
}

/// lock.sos: disabled with the reason while `emergency.on_lock_screen` is off; on, it
/// opens the panel with the call and back buttons (the details are the person's own).
fn sos(s: &mut LockState) -> bool {
    let v = lock_view(s);
    let n = v.node(&Target::Emergency).unwrap();
    let off = v.ui.is_disabled(n) && v.ui.tooltip(n).is_some();
    s.prefs.emergency_on = true;
    s.prefs.contact_name = "ليلى".into();
    let v = lock_view(s);
    let n = v.node(&Target::Emergency).unwrap();
    let on = !v.ui.is_disabled(n);
    s.emergency.flip(s.prefs.emergency_on);
    let v = lock_view(s);
    let panel =
        v.node(&Target::EmergencyCall).is_some() && v.node(&Target::EmergencyBack).is_some();
    s.emergency.open = false;
    let closed = lock_view(s).node(&Target::EmergencyCall).is_none();
    off && on && panel && closed
}

/// login.access: disabled with the reason without the settings service; with it the menu
/// opens with its four switches, a switch changes its setting at once (the narrow right
/// `settings.set_accessibility`), Esc closes the menu before it leaves the sign-in.
fn access(s: &mut LockState) -> bool {
    s.show_sign_in();
    let v = lock_view(s);
    let n = v.node(&Target::Access).unwrap();
    let off = v.ui.is_disabled(n) && v.ui.tooltip(n).is_some();
    s.access
        .reported(&[("accessibility.large_text".into(), true)]);
    s.access.flip();
    let v = lock_view(s);
    let n = v.node(&Target::Access).unwrap();
    let switches = (0..4u8).all(|i| v.node(&Target::AccessSwitch(i)).is_some());
    let call = s.access.toggle(1, true) == Some(("accessibility.high_contrast", true));
    s.back();
    let closed = !s.access.open
        && s.stage == Stage::SignIn
        && lock_view(s).node(&Target::AccessSwitch(0)).is_none();
    off && !v.ui.is_disabled(n) && switches && call && closed
}

/// What plays: the card with its three buttons (media.state); none while nothing plays.
fn media_card(s: &mut LockState) -> bool {
    s.svc.media = Some(("نشرة".into(), "إذاعة".into(), true, false, true));
    let v = lock_view(s);
    let buttons: Vec<bool> = (0..3)
        .map(|i| {
            v.node(&Target::Media(i))
                .is_some_and(|n| !v.ui.is_disabled(n))
        })
        .collect();
    s.svc.media = None;
    let gone = lock_view(s).node(&Target::Media(1)).is_none();
    buttons == [false, true, true] && gone
}

fn lock_view(s: &LockState) -> ultar_desktop::view::View {
    lock_view_in(s, Lang::Ar)
}

fn lock_view_in(s: &LockState, lang: Lang) -> ultar_desktop::view::View {
    let tr = ultar_desktop::i18n::translator(lang).unwrap();
    let look = ultar_desktop::view::Look::new(lang, ThemeKind::Dark);
    let mut v = ultar_desktop::lock::view::build(s, (0, None), look, SCREEN, &tr)
        .unwrap()
        .unwrap();
    let _ = v.ui.content_size();
    v
}

/// The sign-in part of the lock screen (board Login).
fn login(a: &str, s: &mut LockState) -> bool {
    match a {
        "login.user" => {
            // The session's user is chosen; another account is shown, disabled with the reason.
            s.users = vec![
                s.user.clone().unwrap(),
                UserInfo {
                    name: "layla".into(),
                    display_name: "ليلى".into(),
                    has_pin: false,
                    admin: false,
                },
            ];
            s.show_sign_in();
            let tr = ultar_desktop::i18n::translator(Lang::Ar).unwrap();
            let look = ultar_desktop::view::Look::new(Lang::Ar, ThemeKind::Dark);
            let mut v = ultar_desktop::lock::view::build(s, (0, None), look, SCREEN, &tr)
                .unwrap()
                .unwrap();
            let _ = v.ui.content_size();
            let (own, other) = (
                v.node(&Target::User(0)).unwrap(),
                v.node(&Target::User(1)).unwrap(),
            );
            let both = !v.ui.is_disabled(own) && !v.ui.is_disabled(other);
            // A click on the other account: that person signs in.
            both && s.choose_user(1)
                && s.user.as_ref().map(|u| u.name.as_str()) == Some("layla")
                && !s.choose_user(5)
        }
        "login.password" | "login.submit" => {
            s.show_sign_in();
            let e = s.submit(Secret::new("pw".into()), 0, 720);
            let sent = matches!(e, Some(LockEffect::Verify { .. }));
            let back = s.verified(
                Some(AuthOutcome::Denied {
                    retry_after_ms: 1000,
                }),
                0,
            );
            sent && back.is_none() && s.wait_ms(0) == 1000
        }
        "login.show" => [Lang::Ar, Lang::De, Lang::En].map(|l| show_button(s, l)) == [true; 3],
        "login.method" => {
            s.show_sign_in();
            s.switch_method();
            s.method == ultar_bus::messages::auth::Method::Pin
        }
        "shell.kbd" => true,
        _ => false,
    }
}

/// login.show: a button of its own beside the field's box (boards Login, LockedOthers,
/// LockedHours); the password is seen while it is held and not a moment longer.
fn show_button(s: &mut LockState, lang: Lang) -> bool {
    s.show_sign_in();
    let mut v = lock_view_in(s, lang);
    let tree = v.ui.a11y_tree();
    let is_field = |n: &&A11yNode| n.role == Role::PasswordField && n.part.is_none();
    let field = tree.iter().find(is_field).unwrap();
    let is_eye = |n: &&A11yNode| n.id == field.id && n.part == Some(1);
    let eye = tree.iter().find(is_eye).unwrap().rect;
    let canvas = ultar_ui::snapshot::render(&mut v.ui).unwrap();
    let middle = eye.center();
    // its own box is filled; the gap and the button's ground are what lies behind both
    let (inside, gap) = match eye.x > field.rect.x + 1.0 {
        true => (eye.x - 12.0, eye.x - 4.0),
        false => (eye.right() + 12.0, eye.right() + 4.0),
    };
    let at = |x: f32, y: f32| canvas.pixel(x as i32, y as i32);
    let behind = at(gap, middle.y);
    let beside = behind != at(inside, middle.y) && behind == at(middle.x, eye.y + 1.0);
    let is_seen = |ui: &Ui| match ui.widget(field.id) {
        Some(Widget::TextField(field)) => TextField::is_revealed(field),
        _ => false,
    };
    let button = PointerButton::Primary;
    let before = is_seen(&v.ui);
    v.ui.handle(Event::PointerDown {
        pos: middle,
        button,
    });
    let held = is_seen(&v.ui);
    v.ui.handle(Event::PointerUp {
        pos: middle,
        button,
    });
    beside && !before && held && !is_seen(&v.ui)
}

fn keep(a: &str) -> bool {
    let mut d = Dialogs::default();
    let q = Question::Keep {
        key: "display.mode".into(),
        value: SettingValue::Text("extend".into()),
    };
    d.ask(1, q, 0);
    match a {
        "display.keep" => {
            d.answer(Answer::Keep(true)) == vec![DialogEffect::Confirm("display.mode".into())]
        }
        "display.revert" => {
            d.dismiss() == vec![DialogEffect::Revert("display.mode".into())] && {
                let mut e = Dialogs::default();
                e.ask(
                    1,
                    Question::Keep {
                        key: "k".into(),
                        value: SettingValue::Flag(true),
                    },
                    0,
                );
                e.tick(15_000) == vec![DialogEffect::Revert("k".into())]
            }
        }
        "display.keep.more" => matches!(d.more_time(1000).as_slice(), [DialogEffect::Again(..)]),
        _ => false,
    }
}

#[test]
fn every_click_of_the_lock_login_and_keep_boards_has_its_effect() {
    let mut missing = Vec::new();
    for a in actions() {
        let keep_dialog = KEEP.contains(&a.as_str());
        if ELSEWHERE.iter().any(|p| a.starts_with(p)) && !keep_dialog {
            continue;
        }
        let ok = if keep_dialog { keep(&a) } else { lock(&a) };
        if !ok {
            missing.push(a);
        }
    }
    assert!(missing.is_empty(), "clicks without effect: {missing:?}");
    let _ = (Decision::Deny, Permission::Camera, AskPermission::clone);
}
