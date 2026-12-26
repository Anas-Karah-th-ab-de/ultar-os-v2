//! As many tabs as the engine keeps, and one more: from the keyboard, from another app, from a
//! page that opens one after the other. Before, the one too many ended the window with all of
//! them, and a page could do so by itself.

mod common;

use common::*;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Lang;
use ultar_web::app::Browser;
use ultar_web::chrome::Act;
use ultar_web::engine::test_engine::TestEngine;
use ultar_web::engine::{EngineEvent, MAX_TABS};

const LAST: &str = "https://letzte.example/";

/// Nothing was opened, nothing is loaded in place of the shown page, and the window says why.
fn refused(b: &mut Browser<TestEngine>, how: &str) {
    assert_eq!(b.state().tabs.len(), MAX_TABS, "{how}");
    let shown = b.state().tabs.active().unwrap();
    assert_eq!(shown.url, LAST, "{how}");
    assert!(!b.is_closed() && !b.ui().toasts().is_empty(), "{how}");
}

#[test]
fn one_tab_too_many_is_refused_and_the_window_stays() {
    let mut b = browser(Lang::De, ThemeKind::Light);
    while b.state().tabs.len() < MAX_TABS {
        b.new_tab(false).unwrap();
    }
    open(&mut b, "letzte.example");
    assert!(b.ui().toasts().is_empty());
    shortcut(&mut b, 20, 2);
    refused(&mut b, "Ctrl+T");
    let button = b.chrome().node(Act::NewTab).unwrap();
    click(&mut b, button);
    refused(&mut b, "the button");
    b.arrived("https://andere.example/").unwrap();
    refused(&mut b, "another app");
    let opener = b.state().tabs.active().unwrap().engine;
    for n in 0..3 {
        let url = format!("https://werbung{n}.example/");
        b.engine_mut().report(EngineEvent::NewTab { opener, url });
        b.pump(None).unwrap();
        refused(&mut b, "a page");
    }
    // with one closed there is room again
    b.close_tab(0).unwrap();
    b.arrived("https://andere.example/").unwrap();
    assert_eq!(b.state().tabs.len(), MAX_TABS);
    let shown = b.state().tabs.active().unwrap();
    assert_eq!(shown.url, "https://andere.example/");
}
