//! Every operable node of every screen, tapped like a finger would, with its effect; the
//! gestures of the host (swipe up to unlock, down for the quick settings, sideways for the
//! pages); and that no tap ever fails or leaves the shell without a tree.

mod common;

use common::*;
use ultar_mobile::click::Click;
use ultar_mobile::model::quick::Toggle;
use ultar_mobile::model::Screen;
use ultar_mobile::Effect;
use ultar_ui::geom::Point;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Lang;

fn home(lang: Lang) -> ultar_mobile::MobileApp {
    app(lang, ThemeKind::Dark, sample(false))
}

#[test]
fn the_lock_screen_asks_the_platform_and_only_then_opens() {
    let mut a = app(Lang::Ar, ThemeKind::Dark, sample(true));
    assert_eq!(tap(&mut a, &Click::Unlock), vec![Effect::Unlock]);
    assert_eq!(
        a.model.screen,
        Screen::Lock,
        "the tap alone does not unlock"
    );
    assert_eq!(tap(&mut a, &Click::Emergency), vec![Effect::Emergency]);
    assert_eq!(tap(&mut a, &Click::Camera), vec![Effect::Camera]);
    assert_eq!(
        tap(&mut a, &Click::Torch),
        vec![Effect::Set(Toggle::Torch, true)]
    );
    assert!(a.model.quick.is_on(Toggle::Torch));
    // Locked, the status bar opens nothing and there is no navigation bar.
    assert!(a.built().node(&Click::Status).is_none());
    assert!(a.built().node(&Click::Home).is_none());
    let swipe = a
        .swipe(Point::new(180.0, 700.0), Point::new(0.0, -200.0))
        .unwrap();
    assert_eq!(swipe, vec![Effect::Unlock]);
    a.unlocked().unwrap();
    assert_eq!(a.model.screen, Screen::Home);
    a.lock().unwrap();
    assert_eq!(a.model.screen, Screen::Lock);
}

#[test]
fn an_app_of_the_grid_and_of_the_dock_starts_and_becomes_recent() {
    for lang in [Lang::Ar, Lang::En] {
        let mut a = home(lang);
        let id = "org.ultar.settings".to_owned();
        assert_eq!(
            tap(&mut a, &Click::App(id.clone())),
            vec![Effect::Launch(id.clone())]
        );
        assert_eq!(a.model.recents.first(), Some(&id));
        let phone = "org.ultar.phone".to_owned();
        assert_eq!(
            tap(&mut a, &Click::App(phone.clone())),
            vec![Effect::Launch(phone.clone())]
        );
        assert_eq!(a.model.recents.first(), Some(&phone));
    }
}

#[test]
fn every_grid_app_is_reachable_through_the_pages() {
    let mut m = sample(false);
    for i in 0..20 {
        m.launcher.apps.push(ultar_mobile::model::apps::App::named(
            &format!("x.app{i}"),
            &format!("App {i}"),
            ultar_ui::icon::IconId::Apps,
        ));
    }
    let mut a = app(Lang::En, ThemeKind::Dark, m);
    let grid: Vec<String> = a.model.grid_apps().iter().map(|g| g.id.clone()).collect();
    let pages = a.model.page_count(ultar_mobile::view::per_page(PHONE.h));
    assert!(pages >= 2);
    let mut seen = Vec::new();
    for p in 0..pages {
        tap(&mut a, &Click::Page(p));
        assert_eq!(a.model.launcher.page, p);
        for g in &grid {
            if a.built().node(&Click::App(g.clone())).is_some() {
                seen.push(g.clone());
            }
        }
    }
    seen.sort();
    seen.dedup();
    let mut want = grid.clone();
    want.sort();
    assert_eq!(seen, want);
    // Sideways swipes: English goes on to the left, Arabic to the right.
    tap(&mut a, &Click::Page(0));
    a.swipe(Point::new(300.0, 400.0), Point::new(-120.0, 0.0))
        .unwrap();
    assert_eq!(a.model.launcher.page, 1);
    let mut ar = app(Lang::Ar, ThemeKind::Dark, a.model.clone());
    ar.swipe(Point::new(60.0, 400.0), Point::new(120.0, 0.0))
        .unwrap();
    assert_eq!(ar.model.launcher.page, 2.min(pages - 1));
}

