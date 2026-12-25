//! Board BrowserMenu (OFFEN-PLAN 9.16, B23): `browser.menu` and `browser.zoom` driven
//! through the real window over the test engine.

mod common;

use common::*;
use ultar_ui::event::{Event, PointerButton};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Lang;
use ultar_web::app::Browser;
use ultar_web::chrome::Act;
use ultar_web::engine::test_engine::TestEngine;
use ultar_web::engine::EngineEvent;

/// A page opens a tab between the press and the release: the button closes the tab it stood for,
/// and then the new one comes. A menu that is open stays open.
#[test]
fn what_the_engine_tells_waits_for_the_release() {
    let mut b = browser(Lang::En, ThemeKind::Light);
    open(&mut b, "https://code-craft.tech/");
    let first = b.state().tabs.active().unwrap().engine;
    let node = b.chrome().new_tab;
    click(&mut b, node);
    let popup = |b: &mut Browser<TestEngine>| {
        let url = "https://popup.example/".to_owned();
        let opener = b.state().tabs.list()[0].engine;
        b.engine_mut().report(EngineEvent::NewTab { opener, url });
        b.pump(None).unwrap();
    };
    let close = b.chrome().tabs[0].1;
    let (pos, button) = (center(&mut b, close), PointerButton::Primary);
    b.pointer(Event::PointerDown { pos, button }).unwrap();
    popup(&mut b);
    assert_eq!(b.chrome().tabs[0].1, close, "the window waits");
    b.pointer(Event::PointerUp { pos, button }).unwrap();
    assert_eq!(b.state().tabs.index_of(first), None, "that tab closed");
    b.pump(None).unwrap();
    assert_eq!(
        b.state().tabs.active().unwrap().url,
        "https://popup.example/"
    );
    let menu = b.chrome().menu;
    click(&mut b, menu);
    popup(&mut b);
    assert_eq!(b.ui().menu_owner(), Some(menu));
    assert_eq!(b.chrome().tabs.len(), 2);
    click(&mut b, menu);
    assert_eq!(b.chrome().tabs.len(), 3);
}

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

/// The menu node named by the catalog key `key` (a command, or the group of a row of buttons;
/// the arguments of the label do not count).
fn menu_node(b: &mut Browser<TestEngine>, key: &str) -> Option<ultar_ui::ui::A11yNode> {
    let named = |n: &ultar_ui::ui::A11yNode| matches!(&n.name, Some(ultar_ui::widgets::Label::Key { key: k, .. }) if k == key);
    b.ui_mut()
        .a11y_tree()
        .into_iter()
        .find(|n| n.part.is_some() && named(n))
}

/// A key the menu (the UI) gets: the page has not got the keyboard while a menu is open.
fn menu_key(b: &mut Browser<TestEngine>, key: ultar_ui::event::Key) {
    let input = ultar_web::engine::KeyInput {
        code: 0,
        character: 0,
        modifiers: 0,
        pressed: true,
    };
    let event = ultar_ui::event::Event::Key {
        key,
        modifiers: ultar_ui::event::Modifiers::NONE,
    };
    b.key(input, Some(event)).unwrap();
    b.pump(None).unwrap();
}

