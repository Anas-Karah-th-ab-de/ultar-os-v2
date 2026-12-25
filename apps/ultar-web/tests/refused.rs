//! An address on this device or in the home network, typed or chosen in the browser's window:
//! nothing is loaded, and the window says why. The engine's way out refused it before, too, but
//! without a word – a white page (found 25.12.2026 with the shipped browser).

mod common;

use common::*;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Lang;
use ultar_web::app::{activity, Browser};
use ultar_web::engine::test_engine::TestEngine;
use ultar_web::engine::EngineEvent;
use ultar_web::privacy::gate::sites::{Sites, Why};

/// The address the engine shows in the tab in front.
fn loaded(b: &Browser<TestEngine>) -> Option<String> {
    let tab = b.state().tabs.active().unwrap().engine;
    b.engine().url(tab).map(str::to_owned)
}

fn click(b: &mut Browser<TestEngine>, node: ultar_ui::ui::NodeId) {
    let kind = ActionKind::Activated;
    b.handle_actions(&[Action { node, kind }]).unwrap();
    b.pump(None).unwrap();
}

#[test]
fn an_address_in_the_home_network_is_not_loaded_and_the_window_says_why() {
    for lang in [Lang::Ar, Lang::De, Lang::En] {
        for address in [
            "127.0.0.1:8096",
            "http://192.168.1.1/",
            "https://10.0.0.1/login",
            "http://drucker.local/",
            "http://[::1]:8080/",
        ] {
            let mut b = browser(lang, ThemeKind::Dark);
            open(&mut b, address);
            assert_eq!(loaded(&b).as_deref(), Some("about:blank"), "{address}");
            assert!(says(&mut b, "web.refused.local"), "{lang:?} {address}");
            let tab = b.state().tabs.active().unwrap();
            assert_eq!(tab.refused, Some(Why::Local));
            assert!(!tab.loading && !tab.secure, "{tab:?}");
            // the address stands there to be put right, no page is offered to another device
            assert!(tab.url.contains("://"), "{tab:?}");
            assert!(activity::in_front(&b.state().tabs).is_none());
            assert!(b.chrome().page.is_none(), "no empty page");
        }
    }
}

#[test]
fn a_page_of_the_internet_is_opened_after_it_and_back_shows_the_one_before() {
    let mut b = browser(Lang::En, ThemeKind::Dark);
    open(&mut b, "https://a.example/");
    assert!(!says(&mut b, "web.refused.local"));
    open(&mut b, "http://192.168.1.1/");
    assert!(says(&mut b, "web.refused.local"));
    // reload stays with it
    let reload = b.chrome().reload;
    click(&mut b, reload);
    assert!(b.state().tabs.active().unwrap().refused.is_some());
    let back = b.chrome().back;
    click(&mut b, back);
    let tab = b.state().tabs.active().unwrap().clone();
    assert_eq!(
        (tab.url.as_str(), tab.refused),
        ("https://a.example/", None)
    );
    assert!(b.chrome().page.is_some() && !says(&mut b, "web.refused.local"));
    open(&mut b, "http://192.168.1.1/");
    open(&mut b, "https://b.example/");
    assert_eq!(loaded(&b).as_deref(), Some("https://b.example/"));
    let tab = b.state().tabs.active().unwrap();
    assert!(tab.refused.is_none() && b.chrome().page.is_some());
    assert!(!says(&mut b, "web.refused.local"));
}

/// What the engine reports of the tab in front.
fn moved(b: &Browser<TestEngine>, url: &str, can_back: bool) -> EngineEvent {
    EngineEvent::Navigated {
        tab: b.state().tabs.active().unwrap().engine,
        url: url.into(),
        can_back,
        can_forward: false,
    }
}

fn loads(b: &Browser<TestEngine>) -> EngineEvent {
    EngineEvent::Progress {
        tab: b.state().tabs.active().unwrap().engine,
        loading: true,
        progress: 0.1,
    }
}

fn hear(b: &mut Browser<TestEngine>, events: Vec<EngineEvent>) {
    for event in events {
        b.engine_event(event).unwrap();
    }
    b.pump(None).unwrap();
    b.refresh().unwrap();
}

/// A page's link, or a site that sends the browser on, reaches the engine first: the gate
/// refuses it there, and the window says why all the same – over TLS WebKit has no words for it
/// and is back at the page before. That page ends then, and "Back" leads to it.
#[test]
fn a_page_that_leads_into_the_home_network_is_covered_and_back_leads_away() {
    for address in ["http://192.168.1.1/", "https://10.0.0.1/login"] {
        let mut b = browser(Lang::De, ThemeKind::Light);
        open(&mut b, "https://a.example/");
        let on_the_way = moved(&b, address, true);
        hear(&mut b, vec![on_the_way]);
        assert!(says(&mut b, "web.refused.local"), "{address}");
        let shown = b.state().tabs.active().unwrap();
        assert_eq!((shown.url.as_str(), shown.can_back), (address, true));
        assert!(b.chrome().page.is_none(), "not what the engine makes of it");
        // it is no page the person was on
        assert_eq!(b.state().history.len(), 1);
        assert_eq!(loaded(&b).as_deref(), Some("https://a.example/"));
        let given_up = moved(&b, "https://a.example/", false);
        hear(&mut b, vec![given_up]);
        assert!(says(&mut b, "web.refused.local"), "it does not vanish");
        assert_eq!(loaded(&b).as_deref(), Some("about:blank"));
        let back = b.chrome().back;
        click(&mut b, back);
        assert_eq!(loaded(&b).as_deref(), Some("https://a.example/"));
        assert_eq!(b.state().tabs.active().unwrap().url, "https://a.example/");
        assert!(b.chrome().page.is_some() && !says(&mut b, "web.refused.local"));
    }
}

