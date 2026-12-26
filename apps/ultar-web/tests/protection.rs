//! What the window says about tracking protection is what the engine does. A bundle of the
//! engine without a filter list was shipped, and the browser said "Ads and trackers are blocked
//! on every page" and "Tracking protection: on" all the same (found 25.12.2026).

mod common;

use common::*;
use ultar_ui::event::{Event, Key, Modifiers};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::{Lang, Size};
use ultar_web::app::{Browser, Overlay};
use ultar_web::chrome::panels::{open_shield, ShieldView};
use ultar_web::engine::offline::{Offline, OfflineEngine};
use ultar_web::engine::test_engine::TestEngine;
use ultar_web::engine::{Filter, PermissionKind, WebEngine};
use ultar_web::model::permissions::Decision;

const LANGS: [Lang; 3] = [Lang::Ar, Lang::De, Lang::En];

fn over<E: WebEngine>(engine: E, lang: Lang, theme: ThemeKind) -> Browser<E> {
    Browser::new(engine, ui(lang, theme), None, Box::new(Files::default())).unwrap()
}

fn with(filter: Filter, lang: Lang) -> Browser<TestEngine> {
    over(TestEngine::with_filter(filter), lang, ThemeKind::Light)
}

/// The window promises that something is blocked.
fn promises<E: WebEngine>(b: &mut Browser<E>) -> bool {
    says(b, "web.start.note") || says(b, "web.shield.on")
}

/// (Written against nothing new: with the browser as it was, this one was red.)
#[test]
fn an_engine_that_blocks_nothing_is_not_praised_for_it() {
    for lang in LANGS {
        let engine = OfflineEngine::new(Offline::NoEngine);
        let mut b = over(engine, lang, ThemeKind::Dark);
        assert!(!promises(&mut b), "{lang:?}: {:?}", texts(&mut b));
    }
}

#[test]
fn without_a_filter_list_every_place_says_so_and_nothing_can_be_switched() {
    for lang in LANGS {
        let mut b = with(Filter::Missing, lang);
        let name = |what: &str| format!("f1-ohne-liste-{what}-{}", lang.code());
        assert!(says(&mut b, "web.start.missing") && says(&mut b, "web.shield.missing"));
        assert!(!promises(&mut b), "{lang:?}");
        nothing_cut(&mut b, &name("start"));
        // the button leads to the settings: the switch is off, locked, and it stands there why
        let shield = b.chrome().shield;
        click(&mut b, shield);
        let Overlay::Settings(d) = b.overlay().clone() else {
            panic!("{lang:?}: no settings");
        };
        assert!(b.ui().is_disabled(d.protection) && !b.ui().is_on(d.protection).unwrap());
        assert!(says(&mut b, "web.protection.missing"), "{lang:?}");
        nothing_cut(&mut b, &name("einstellung"));
        click(&mut b, d.protection);
        assert!(b.state().settings.protection, "the wish stays as it was");
        click(&mut b, d.close);
        // the same on a page
        open(&mut b, "site.example/trackers/5");
        assert!(says(&mut b, "web.shield.missing") && !promises(&mut b));
        let shield = b.chrome().shield;
        click(&mut b, shield);
        let Overlay::Shield(p) = b.overlay().clone() else {
            panic!("{lang:?}: no page panel");
        };
        assert!(b.ui().is_disabled(p.site) && !b.ui().is_on(p.site).unwrap());
        assert!(says(&mut b, "web.protection.missing"), "{lang:?}");
        nothing_cut(&mut b, &name("seite"));
        click(&mut b, p.site);
        assert!(b.state().settings.exceptions.is_empty());
    }
}

/// The first start with a new list: the engine translates it, and says when it is done – in the
/// middle of the person's typing.
#[test]
fn a_list_that_gets_ready_is_said_without_disturbing_the_person() {
    for lang in LANGS {
        let mut b = with(Filter::Preparing, lang);
        assert!(says(&mut b, "web.start.preparing") && says(&mut b, "web.shield.preparing"));
        assert!(!promises(&mut b), "{lang:?}");
        nothing_cut(&mut b, &format!("f1-liste-entsteht-{}", lang.code()));
        type_text(&mut b, "Wetter");
        let field = b.chrome().start_search.unwrap();
        b.engine_mut().filter_becomes(Filter::Active);
        b.pump(None).unwrap();
        assert_eq!(b.ui().text(field).unwrap(), "Wetter", "{lang:?}");
        assert_eq!(b.ui().focused(), Some(field), "{lang:?}");
        assert!(says(&mut b, "web.start.note") && says(&mut b, "web.shield.on"));
        assert!(!says(&mut b, "web.start.preparing"), "{lang:?}");
        // the button is a new one at its old place
        let toolbar = b.chrome().toolbar;
        assert_eq!(b.ui().children(toolbar)[4], b.chrome().shield);
    }
}