#[test]
fn the_status_bar_and_the_swipe_down_open_the_quick_settings() {
    let mut a = home(Lang::En);
    tap(&mut a, &Click::Status);
    assert_eq!(a.model.screen, Screen::Quick);
    tap(&mut a, &Click::Status);
    assert_eq!(a.model.screen, Screen::Home);
    a.swipe(Point::new(180.0, 10.0), Point::new(0.0, 200.0))
        .unwrap();
    assert_eq!(a.model.screen, Screen::Quick);
    a.swipe(Point::new(180.0, 600.0), Point::new(0.0, -200.0))
        .unwrap();
    assert_eq!(a.model.screen, Screen::Home);
    // A swipe down in the middle of the screen is not the quick settings.
    a.swipe(Point::new(180.0, 400.0), Point::new(0.0, 200.0))
        .unwrap();
    assert_eq!(a.model.screen, Screen::Home);
}

#[test]
fn every_switch_of_the_quick_settings_switches_and_says_so() {
    let mut a = home(Lang::Ar);
    tap(&mut a, &Click::Status);
    let on = |m: &ultar_mobile::Mobile, t| {
        if t == Toggle::Mesh {
            m.mesh.enabled()
        } else {
            m.quick.is_on(t)
        }
    };
    for t in Toggle::ALL {
        if t != Toggle::Mesh && !a.model.hardware.offers(t) {
            // a tile without its ability is not there at all (B10)
            assert!(a.built().node(&Click::Toggle(t)).is_none(), "{t:?}");
            continue;
        }
        let before = on(&a.model, t);
        let effects = tap(&mut a, &Click::Toggle(t));
        let after = on(&a.model, t);
        let expected = match t {
            Toggle::Dark if after => Effect::Theme(ultar_look::Theme::Dark),
            Toggle::Dark => Effect::Theme(ultar_look::Theme::Light),
            _ => Effect::Set(t, after),
        };
        assert_eq!(effects, vec![expected], "{t:?}");
        assert_ne!(before, after, "{t:?}");
        assert_eq!(a.model.screen, Screen::Quick);
    }
    // the Wi-Fi tile's arrow opens the list in the same sheet (UI plan §3.4)
    assert_eq!(
        tap(&mut a, &Click::ToggleMore(Toggle::Wifi)),
        vec![Effect::WifiScan]
    );
    assert_eq!(a.model.panel, Some(ultar_mobile::model::Panel::Wifi));
    tap(&mut a, &Click::PanelBack);
    assert_eq!(a.model.panel, None);
    assert_eq!(tap(&mut a, &Click::Settings), vec![Effect::Settings(None)]);
    assert!(tap(&mut a, &Click::Power).is_empty());
    assert!(a.model.power_menu);
    assert_eq!(tap(&mut a, &Click::PowerRestart), vec![Effect::Restart]);
    assert!(!a.model.power_menu);
    tap(&mut a, &Click::Power);
    assert_eq!(tap(&mut a, &Click::PowerOff), vec![Effect::PowerOff]);
    tap(&mut a, &Click::Power);
    assert_eq!(tap(&mut a, &Click::LockNow), vec![Effect::LockNow]);
    tap(&mut a, &Click::Power);
    tap(&mut a, &Click::PowerCancel);
    assert!(!a.model.power_menu);
    // Escape is the menu's cancel.
    tap(&mut a, &Click::Power);
    a.handle(ultar_ui::event::Event::Key {
        key: ultar_ui::event::Key::Escape,
        modifiers: ultar_ui::event::Modifiers::NONE,
    })
    .unwrap();
    assert!(!a.model.power_menu);
    // The navigation bar's back (its own surface on the phone) closes the menu first.
    let mut m = a.model.clone();
    m.power_menu = true;
    let mut fx = Vec::new();
    ultar_mobile::app::apply_click(&mut m, Click::Back, 12, &mut fx);
    assert_eq!((m.power_menu, m.screen), (false, Screen::Quick));
}