/// The gate did not get to the site – nobody knows its name, it does not answer, its name leads
/// into the home network. Over TLS WebKit shows an empty page then, or stays at the page before
/// without a word: the window says it, and "Reload" tries again.
#[test]
fn a_site_that_was_not_reached_is_said_and_reload_tries_again() {
    for (why, key, before) in [
        (Why::Unreachable, "web.refused.unreachable", ""),
        (
            Why::Unreachable,
            "web.refused.unreachable",
            "https://a.example/",
        ),
        (Why::Local, "web.refused.local", "https://a.example/"),
    ] {
        let sites = Sites::default();
        let mut b = browser(Lang::Ar, ThemeKind::Dark).with_sites(sites.clone());
        if !before.is_empty() {
            open(&mut b, before);
        }
        let field = b.chrome().address;
        b.open_typed("https://b.example/", field).unwrap();
        sites.refused("b.example", why);
        let gives_up = vec![loads(&b), moved(&b, before, false)];
        hear(&mut b, gives_up);
        assert!(says(&mut b, key), "{why:?} {before}");
        assert!(b.chrome().page.is_none(), "no empty page");
        let tab = b.state().tabs.active().unwrap();
        assert_eq!((tab.refused, tab.crashed), (Some(why), false));
        assert_eq!(tab.url, "https://b.example/", "to be put right");
        assert_eq!(loaded(&b).as_deref(), Some("about:blank"));
        // it answers now
        let reload = b.chrome().reload;
        click(&mut b, reload);
        assert!(b.chrome().page.is_some() && !says(&mut b, key));
        assert_eq!(loaded(&b).as_deref(), Some("https://b.example/"));
    }
}

/// A name that leads elsewhere from one moment to the next: what came of it just before, for
/// another tab, is no page for the address typed now.
#[test]
fn what_came_a_moment_before_is_not_what_was_asked_for_now() {
    let sites = Sites::default();
    let mut b = browser(Lang::De, ThemeKind::Light).with_sites(sites.clone());
    drop(sites.reached("b.example"));
    let field = b.chrome().address;
    b.open_typed("http://b.example/", field).unwrap();
    sites.refused("b.example", Why::Local);
    let tab = b.state().tabs.active().unwrap().engine;
    let done = EngineEvent::Progress {
        tab,
        loading: false,
        progress: 1.0,
    };
    let on_the_way = moved(&b, "http://b.example/", false);
    let told = vec![on_the_way, loads(&b), done];
    hear(&mut b, told);
    assert!(says(&mut b, "web.refused.local"));
}

/// A page that came is not covered because something of it did not; reloaded without an answer
/// it is.
#[test]
fn a_page_that_came_stays_although_a_part_of_it_was_not_reached() {
    let sites = Sites::default();
    let mut b = browser(Lang::En, ThemeKind::Dark).with_sites(sites.clone());
    let field = b.chrome().address;
    b.open_typed("https://a.example/", field).unwrap();
    let runs = sites.reached("a.example");
    sites.refused("tracker.example", Why::Unreachable);
    sites.refused("a.example", Why::Unreachable);
    b.pump(None).unwrap();
    let reload = Action {
        node: b.chrome().reload,
        kind: ActionKind::Activated,
    };
    b.handle_actions(&[reload]).unwrap();
    b.pump(None).unwrap();
    assert!(b.chrome().page.is_some() && !says(&mut b, "web.refused.unreachable"));
    assert_eq!(b.state().tabs.active().unwrap().refused, None);
    drop(runs);
    let reload = Action {
        node: b.chrome().reload,
        kind: ActionKind::Activated,
    };
    b.handle_actions(&[reload]).unwrap();
    sites.refused("a.example", Why::Unreachable);
    b.pump(None).unwrap();
    assert!(b.chrome().page.is_none() && says(&mut b, "web.refused.unreachable"));
}

/// What the empty page behind it reports changes neither the address nor the name of the tab.
#[test]
fn the_empty_page_behind_it_stays_unseen() {
    let mut b = browser(Lang::En, ThemeKind::Dark);
    open(&mut b, "http://192.168.1.1/");
    let before = b.state().tabs.active().unwrap().clone();
    let tab = before.engine;
    for event in [
        EngineEvent::Title {
            tab,
            title: "Page".into(),
        },
        EngineEvent::Progress {
            tab,
            loading: true,
            progress: 0.5,
        },
        EngineEvent::Security { tab, secure: true },
    ] {
        b.engine_event(event).unwrap();
    }
    assert_eq!(b.state().tabs.active().unwrap(), &before);
    assert!(b.state().history.is_empty(), "nothing is kept");
}

/// Neither of the two is cut in any language.
#[test]
fn what_it_says_is_whole_in_every_language() {
    for lang in [Lang::Ar, Lang::De, Lang::En] {
        let sites = Sites::default();
        let mut b = browser(lang, ThemeKind::Light).with_sites(sites.clone());
        open(&mut b, "http://192.168.1.1/");
        nothing_cut(&mut b, &format!("ober-browser-heimnetz-{}", lang.code()));
        let field = b.chrome().address;
        b.open_typed("https://b.example/", field).unwrap();
        sites.refused("b.example", Why::Unreachable);
        let nothing = moved(&b, "", false);
        hear(&mut b, vec![nothing]);
        assert!(says(&mut b, "web.refused.unreachable"), "{lang:?}");
        let name = format!("ober-browser-nicht-erreicht-{}", lang.code());
        nothing_cut(&mut b, &name);
    }
}