#[test]
fn open_settings_follow_the_list() {
    let mut b = with(Filter::Preparing, Lang::De);
    let shield = b.chrome().shield;
    click(&mut b, shield);
    let Overlay::Settings(d) = b.overlay().clone() else {
        panic!("no settings");
    };
    assert!(!b.ui().is_disabled(d.protection), "the wish can be changed");
    assert!(says(&mut b, "web.protection.preparing"));
    // WebKit could not use it
    b.engine_mut().filter_becomes(Filter::Missing);
    b.pump(None).unwrap();
    let Overlay::Settings(d) = b.overlay().clone() else {
        panic!("the settings are gone");
    };
    assert!(b.ui().is_disabled(d.protection) && says(&mut b, "web.protection.missing"));
    b.engine_mut().filter_becomes(Filter::Active);
    b.pump(None).unwrap();
    let Overlay::Settings(d) = b.overlay().clone() else {
        panic!("the settings are gone");
    };
    assert!(!b.ui().is_disabled(d.protection) && b.ui().is_on(d.protection).unwrap());
    assert!(!says(&mut b, "web.protection.missing"));
}

/// Switched off by the person: the start page does not go on promising it either, and the
/// settings stay open while the window behind them changes.
#[test]
fn switched_off_the_start_page_says_so() {
    let mut b = with(Filter::Active, Lang::En);
    assert!(promises(&mut b));
    let shield = b.chrome().shield;
    click(&mut b, shield);
    let Overlay::Settings(d) = b.overlay().clone() else {
        panic!("no settings");
    };
    click(&mut b, d.protection);
    b.refresh().unwrap();
    assert!(matches!(b.overlay(), Overlay::Settings(_)));
    click(&mut b, d.close);
    assert!(says(&mut b, "web.start.off") && says(&mut b, "web.shield.off"));
    assert!(!promises(&mut b));
}

/// The other rows of the settings (board BrowserNoFilterSetting): each is kept in the profile.
#[test]
fn search_engine_and_tor_are_kept() {
    use ultar_ui::event::{Action, ActionKind};
    use ultar_web::model::settings::Settings;
    use ultar_web::url::SearchEngine;
    let (mut b, paths) = browser_with_profile("settings-rows", Files::default());
    let shield = b.chrome().shield;
    click(&mut b, shield);
    let Overlay::Settings(d) = b.overlay().clone() else {
        panic!("no settings");
    };
    // the buttons stand at the end, below the rows in their card (board BrowserNoFilterSetting)
    b.ui_mut().layout();
    let rect = |id| b.ui().rect(id).expect("shown");
    let (all, clear, close) = (rect(d.dialog), rect(d.clear), rect(d.close));
    assert!(close.x > clear.right() && (all.right() - close.right() - 24.0).abs() < 1.5);
    assert!(close.right() > rect(d.tor).right(), "the rows are set in");
    let last = SearchEngine::ALL.len() - 1;
    let chosen = Action {
        node: d.search,
        kind: ActionKind::Selected(last),
    };
    b.handle_actions(&[chosen]).unwrap();
    click(&mut b, d.tor);
    assert!(says(&mut b, "web.settings.tor-restart"));
    let kept = Settings::load(&paths.profile.join("settings.tsv")).unwrap();
    assert!(kept.tor && kept.search == SearchEngine::ALL[last]);
}

/// A device at home has a row more than a site, and one with a certificate nobody vouches for a
/// longer line: in the window as it opens "Close" was cut in half (seen in QEMU, 25.12.2026).
/// The rows give way and scroll; what the connection is worth and "Close" stay whole.
#[test]
fn the_page_panel_keeps_close_whole_in_a_low_window() {
    let heights = [560.0, 400.0];
    for (lang, height) in LANGS.into_iter().flat_map(|l| heights.map(|h| (l, h))) {
        let mut b = with(Filter::Active, lang);
        let view = ShieldView {
            host: "192.168.0.1".into(),
            blocked: Some(5),
            filter: Filter::Active,
            site_on: true,
            secure: false,
            tls: true,
            home: Some(false),
            rights: PermissionKind::ALL.map(|k| (k, Decision::Ask)).to_vec(),
        };
        let shield = b.chrome().shield;
        let ui = b.ui_mut();
        ui.set_size(Size::new(990.0, height)).unwrap();
        let panel = open_shield(ui, shield, &view).unwrap();
        ui.layout();
        let card = ui.rect(panel.dialog).unwrap();
        let close = ui.rect(panel.close).unwrap();
        assert!(card.bottom() <= height && close.bottom() + 16.0 <= card.bottom() + 0.5);
        // the keyboard reaches the last choice, and it comes into view
        let last = panel.rights.last().unwrap().0;
        let (key, modifiers) = (Key::Tab, Modifiers::NONE);
        for _ in 0..20 {
            if ui.focused() != Some(last) {
                ui.handle(Event::Key { key, modifiers });
            }
        }
        assert_eq!(ui.focused(), Some(last));
        let choice = ui.rect(last).unwrap();
        assert!(choice.y > card.y && choice.bottom() < close.y);
        assert!(says(&mut b, "web.panel.unverified"));
        nothing_cut(&mut b, &format!("f1-blatt-{height}-{}", lang.code()));
    }
}
