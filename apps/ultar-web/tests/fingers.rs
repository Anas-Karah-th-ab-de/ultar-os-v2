//! A finger in the browser. On the page a tap is a click, the page goes with a finger that moves,
//! and one that rests opens the page's menu; in the window's own controls it presses what is
//! under it. Before, a finger did nothing at all on a page. Headless over the test engine.

mod common;

use common::*;
use ultar_ui::event::Event;
use ultar_ui::finger::HOLD;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::{Lang, Point};
use ultar_web::app::Browser;
use ultar_web::engine::test_engine::{Recorded, TestEngine};
use ultar_web::engine::PointerInput;

/// A browser on a page, and the place (100, 200) of the page in the window.
fn on_a_page() -> (Browser<TestEngine>, Point) {
    let mut b = browser(Lang::En, ThemeKind::Light);
    open(&mut b, "a.example");
    let page = b.chrome().page.unwrap();
    b.ui_mut().layout();
    let rect = b.ui().rect(page).unwrap();
    (b, Point::new(rect.x + 100.0, rect.y + 200.0))
}

/// What the page got of the pointer.
fn got(b: &Browser<TestEngine>) -> Vec<PointerInput> {
    let all = b.engine().recorded().iter();
    let pointer = |r: &Recorded| match r {
        Recorded::Pointer(_, input) => Some(*input),
        _ => None,
    };
    all.filter_map(pointer).collect()
}

fn down(b: &mut Browser<TestEngine>, pos: Point) {
    b.pointer(Event::TouchDown { id: 1, pos }).unwrap();
}

fn to(b: &mut Browser<TestEngine>, pos: Point) {
    b.pointer(Event::TouchMove { id: 1, pos }).unwrap();
}

fn up(b: &mut Browser<TestEngine>, pos: Point) {
    b.pointer(Event::TouchUp { id: 1, pos }).unwrap();
}

/// The pointer comes to (100, 200) of the page and presses `button`.
fn pressed(button: u8) -> [PointerInput; 3] {
    let (x, y) = (100.0, 200.0);
    [
        PointerInput::Move { x, y },
        PointerInput::Down { x, y, button },
        PointerInput::Up { x, y, button },
    ]
}

#[test]
fn a_tap_on_the_page_is_a_click_there() {
    let (mut b, pos) = on_a_page();
    let address = b.chrome().address;
    b.ui_mut().focus(address).unwrap();
    down(&mut b, pos);
    assert_eq!(got(&b), [], "it may still move");
    up(&mut b, pos);
    assert_eq!(got(&b), pressed(1));
    assert_eq!(b.ui().focused(), b.chrome().page, "the page is typed in");
}

#[test]
fn the_page_goes_with_the_finger() {
    let (mut b, pos) = on_a_page();
    down(&mut b, pos);
    to(&mut b, Point::new(pos.x - 5.0, pos.y - 60.0));
    // beyond the page it goes on
    to(&mut b, Point::new(pos.x - 5.0, -20.0));
    up(&mut b, Point::new(pos.x - 5.0, -20.0));
    let (x, y) = (100.0, 200.0);
    let rest = pos.y - 60.0 + 20.0;
    let rolls = |dx, dy| PointerInput::Scroll { x, y, dx, dy };
    // upwards: towards the end of the page, and to its side as well
    assert_eq!(got(&b), [rolls(5.0, 60.0), rolls(0.0, rest)]);
}

#[test]
fn a_finger_that_rests_opens_the_menu_of_the_page() {
    let (mut b, pos) = on_a_page();
    down(&mut b, pos);
    b.tick(1).unwrap();
    assert_eq!(got(&b), []);
    std::thread::sleep(HOLD);
    b.tick(2).unwrap();
    assert_eq!(got(&b), pressed(3), "while the finger is down");
    up(&mut b, pos);
    assert_eq!(got(&b).len(), 3, "and no click after it");
}

#[test]
fn the_browsers_own_controls_keep_their_finger() {
    let (mut b, on_page) = on_a_page();
    let new_tab = b.chrome().new_tab;
    let pos = center(&mut b, new_tab);
    down(&mut b, pos);
    up(&mut b, pos);
    b.pump(None).unwrap();
    assert_eq!(b.state().tabs.len(), 2, "a new tab");
    // a finger that came down on the bar does not move the page
    let (mut c, _) = on_a_page();
    let pos = center(&mut c, new_tab);
    down(&mut c, pos);
    to(&mut c, on_page);
    up(&mut c, on_page);
    assert_eq!(got(&c), []);
    // an open menu is above the page: the finger closes it, and the page is not told
    let menu = c.chrome().menu;
    let pos = center(&mut c, menu);
    down(&mut c, pos);
    up(&mut c, pos);
    assert!(c.ui().menu_owner().is_some(), "the menu is open");
    down(&mut c, on_page);
    up(&mut c, on_page);
    assert!(c.ui().menu_owner().is_none(), "and closed");
    assert_eq!(got(&c), []);
}
