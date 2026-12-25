//! Signing out and switching users end the person's apps (OFFEN-PLAN 1.6): the shell names the
//! open ones and asks first (board LeaveSession, draft of wave 4).

mod common;

use common::shots::*;
use common::*;
use ultar_bus::messages::auth::UserInfo;
use ultar_bus::messages::session::{SessionOutcome, SessionState};
use ultar_desktop::lock::{view, LockState};
use ultar_desktop::model::services::Call;
use ultar_desktop::model::state::Leaving;
use ultar_desktop::model::{Desktop, Open};
use ultar_desktop::shell::{open_menu, Effect, Outcome};
use ultar_desktop::view::{Look, Target};
use ultar_i18n::Lang;
use ultar_ui::event::Key;
use ultar_ui::geom::Size;
use ultar_ui::tokens::ThemeKind;

const SIGN_OUT: u32 = 203;
const SWITCH_USER: u32 = 204;

fn desktop(lang: Lang, theme: ThemeKind) -> Desktop {
    let mut d = board_desktop(lang, theme);
    d.svc.power.session = Some(SessionState {
        user: Some("anas".into()),
        signed_in: vec!["anas".into()],
    });
    d.svc.power.accounts = 2;
    d
}

fn harness(lang: Lang) -> Harness {
    Harness::with(desktop(lang, ThemeKind::Dark), lang, ThemeKind::Dark)
}

fn choose(h: &mut Harness, item: u32) {
    h.shell.d.open = Open::PowerMenu;
    let out = h.shell.on_menu(item);
    h.apply(out);
}

/// Every text the open popup shows.
fn texts(h: &mut Harness) -> Vec<String> {
    let popup = h.popup.as_mut().unwrap();
    let tree = popup.view.ui.a11y_tree();
    let names = tree.iter().filter_map(|n| n.name.clone());
    names.map(|l| l.resolve(&h.shell.tr).into_owned()).collect()
}

#[test]
fn the_open_apps_are_named_before_they_end() {
    for (item, how, call) in [
        (SIGN_OUT, Leaving::SignOut, Call::SignOut),
        (SWITCH_USER, Leaving::SwitchUser, Call::SwitchUser),
    ] {
        let mut h = harness(Lang::En);
        choose(&mut h, item);
        assert_eq!(h.shell.d.open, Open::Leave(how));
        assert!(h.take().is_empty(), "nothing happens before the answer");
        let shown = texts(&mut h);
        for app in ["Files", "Terminal"] {
            assert!(shown.iter().any(|t| t == app), "{app}: {shown:?}");
        }
        // staying: nothing ends
        h.click_popup(Target::LeaveCancel);
        assert!(h.take().is_empty() && h.popup.is_none());
        choose(&mut h, item);
        h.click_popup(Target::LeaveConfirm);
        assert_eq!(h.take(), vec![Effect::Service(call.clone())]);
        assert!(h.popup.is_none(), "the question is gone");
        // with no app open nobody is asked
        h.shell.d.windows.clear();
        choose(&mut h, item);
        assert_eq!(h.take(), vec![Effect::Service(call)]);
    }
}

#[test]
fn escape_stays_and_the_safe_answer_has_the_focus() {
    let mut h = harness(Lang::De);
    choose(&mut h, SIGN_OUT);
    let popup = h.popup.as_ref().unwrap();
    let cancel = popup.view.node(&Target::LeaveCancel);
    assert!(cancel.is_some() && popup.view.ui.focused() == cancel);
    let out = h.shell.on_popup_key(&Key::Escape, None);
    h.apply(out);
    assert_eq!(h.shell.d.open, Open::None);
    assert!(h.take().is_empty());
}

#[test]
fn many_apps_are_counted_and_one_window_or_five_name_an_app_once() {
    let mut h = harness(Lang::En);
    let apps = [
        "calendar", "contacts", "mail", "media", "images", "notes", "browser",
    ];
    for (i, app) in apps.iter().enumerate() {
        let id = 10 + i as u32;
        let app = format!("org.ultar.{app}");
        h.shell.d.windows.push(window(id, &app, "a", false));
        h.shell.d.windows.push(window(id + 50, &app, "b", false));
    }
    choose(&mut h, SIGN_OUT);
    let shown = texts(&mut h);
    let more: Vec<_> = shown.iter().filter(|t| t.contains("more app")).collect();
    assert_eq!(more, ["and 3 more apps"], "{shown:?}");
}

