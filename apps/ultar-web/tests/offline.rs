//! The browser over the engine that loads no page (Tor or the page engine did not start): a
//! page that is opened or reloaded says why no page can be loaded – not "this page stopped
//! working, reload", which a reload never cures.

mod common;

use common::*;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::ui::Role;
use ultar_ui::Lang;
use ultar_web::app::Browser;
use ultar_web::engine::offline::{Offline, OfflineEngine};

/// The messages of the toasts shown now.
fn toasts(b: &mut Browser<OfflineEngine>) -> Vec<String> {
    b.ui_mut()
        .a11y_tree()
        .into_iter()
        .filter(|n| n.role == Role::Status)
        .map(|n| format!("{:?}", n.name))
        .collect()
}

#[test]
fn without_tor_or_an_engine_a_page_says_why_it_cannot_be_loaded() {
    for (why, key) in [
        (Offline::NoTor, "web.offline.no_tor"),
        (Offline::NoEngine, "web.offline.no_engine"),
    ] {
        let mut b = Browser::new(
            OfflineEngine::new(why),
            ui(Lang::Ar, ThemeKind::Dark),
            None,
            Box::new(Files::default()),
        )
        .unwrap();
        open(&mut b, "example.org");
        let tab = b.state().tabs.active().unwrap();
        assert!(tab.crashed && !tab.loading, "{tab:?}");
        let shown = toasts(&mut b);
        assert_eq!(shown.len(), 1, "{shown:?}");
        assert!(shown[0].contains(key), "{shown:?}");
        assert!(!shown[0].contains("web.crashed"), "{shown:?}");
        // a reload says the same
        let reload = b.chrome().reload;
        b.handle_actions(&[ultar_ui::event::Action {
            node: reload,
            kind: ultar_ui::event::ActionKind::Activated,
        }])
        .unwrap();
        b.pump(None).unwrap();
        let shown = toasts(&mut b);
        assert_eq!(shown.len(), 2, "{shown:?}");
        assert!(shown.iter().all(|t| t.contains(key)), "{shown:?}");
    }
}

#[test]
fn every_language_says_it() {
    for lang in [Lang::Ar, Lang::En, Lang::De] {
        let tr = ultar_web::catalog::translator(lang).unwrap();
        for why in [Offline::NoTor, Offline::NoEngine] {
            assert!(tr.has(why.key()), "{lang:?} {why:?}");
        }
    }
}
