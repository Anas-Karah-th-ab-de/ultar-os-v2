//! Signing out on the phone (OFFEN-PLAN 1.6, `docs/archiv/architecture/adr-personen.md`): one person at a
//! time, so the person's apps end – the open ones are named first and then asked one by one, as
//! before a restart and switching off; whoever signs in next gets a phone shell of their own. And
//! the sign-in's choice of people.

mod common;

use common::*;
use ultar_bus::messages::auth::UserInfo;
use ultar_lock_core::{LockState, Stage};
use ultar_mobile::app_leave::{self, look, CLOSE_MS};
use ultar_mobile::click::Click;
use ultar_mobile::model::apps::App;
use ultar_mobile::model::{Mobile, Screen, WinAction, Window};
use ultar_mobile::view::{self, build_lock, lock::Cover, Built, Part};
use ultar_mobile::{Effect, MobileApp};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::ui::{NodeId, Ui};
use ultar_ui::widgets::{Label, Widget};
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
        let close = |id: u32| Effect::Window(id, WinAction::Close);
        let asked = tap(&mut a, &Click::SignOut);
        assert_eq!(asked, [close(1), close(2), close(3)], "nothing ends yet");
        assert!(!a.model.power_menu && !a.model.status.session.asks);
    }
}

/// The line of `sheet` that says `name`: what stands before the name, and the name.
fn line_of(ui: &Ui, sheet: NodeId, name: &Label) -> Option<(NodeId, NodeId)> {
    let is_it = |w: &Widget| matches!(w, Widget::Text(t) if t.label == *name);
    let lines = ui.children(sheet).iter().map(|row| ui.children(*row));
    let mut pairs = lines.filter_map(|line| match line {
        [symbol, text] => Some((*symbol, *text)),
        _ => None,
    });
    pairs.find(|(_, text)| ui.widget(*text).is_some_and(is_it))
}

/// The question before signing out: each app that ends has its symbol before its name, on one
/// line with it.
#[test]
fn the_apps_that_end_are_shown_with_their_symbols() {
    let open = ["org.ultar.files", "org.ultar.browser", "org.ultar.editor"];
    for lang in [Lang::Ar, Lang::De, Lang::En] {
        let mut m = sample(false);
        m.status.session.front = Some(Some("leila".into()));
        m.status.session.accounts = 2;
        m.windows = open
            .iter()
            .zip(1..)
            .map(|(app, id)| window(id, app))
            .collect();
        m.go(Screen::Quick);
        let mut a = app(lang, ThemeKind::Dark, m);
        tap(&mut a, &Click::Power);
        tap(&mut a, &Click::SignOut);
        a.ui().advance_to(10_000);
        let named = ultar_mobile::model::session::open_apps(&a.model);
        let named: Vec<App> = named
            .iter()
            .map(|id| a.model.app(id).unwrap().clone())
            .collect();
        assert_eq!(named.len(), open.len());
        let sheet = a.ui().open_dialog_node().expect("the question");
        for app in named {
            let name = Label::key(app.key.expect("named by the shell"));
            let ui = a.ui();
            let (symbol, text) = line_of(ui, sheet, &name).unwrap_or_else(|| panic!("{name:?}"));
            let is_its = |w: &Widget| matches!(w, Widget::Icon(i) if i.icon == app.icon);
            assert!(ui.widget(symbol).is_some_and(is_its), "{lang}: {name:?}");
            let (s, t) = (ui.rect(symbol).unwrap(), ui.rect(text).unwrap());
            assert!(
                (s.center().y - t.center().y).abs() < 1.0,
                "{lang}: one line"
            );
            let before = match lang == Lang::Ar {
                true => s.x >= t.right(),
                false => s.right() <= t.x,
            };
            assert!(before, "{lang}: {s:?} {t:?}");
        }
    }
}

fn window(id: u32, app: &str) -> Window {
    Window {
        id,
        app: app.into(),
        title: String::new(),
        minimized: true,
        focused: false,
        waiting: false,
    }
}

