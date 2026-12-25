//! End to end (OFFEN-PLAN 5.3b): the desktop's shell with the real compositor (headless) and the
//! bus, a stand-in in the place of the helper, which proposes something. Its card stands over the
//! desktop for a few seconds and then waits in the list behind the clock; "Do it" reaches the
//! helper from both, clicked where the golden button is on the screen (test device, 25.12.2026:
//! the click went where the card had just been, and nothing happened). With `ULTAR_SHOTS_DIR` set
//! the screen is written there as `suggestion-card.png` and `suggestion-list.png`.

mod helper_world;

use helper_world::{World, H, LIMIT, W};
use std::time::Instant;
use ultar_bus::messages::agent_suggest::Suggestion;
use ultar_bus::{Text, TextArg};
use ultar_desktop::model::Open;

/// Super and N (the list behind the clock) as key codes.
const LIST: (u16, u16) = (125, 49);

fn cards(w: &World) -> usize {
    w.seen.lock().unwrap().2.len()
}

/// The helper proposes to open an app, and its card stands over the desktop.
fn proposes(w: &mut World) {
    w.until("the figure", |w| w.popup().is_some());
    assert!(w.golden().is_empty(), "nothing golden yet");
    let text = Text::key("agent.suggest.open_app");
    let text = text.with(TextArg::Verbatim("files".into()));
    w.helper.publish(&Suggestion { id: 7, text }).unwrap();
    w.until("the card", |w| cards(w) == 1);
}

/// The one golden button on the screen, as soon as it is drawn.
fn do_it(w: &mut World) -> (f32, f32) {
    let start = Instant::now();
    loop {
        match w.golden()[..] {
            [button] => return button,
            ref other => assert!(start.elapsed() < LIMIT, "no golden button: {other:?}"),
        }
        w.pump(50);
    }
}

#[test]
fn do_it_on_the_card_over_the_desktop_reaches_the_helper() {
    let mut w = World::new();
    proposes(&mut w);
    let button = do_it(&mut w);
    w.picture("suggestion-card.png");
    w.click(button);
    assert_eq!(w.told.recv_timeout(LIMIT).unwrap(), (7, true));
    w.until("the card away", |w| cards(w) == 0);
}

#[test]
fn do_it_in_the_list_behind_the_clock_reaches_the_helper_when_the_card_is_gone() {
    let mut w = World::new();
    proposes(&mut w);
    let over_the_desktop = do_it(&mut w);
    w.until("the card gone by itself", |w| cards(w) == 0);
    w.pump(500);
    // where it was there is nothing to click any more
    assert!(w.golden().is_empty());
    w.click(over_the_desktop);
    w.pump(500);
    assert!(w.told.try_recv().is_err(), "nobody clicked a button");
    // it waits in the list, with its buttons, and only there
    w.chord(LIST.0, LIST.1);
    w.until("the list", |w| w.seen.lock().unwrap().0 == Open::Calendar);
    let button = do_it(&mut w);
    w.picture("suggestion-list.png");
    let apart = (button.1 - over_the_desktop.1).abs();
    assert!(apart > 100.0, "{button:?} {over_the_desktop:?}");
    w.click(button);
    assert_eq!(w.told.recv_timeout(LIMIT).unwrap(), (7, true));
    w.pump(500);
    assert!(w.golden().is_empty(), "the card is still in the list");
}

/// With the pointer on it the card stays, until the pointer goes (the check on the device needs
/// longer to read the screen than the card stands by itself).
#[test]
fn the_card_stays_while_the_pointer_is_on_it() {
    let mut w = World::new();
    proposes(&mut w);
    let (x, y) = do_it(&mut w);
    w.point((x, y - 60.0));
    w.pump(6_000);
    assert_eq!(cards(&w), 1, "it went under the pointer");
    w.point((W as f32 / 2.0, H as f32 / 2.0));
    w.until("the card gone by itself", |w| cards(w) == 0);
}