#[test]
fn without_a_modem_there_is_no_mobile_data() {
    let mut m = sample(false);
    m.hardware.modem = false;
    m.go(Screen::Quick);
    let a = app(Lang::En, ThemeKind::Dark, m);
    assert!(a.built().node(&Click::Toggle(Toggle::MobileData)).is_none());
    assert!(a.built().node(&Click::Toggle(Toggle::Wifi)).is_some());
}

#[test]
fn the_sliders_report_their_value() {
    let mut a = home(Lang::En);
    tap(&mut a, &Click::Status);
    let id = a.built().brightness.unwrap();
    a.ui().layout();
    let r = a.ui().rect(id).unwrap();
    let effects = tap_at(&mut a, Point::new(r.x + r.w - 2.0, r.center().y));
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::Brightness(v) if *v >= 90)),
        "{effects:?}"
    );
}

#[test]
fn notifications_are_dismissed_one_by_one_and_all_at_once() {
    let mut a = home(Lang::En);
    tap(&mut a, &Click::Status);
    assert_eq!(tap(&mut a, &Click::Dismiss(1)), vec![Effect::Dismiss(1)]);
    assert_eq!(a.model.notes.len(), 1);
    assert_eq!(
        tap(&mut a, &Click::ClearAll),
        vec![Effect::ClearNotes(vec![2])]
    );
    assert!(a.model.notes.is_empty());
    assert!(a.built().node(&Click::ClearAll).is_none());
}

#[test]
fn recents_open_close_and_clear() {
    let mut a = home(Lang::En);
    tap(&mut a, &Click::Recents);
    assert_eq!(a.model.screen, Screen::Recents);
    let files = "org.ultar.files".to_owned();
    assert_eq!(
        tap(&mut a, &Click::CloseRecent(files.clone())),
        vec![Effect::Close(files)]
    );
    let set = "org.ultar.settings".to_owned();
    assert_eq!(
        tap(&mut a, &Click::App(set.clone())),
        vec![Effect::Launch(set)]
    );
    assert_eq!(a.model.screen, Screen::Home);
    tap(&mut a, &Click::Recents);
    let effects = tap(&mut a, &Click::ClearRecents);
    assert_eq!(effects.len(), 1);
    assert!(a.model.recents.is_empty());
    assert!(a.built().node(&Click::ClearRecents).is_none());
    tap(&mut a, &Click::Recents);
    assert_eq!(a.model.screen, Screen::Home, "recents again = back home");
}

#[test]
fn search_finds_apps_as_one_types() {
    let mut a = home(Lang::En);
    tap(&mut a, &Click::Search);
    assert_eq!(a.model.screen, Screen::Search);
    for c in "term".chars() {
        a.handle(ultar_ui::event::Event::Key {
            key: ultar_ui::event::Key::Char(c),
            modifiers: ultar_ui::event::Modifiers::NONE,
        })
        .unwrap();
    }
    assert_eq!(a.model.query, "term");
    let field = a.built().search.unwrap();
    assert_eq!(
        a.ui().text(field).ok(),
        Some("term"),
        "the text stays after the rebuild"
    );
    let terminal = "org.ultar.terminal".to_owned();
    assert!(a.built().node(&Click::App(terminal.clone())).is_some());
    assert!(a
        .built()
        .node(&Click::App("org.ultar.files".into()))
        .is_none());
    assert_eq!(
        tap(&mut a, &Click::App(terminal.clone())),
        vec![Effect::Launch(terminal)]
    );
    assert!(a.model.query.is_empty());
    // Back from the search, and swipe up on home opens it.
    a.swipe(Point::new(180.0, 600.0), Point::new(0.0, -200.0))
        .unwrap();
    assert_eq!(a.model.screen, Screen::Search);
    tap(&mut a, &Click::Back);
    assert_eq!(a.model.screen, Screen::Home);
}