/// Board BrowserMenu: the zoom is one row "Zoom  [−] 100 % [+]" – a group named "Zoom" with
/// three buttons; a click on "+" makes the page larger; on the start page the row is greyed
/// out. Counter-check: a click on the row's own label chooses nothing.
#[test]
fn the_zoom_is_one_row_of_buttons() {
    use ultar_ui::event::PointerButton;
    use ultar_ui::ui::Role;
    let mut b = browser(Lang::En, ThemeKind::Light);
    // the start page: the row is there, greyed out, its buttons too
    let menu = b.chrome().menu;
    click(&mut b, menu);
    let row = menu_node(&mut b, "web.menu.zoom").expect("the zoom row");
    assert_eq!(row.role, Role::Group);
    assert!(row.state.disabled);
    let larger = menu_node(&mut b, "web.menu.zoom_in").unwrap();
    assert!(larger.state.disabled && larger.role == Role::MenuItem);
    click_at(&mut b, larger.rect.center(), PointerButton::Primary);
    assert_eq!(b.state().tabs.active().unwrap().zoom, 100);
    b.ui_mut().close_menu();

    open(&mut b, "https://code-craft.tech/");
    let tab = b.state().tabs.active().unwrap().engine;
    let menu = b.chrome().menu;
    click(&mut b, menu);
    // the three buttons sit in the row, in reading order, after its label
    let row = menu_node(&mut b, "web.menu.zoom").unwrap();
    let [smaller, reset, larger] = [
        "web.menu.zoom_out",
        "web.menu.zoom_reset",
        "web.menu.zoom_in",
    ]
    .map(|k| menu_node(&mut b, k).unwrap());
    for button in [&smaller, &reset, &larger] {
        assert!(row.rect.contains(button.rect.center()), "inside the row");
        assert!(!button.state.disabled);
    }
    assert!(smaller.rect.x < reset.rect.x && reset.rect.x < larger.rect.x);
    assert_eq!(smaller.position, Some((1, 3)));
    // the row's own label chooses nothing; the menu stays open
    let label = ultar_ui::Point::new(row.rect.x + 8.0, row.rect.center().y);
    click_at(&mut b, label, PointerButton::Primary);
    assert_eq!(b.state().tabs.active().unwrap().zoom, 100);
    assert_eq!(b.ui().menu_owner(), Some(menu), "still open");
    // "+" makes the page larger and closes the menu
    click_at(&mut b, larger.rect.center(), PointerButton::Primary);
    assert_eq!(b.engine().zoom(tab), Some(110));
    assert_eq!(b.ui().menu_owner(), None);
}

/// Board BrowserMenu, the zoom row by keys: Z goes to the row ("−" first), the arrows move
/// between its buttons (not past the end), Enter chooses; at the smallest zoom "−" is greyed
/// out and skipped.
#[test]
fn the_keys_move_between_the_buttons_of_the_zoom_row() {
    use ultar_ui::event::Key;
    let mut b = browser(Lang::En, ThemeKind::Light);
    open(&mut b, "https://code-craft.tech/");
    let tab = b.state().tabs.active().unwrap().engine;
    shortcut(&mut b, 13, 2);
    assert_eq!(b.engine().zoom(tab), Some(110));
    let menu = b.chrome().menu;
    click(&mut b, menu);
    menu_key(&mut b, Key::Char('z'));
    assert!(
        menu_node(&mut b, "web.menu.zoom_out")
            .unwrap()
            .state
            .focused
    );
    menu_key(&mut b, Key::ArrowRight);
    menu_key(&mut b, Key::ArrowRight);
    assert!(menu_node(&mut b, "web.menu.zoom_in").unwrap().state.focused);
    menu_key(&mut b, Key::ArrowRight);
    assert!(
        menu_node(&mut b, "web.menu.zoom_in").unwrap().state.focused,
        "the end stays"
    );
    menu_key(&mut b, Key::ArrowLeft);
    assert!(
        menu_node(&mut b, "web.menu.zoom_reset")
            .unwrap()
            .state
            .focused
    );
    menu_key(&mut b, Key::Enter);
    assert_eq!(b.engine().zoom(tab), Some(100), "back to 100 %");

    // at the smallest zoom "−" is greyed out and the keys skip it
    for _ in 0..20 {
        shortcut(&mut b, 12, 2);
    }
    click(&mut b, menu);
    assert!(
        menu_node(&mut b, "web.menu.zoom_out")
            .unwrap()
            .state
            .disabled
    );
    menu_key(&mut b, Key::Char('z'));
    assert!(
        menu_node(&mut b, "web.menu.zoom_reset")
            .unwrap()
            .state
            .focused
    );
}