/// A restart, switching off and signing out: each waits for the apps, shows the ones that stay one
/// after the other, and happens once.
#[test]
fn what_ends_the_apps_waits_for_each_of_them() {
    let shown = |id: u32| vec![Effect::Window(id, WinAction::Activate)];
    for (click, happens) in [
        (Click::PowerRestart, Effect::Restart),
        (Click::PowerOff, Effect::PowerOff),
        (Click::SignOut, Effect::SignOut),
    ] {
        let mut a = menu(2, false, Lang::De);
        a.model.windows = vec![window(4, "org.ultar.files"), window(7, "org.ultar.editor")];
        a.model.now_ms = 50_000;
        a.rebuild().unwrap();
        if click == Click::SignOut {
            tap(&mut a, &click);
        }
        assert_eq!(tap(&mut a, &click).len(), 2, "{click:?}: both are asked");
        let m = &mut a.model;
        assert_eq!((m.screen, m.power_menu), (Screen::Home, false));
        m.now_ms += CLOSE_MS - 1;
        assert!(look(m).is_empty(), "they may close by themselves");
        assert!(app_leave::shown(m).is_none());
        m.now_ms += 1;
        assert_eq!(look(m), shown(7), "the topmost that stays");
        assert!(look(m).is_empty(), "once");
        assert_eq!(app_leave::shown(m).unwrap().1.id, 7);
        m.windows.pop();
        assert_eq!(look(m), shown(4), "then the next, at once");
        // one that opened meanwhile is asked too
        m.windows = vec![window(9, "org.ultar.sheet")];
        let also = Effect::Window(9, WinAction::Close);
        assert_eq!(look(m), [shown(9), vec![also]].concat());
        m.windows.clear();
        assert_eq!(look(m), [happens]);
        assert!(look(m).is_empty() && m.status.session.waiting.is_none());
    }
}

/// The strip names the app that is still open, in every language, fits the narrowest phone and
/// offers both ways; staying ends nothing, "anyway" does.
#[test]
fn the_strip_names_the_app_and_offers_both_ways() {
    use ultar_ui::{audit, paint::PaintEnv, tokens::InputMode, Size};
    for lang in [Lang::Ar, Lang::De, Lang::En] {
        let mut a = menu(2, false, lang);
        a.model.windows = vec![window(1, "org.ultar.editor")];
        a.model.now_ms = 1_000;
        a.rebuild().unwrap();
        tap(&mut a, &Click::PowerOff);
        a.model.now_ms += CLOSE_MS;
        look(&mut a.model);
        for (width, theme) in [(320.0, ThemeKind::Light), (360.0, ThemeKind::Dark)] {
            let env = PaintEnv::new(lang, theme);
            let tr = ultar_mobile::i18n::translator(lang).unwrap();
            let screen = Size::new(width, 640.0);
            let mut ui = Ui::new(env, InputMode::Touch, screen, tr).unwrap();
            let built = view::build(&mut ui, &a.model, Part::Leaving).unwrap();
            let size = ui.content_size();
            assert!(size.w <= width && size.h < 160.0, "{lang:?}: {size:?}");
            ui.set_size(size).unwrap();
            let (canvas, drawn) = audit::record(|| ultar_ui::snapshot::render(&mut ui).unwrap());
            keep(
                &canvas,
                &format!("personen-streifen-{lang:?}-{width}").to_lowercase(),
            );
            let problems = audit::problems(&drawn);
            assert!(problems.is_empty(), "{lang:?} {width}: {problems:?}");
            assert!(
                drawn.texts.iter().all(|t| !t.text.contains('…')),
                "{lang:?} {width}"
            );
            for click in [Click::Stay, Click::Anyway] {
                let node = built.node(&click).unwrap();
                assert!(ui.rect(node).unwrap().h >= 44.0, "a finger hits it");
            }
        }
        let mut stays = a.model.clone();
        let mut effects = Vec::new();
        ultar_mobile::app::apply_click(&mut stays, Click::Stay, 8, &mut effects);
        stays.windows.clear();
        assert!(effects.is_empty() && look(&mut stays).is_empty());
        ultar_mobile::app::apply_click(&mut a.model, Click::Anyway, 8, &mut effects);
        assert_eq!(effects, [Effect::PowerOff]);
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
