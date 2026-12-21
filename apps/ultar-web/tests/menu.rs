//! Board BrowserMenu (OFFEN-PLAN 9.16, B23): `browser.menu` and `browser.zoom` driven
//! through the real window over the test engine.

mod common;

use common::*;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Lang;
use ultar_web::app::Browser;
use ultar_web::chrome::Act;
use ultar_web::engine::test_engine::TestEngine;

/// Board BrowserMenu (OFFEN-PLAN 9.16, B23): the menu button at the end of the toolbar opens
/// the menu below it, a second click closes it; `browser.zoom` makes the page smaller and
/// larger in steps of 10 % and back to 100 %, kept per tab and sent to the engine.
#[test]
fn menu_button_and_zoom() {
    use ultar_ui::event::{Action, ActionKind};
    let mut b = browser(Lang::En, ThemeKind::Light);
    let menu = b.chrome().menu;
    assert_eq!(b.chrome().act(menu), Some(Act::Menu));
    // the button sits at the end of the toolbar, after Downloads
    let (dl, m) = (
        b.ui().rect(b.chrome().downloads).unwrap(),
        b.ui().rect(menu).unwrap(),
    );
    assert!(m.x > dl.x, "menu after downloads (left to right)");
    click(&mut b, menu);
    assert_eq!(b.ui().menu_owner(), Some(menu));
    click(&mut b, menu);
    assert_eq!(b.ui().menu_owner(), None, "a second click closes it");
    // on the start page there is nothing to zoom
    let choose = |b: &mut Browser<TestEngine>, id: u32| {
        let node = b.chrome().menu;
        b.handle_actions(&[Action {
            node,
            kind: ActionKind::MenuChosen(id),
        }])
        .unwrap();
    };
    choose(&mut b, ultar_web::chrome::panels::MENU_ZOOM_IN);
    assert_eq!(b.state().tabs.active().unwrap().zoom, 100);
    open(&mut b, "https://code-craft.tech/");
    let tab = b.state().tabs.active().unwrap().engine;
    choose(&mut b, ultar_web::chrome::panels::MENU_ZOOM_IN);
    choose(&mut b, ultar_web::chrome::panels::MENU_ZOOM_IN);
    assert_eq!(b.state().tabs.active().unwrap().zoom, 120);
    assert_eq!(b.engine().zoom(tab), Some(120));
    choose(&mut b, ultar_web::chrome::panels::MENU_ZOOM_OUT);
    assert_eq!(b.engine().zoom(tab), Some(110));
    choose(&mut b, ultar_web::chrome::panels::MENU_ZOOM_RESET);
    assert_eq!(b.engine().zoom(tab), Some(100));
    // Ctrl+− (evdev 12) down to the smallest step, Ctrl+= (13) up, Ctrl+0 (11) back
    for _ in 0..20 {
        shortcut(&mut b, 12, 2);
    }
    assert_eq!(b.engine().zoom(tab), Some(ultar_web::ipc::ZOOM_MIN));
    shortcut(&mut b, 13, 2);
    assert_eq!(b.engine().zoom(tab), Some(ultar_web::ipc::ZOOM_MIN + 10));
    shortcut(&mut b, 11, 2);
    assert_eq!(b.engine().zoom(tab), Some(100));
    // a new tab starts at 100 %
    shortcut(&mut b, 20, 2);
    assert_eq!(b.state().tabs.active().unwrap().zoom, 100);
}