#[test]
fn the_navigation_bar_works_on_every_open_screen() {
    for screen in [Screen::Home, Screen::Quick, Screen::Recents, Screen::Search] {
        let mut m = sample(false);
        m.go(screen);
        m.launcher.page = 1;
        let mut a = app(Lang::Ar, ThemeKind::Light, m);
        tap(&mut a, &Click::Home);
        assert_eq!(
            (a.model.screen, a.model.launcher.page),
            (Screen::Home, 0),
            "{screen:?}"
        );
        let mut m = sample(false);
        m.go(screen);
        let mut a = app(Lang::Ar, ThemeKind::Light, m);
        tap(&mut a, &Click::Back);
        assert_eq!(a.model.screen, Screen::Home, "{screen:?}");
    }
}

#[test]
fn every_node_of_every_screen_can_be_tapped() {
    for lang in [Lang::Ar, Lang::En] {
        for screen in [
            Screen::Lock,
            Screen::Home,
            Screen::Quick,
            Screen::Recents,
            Screen::Search,
        ] {
            let clicks: Vec<Click> = {
                let mut m = sample(screen == Screen::Lock);
                m.go(screen);
                app(lang, ThemeKind::Dark, m)
                    .built()
                    .clicks
                    .iter()
                    .map(|(_, c)| c.clone())
                    .collect()
            };
            assert!(!clicks.is_empty());
            for click in clicks {
                let mut m = sample(screen == Screen::Lock);
                m.go(screen);
                let mut a = app(lang, ThemeKind::Dark, m);
                let before = a.model.clone();
                let effects = tap(&mut a, &click);
                // Already there: home and back on the home screen, the shown page's dot.
                let idle = screen == Screen::Home
                    && matches!(click, Click::Home | Click::Back | Click::Page(0));
                assert!(
                    idle || !effects.is_empty() || a.model != before,
                    "{lang:?} {screen:?}: {click:?} did nothing"
                );
            }
        }
    }
}

/// The mesh on the phone (docs/ui/mesh.md §2.5): the tile switches, its arrow and each recent
/// app continue on another device, a recent app held and swiped up does the same, the choice
/// sends to the chosen device, and every answer becomes a notice in the status bar.
#[test]
fn the_mesh_tile_recents_and_the_choice() {
    let mut a = home(Lang::Ar);
    tap(&mut a, &Click::Status);
    assert_eq!(
        tap(&mut a, &Click::Toggle(Toggle::Mesh)),
        vec![Effect::Set(Toggle::Mesh, false)]
    );
    assert!(!a.model.mesh.enabled());
    assert!(
        tap(&mut a, &Click::ToggleMore(Toggle::Mesh)).is_empty(),
        "off: nothing sent"
    );
    tap(&mut a, &Click::Toggle(Toggle::Mesh));
    assert_eq!(
        tap(&mut a, &Click::ToggleMore(Toggle::Mesh)),
        vec![send("org.ultar.files")]
    );
    mesh_from_recents_and_the_choice(&mut a);
}

fn send(app: &str) -> Effect {
    Effect::MeshSend {
        app: app.into(),
        device: None,
    }
}

