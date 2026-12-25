//! Signing out on the phone (OFFEN-PLAN 1.6, `docs/archiv/architecture/adr-personen.md`): one person at a
//! time, so the person's apps end – the open ones are named first; whoever signs in next gets a
//! phone shell of their own. And the sign-in's choice of people.

mod common;

use common::*;
use ultar_bus::messages::auth::UserInfo;
use ultar_lock_core::{LockState, Stage};
use ultar_mobile::click::Click;
use ultar_mobile::model::{Mobile, Screen};
use ultar_mobile::view::{build_lock, lock::Cover, Built};
use ultar_mobile::{Effect, MobileApp};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::widgets::Label;
use ultar_ui::Lang;

/// The quick settings with the power menu open; `accounts` people have an account.
fn menu(accounts: usize, open: bool, lang: Lang) -> MobileApp {
    let mut m: Mobile = sample(false);
    m.status.session.front = Some(Some("anas".into()));
    m.status.session.accounts = accounts;
    if !open {
        m.windows.clear();
    }
    m.go(Screen::Quick);
    let mut a = app(lang, ThemeKind::Dark, m);
    tap(&mut a, &Click::Power);
    a
}

#[test]
fn signing_out_is_offered_where_somebody_else_has_an_account() {
    assert!(menu(1, false, Lang::En)
        .built()
        .node(&Click::SignOut)
        .is_none());
    let mut a = menu(2, false, Lang::En);
    assert_eq!(tap(&mut a, &Click::SignOut), vec![Effect::SignOut]);
    assert!(!a.model.power_menu, "with no app open nobody is asked");
}

#[test]
fn the_open_apps_are_named_before_they_end() {
    use ultar_mobile::model::Window;
    for lang in [Lang::Ar, Lang::De, Lang::En] {
        let mut a = menu(2, true, lang);
        a.model.windows = ["org.ultar.files", "org.ultar.browser", "org.ultar.files"]
            .iter()
            .zip(1..)
            .map(|(app, id)| Window {
                id,
                app: (*app).into(),
                title: String::new(),
                minimized: false,
                focused: false,
                waiting: false,
            })
            .collect();
        assert!(tap(&mut a, &Click::SignOut).is_empty(), "asked first");
        assert!(a.model.power_menu && a.model.status.session.asks);
        dump(
            &mut a,
            &format!("personen-abmelden-{lang:?}").to_lowercase(),
        );
        assert_eq!(ultar_mobile::model::session::open_apps(&a.model).len(), 2);
        // staying
        assert!(tap(&mut a, &Click::PowerCancel).is_empty());
        assert!(!a.model.power_menu && !a.model.status.session.asks);
        tap(&mut a, &Click::Power);
        tap(&mut a, &Click::SignOut);
        assert_eq!(tap(&mut a, &Click::SignOut), vec![Effect::SignOut]);
        assert!(!a.model.power_menu && !a.model.status.session.asks);
    }
}

/// The phone lock's sign-in for `s` and all it says (`ULTAR_MOBILE_OUT=<dir>` keeps the picture
/// as `name`).
fn sign_in_of(s: &LockState, lang: Lang, name: &str) -> (Built, Vec<Label>) {
    let apps = ultar_mobile::model::apps::system_apps();
    let m = sample(true);
    let cover = Cover {
        now: m.now,
        waiting: Vec::new(),
        torch: None,
        apps: &apps,
        camera: false,
        emergency: false,
        secure: false,
        ssh: false,
    };
    let mut a = app(lang, ThemeKind::Dark, m.clone());
    let built = build_lock(a.ui(), s, &cover, &m, 0).unwrap();
    dump(&mut a, name);
    let said = a.ui().a11y_tree().into_iter().filter_map(|n| n.name);
    (built, said.collect())
}

fn person(name: &str) -> UserInfo {
    UserInfo {
        name: name.into(),
        display_name: name.into(),
        has_pin: false,
        admin: name == "anas",
    }
}

/// Nobody signed in: the others stand under the chosen one, and the button signs in. A locked
/// session is its owner's: nobody else is offered, and the button unlocks it.
#[test]
fn the_sign_in_offers_the_people_only_while_nobody_is_signed_in() {
    let mut s = LockState {
        users: vec![person("anas"), person("leila")],
        ..LockState::default()
    };
    s.locked();
    s.next_person("anas");
    let offered = |s: &LockState, i: usize| {
        let (built, said) = sign_in_of(s, Lang::Ar, "personen-anmelden");
        assert!(said.contains(&Label::key("mobile.signin.enter")));
        built.node(&Click::SignInUser(i)).is_some()
    };
    assert_eq!(s.user.as_ref().map(|u| u.name.as_str()), Some("leila"));
    assert!(offered(&s, 0) && !offered(&s, 1), "leila is chosen already");
    assert!(s.choose_user(0));
    assert!(!offered(&s, 0) && offered(&s, 1));
    s.owner = Some("anas".into());
    let (locked, said) = sign_in_of(&s, Lang::Ar, "personen-gesperrt");
    for i in 0..2 {
        assert!(locked.node(&Click::SignInUser(i)).is_none());
    }
    assert!(said.contains(&Label::key("mobile.signin.submit")));
    // back to the cover
    assert!(locked.node(&Click::SignInBack).is_some());
    s.back();
    assert_eq!(s.stage, Stage::Cover);
}