/// Nobody else has an account: switching leads nowhere, so it cannot be chosen.
#[test]
fn switching_needs_a_second_account() {
    for (accounts, enabled) in [(0, false), (1, false), (2, true)] {
        let mut h = harness(Lang::Ar);
        h.shell.d.svc.power.accounts = accounts;
        h.shell.d.open = Open::PowerMenu;
        h.apply(Outcome::surfaces());
        let (_, menu) = open_menu(&h.shell).unwrap();
        let item = menu.items.iter().find(|i| i.id == SWITCH_USER).unwrap();
        assert_eq!(!item.disabled, enabled, "{accounts}");
    }
}

/// Right to left the buttons stand on the left; every text is there in every language.
#[test]
fn the_question_in_three_languages() {
    for lang in [Lang::Ar, Lang::De, Lang::En] {
        let mut h = harness(lang);
        choose(&mut h, SWITCH_USER);
        let popup = h.popup.as_ref().unwrap();
        let x = |t: &Target| {
            let node = popup.view.node(t).unwrap();
            popup.view.ui.rect(node).unwrap().x
        };
        let (go, cancel) = (x(&Target::LeaveConfirm), x(&Target::LeaveCancel));
        assert_eq!(go < cancel, lang == Lang::Ar, "{lang:?}");
        let shown = texts(&mut h);
        assert!(!shown.iter().any(|t| t.contains("desk.")), "{shown:?}");
    }
}

fn person(name: &str, shown: &str) -> UserInfo {
    UserInfo {
        name: name.into(),
        display_name: shown.into(),
        has_pin: false,
        admin: name == "anas",
    }
}

/// The built question and the sign-in around a change of persons (`ULTAR_SHOTS_DIR=<dir>` keeps
/// the pictures, `ULTAR_UPDATE_SNAPSHOTS=1` writes the references).
#[test]
fn the_question_and_the_sign_in_look_as_designed() {
    let mut problems = Vec::new();
    for (lang, theme) in VARIANTS {
        let mut h = Harness::with(desktop(lang, theme), lang, theme);
        choose(&mut h, SWITCH_USER);
        let popup = h.popup.as_mut().unwrap();
        let mut picture = blank_of(theme, popup.size);
        over(&mut picture, &mut popup.view, popup.size, (0, 0));
        check("leave-question", lang, theme, &picture, &mut problems);

        let tr = ultar_desktop::i18n::translator(lang).unwrap();
        let mut shows = |name: &str, s: &LockState| {
            let look = Look::new(lang, theme);
            let size = Size::new(1024.0, 768.0);
            let v = view::build(s, (0, None), look, size, &tr).unwrap();
            let mut picture = blank_of(theme, size);
            over(&mut picture, &mut v.unwrap(), size, (0, 0));
            check(name, lang, theme, &picture, &mut problems);
        };
        // somebody signed out: the others are offered
        let mut s = LockState {
            users: vec![person("anas", "أنس"), person("leila", "Leila")],
            ..LockState::default()
        };
        s.locked();
        s.next_person("anas");
        shows("signin-next", &s);
        // her password was right: her files are put in place
        s.opens("leila".into());
        shows("signin-opening", &s);
        // that failed
        s.came(Some(SessionOutcome::Files));
        shows("signin-files", &s);
        // her session, locked: the others wait
        let mut s = LockState {
            user: Some(person("leila", "Leila")),
            owner: Some("leila".into()),
            ..s
        };
        s.error = None;
        shows("signin-owner", &s);
        // nobody is signed in, and the accounts are not to be listed
        s.owner = None;
        s.prefs.list_on_login = false;
        shows("signin-name", &s);
    }
    assert!(problems.is_empty(), "{problems:#?}");
}