/// Recents: the button, held + swiped up; then the choice, cancel and a notice.
fn mesh_from_recents_and_the_choice(a: &mut ultar_mobile::MobileApp) {
    use ultar_bus::messages::mesh::{SendOutcome, Target};
    tap(a, &Click::Recents);
    let settings = "org.ultar.settings".to_owned();
    assert_eq!(
        tap(a, &Click::MeshSend(settings.clone())),
        vec![send(&settings)]
    );
    let id = a.built().node(&Click::App(settings.clone())).unwrap();
    a.ui().layout();
    let r = a.ui().rect(id).unwrap();
    let effects = drag(a, r.center(), -120.0);
    assert_eq!(effects, vec![send(&settings)]);
    // Two devices: the choice; the second is chosen and sent to.
    a.model
        .mesh
        .sent(&settings, SendOutcome::Choose(targets()), 0);
    a.model.go(Screen::Mesh);
    a.rebuild().unwrap();
    tap_card(a, 1);
    let sent = tap(a, &Click::MeshConfirm);
    assert_eq!(
        sent,
        vec![Effect::MeshSend {
            app: settings.clone(),
            device: Some("beelink".into())
        }]
    );
    assert_eq!(a.model.screen, Screen::Home);
    // Cancel sends nothing.
    a.model
        .mesh
        .sent(&settings, SendOutcome::Choose(targets()), 0);
    a.model.go(Screen::Mesh);
    a.rebuild().unwrap();
    assert!(tap(a, &Click::MeshCancel).is_empty());
    assert!(a.model.mesh.choice.is_none());
    // An answer is a notice.
    let t: Target = targets().remove(0);
    a.model.mesh.sent(
        &settings,
        SendOutcome::Offered {
            offer: 1,
            target: t,
        },
        a.model.now_ms,
    );
    assert_eq!(
        a.model.mesh.notice_at(a.model.now_ms),
        Some("mobile.mesh.waiting")
    );
}

/// The offer 7 of `files` went to the first device and waits.
fn offer_seven(a: &mut ultar_mobile::MobileApp, files: &str, now: u64) {
    let target = targets().remove(0);
    let offered = ultar_bus::messages::mesh::SendOutcome::Offered { offer: 7, target };
    a.model.mesh.sent(files, offered, now);
}

/// The buttons of the notices (board MeshStates) and the arrow of the choice: Cancel takes a
/// waiting offer back, Retry sends again, Open opens the file that arrived, Close closes.
#[test]
fn the_notices_cancel_retry_open_and_close() {
    use ultar_bus::messages::mesh::{HandoffProgress, OfferState};
    let mut a = home(Lang::Ar);
    let files = "org.ultar.files".to_owned();
    let now = a.model.now_ms;
    offer_seven(&mut a, &files, now);
    a.rebuild().unwrap();
    // Waiting: Cancel takes the offer back.
    assert_eq!(
        tap(&mut a, &Click::MeshOfferCancel),
        vec![Effect::MeshCancel(7)]
    );
    assert!(a.model.mesh.notice.is_none());
    // Nobody answered: Retry sends to the same device again.
    let gone = |state| HandoffProgress {
        offer: 7,
        device: "ultar-pc".into(),
        outgoing: true,
        state,
    };
    offer_seven(&mut a, &files, now);
    a.model.mesh.progress(&gone(OfferState::Expired), now);
    a.rebuild().unwrap();
    assert_eq!(
        tap(&mut a, &Click::MeshRetry),
        vec![Effect::MeshSend {
            app: files.clone(),
            device: Some("ultar-pc".into())
        }]
    );
}

/// Declined and opened have no button and the notice closes; a file that arrived opens in
/// Files; the arrow of the choice goes back and sends nothing.
#[test]
fn the_notices_close_open_and_the_arrow_goes_back() {
    use ultar_bus::messages::mesh::{HandoffProgress, OfferState, SendOutcome};
    use ultar_mobile::model::mesh::Act;
    let mut a = home(Lang::Ar);
    let files = "org.ultar.files".to_owned();
    let now = a.model.now_ms;
    offer_seven(&mut a, &files, now);
    let declined = HandoffProgress {
        offer: 7,
        device: "ultar-pc".into(),
        outgoing: true,
        state: OfferState::Declined,
    };
    a.model.mesh.progress(&declined, now);
    a.rebuild().unwrap();
    assert!(a.built().node(&Click::MeshRetry).is_none());
    tap(&mut a, &Click::MeshNoticeClose);
    assert!(a.model.mesh.notice.is_none());
    // A file arrived: Open.
    a.model
        .mesh
        .received("file:///data/inbox/report.pdf".into(), now);
    a.rebuild().unwrap();
    assert_eq!(
        a.model.mesh.notice.as_ref().and_then(|n| n.act.clone()),
        Some(Act::Open("file:///data/inbox/report.pdf".into()))
    );
    assert_eq!(
        tap(&mut a, &Click::MeshOpen),
        vec![Effect::Open("file:///data/inbox/report.pdf".into())]
    );
    // The arrow of the choice goes back and sends nothing.
    a.model
        .mesh
        .sent(&files, SendOutcome::Choose(targets()), now);
    a.model.go(Screen::Mesh);
    a.rebuild().unwrap();
    assert!(tap(&mut a, &Click::MeshBack).is_empty());
    assert_eq!(a.model.screen, Screen::Home);
}

#[test]
fn without_the_mesh_service_there_is_no_tile_and_no_button() {
    let mut m = sample(false);
    m.mesh.state = None;
    m.hardware.mesh = false;
    m.go(Screen::Quick);
    let a = app(Lang::En, ThemeKind::Dark, m.clone());
    assert!(a.built().node(&Click::Toggle(Toggle::Mesh)).is_none());
    m.go(Screen::Recents);
    let a = app(Lang::En, ThemeKind::Dark, m);
    assert!(a
        .built()
        .node(&Click::MeshSend("org.ultar.files".into()))
        .is_none());
}

/// Press, move up by `dy` in steps, release.
fn drag(a: &mut ultar_mobile::MobileApp, from: Point, dy: f32) -> Vec<Effect> {
    use ultar_ui::event::{Event, PointerButton};
    let mut out = a.handle(Event::PointerMove { pos: from }).unwrap();
    out.extend(
        a.handle(Event::PointerDown {
            pos: from,
            button: PointerButton::Primary,
        })
        .unwrap(),
    );
    for i in 1..=6 {
        let pos = Point::new(from.x, from.y + dy * i as f32 / 6.0);
        out.extend(a.handle(Event::PointerMove { pos }).unwrap());
    }
    let end = Point::new(from.x, from.y + dy);
    out.extend(
        a.handle(Event::PointerUp {
            pos: end,
            button: PointerButton::Primary,
        })
        .unwrap(),
    );
    out
}

/// Windows: an app with a window comes to the front instead of starting again; home puts
/// every window away; closing a recent app closes its windows; back with nothing of the
/// shell open goes back in the app in front.
#[test]
fn the_apps_windows_follow_the_shell() {
    use ultar_mobile::model::{WinAction, Window};
    let mut a = home(Lang::En);
    let w = |id, app: &str, focused| Window {
        id,
        app: app.into(),
        title: "notes.txt".into(),
        minimized: false,
        focused,
    };
    a.model.set_windows(vec![
        w(4, "org.ultar.files", false),
        w(9, "org.ultar.settings", true),
    ]);
    a.rebuild().unwrap();
    assert_eq!(a.model.recents[0], "org.ultar.settings");
    let files = "org.ultar.files".to_owned();
    assert_eq!(
        tap(&mut a, &Click::App(files.clone())),
        vec![Effect::Window(4, WinAction::Activate)]
    );
    assert_eq!(
        tap(&mut a, &Click::Back),
        vec![Effect::Window(9, WinAction::Back)]
    );
    let home = tap(&mut a, &Click::Home);
    assert!(home.contains(&Effect::Window(4, WinAction::Minimize)));
    assert!(home.contains(&Effect::Window(9, WinAction::Minimize)));
    tap(&mut a, &Click::Recents);
    assert_eq!(
        tap(&mut a, &Click::CloseRecent(files)),
        vec![Effect::Window(4, WinAction::Close)]
    );
}
