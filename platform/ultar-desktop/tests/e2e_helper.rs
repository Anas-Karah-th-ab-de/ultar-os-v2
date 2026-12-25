//! End to end (OFFEN-PLAN 5.4): the desktop's shell with the real compositor (headless) and the
//! bus, a stand-in in the place of the helper. A click on the figure opens the helper's sheet, what
//! is typed there reaches the helper, and the edges of the screen glow from the request until its
//! answer – no longer. With `ULTAR_SHOTS_DIR` set, the screen is written there as
//! `helper-glow.png`.

mod helper_world;

use helper_world::{World, H, LIMIT, W};
use std::sync::atomic::Ordering;
use ultar_bus::messages::agent::{Card, CardState, Progress};
use ultar_desktop::model::{time::Clock, Open};
use ultar_ui::tokens::ColorRole;

/// "mute" and Enter as key codes (US layout).
const MUTE: [u16; 5] = [50, 22, 20, 18, 28];

/// The sheet opened with a click on the figure, "mute" typed into it.
fn typed() -> World {
    let mut w = World::new();
    w.until("the figure", |w| w.popup().is_some());
    assert_eq!(w.comp.state.glow(), None);
    let at = w.popup().unwrap();
    w.click(at);
    w.until("the sheet", |w| w.seen.lock().unwrap().0 == Open::Helper);
    for code in &MUTE[..4] {
        w.key(*code);
    }
    w.until("typed", |w| w.seen.lock().unwrap().1 == "mute");
    w
}

/// Asked, the sheet closed, then the answer: it comes as a banner that stays its seconds, with
/// the time of day (test VM, 25.12.2026: gone at once, and "00:26" in the list).
#[test]
fn an_answer_after_the_sheet_is_closed_is_a_banner() {
    let mut w = typed();
    w.key(MUTE[4]);
    w.until("the glow", |w| {
        w.comp.state.glow() == Some(ColorRole::Accent)
    });
    w.click((W as f32 / 3.0, H as f32 / 3.0));
    w.until("the sheet closed", |w| {
        w.seen.lock().unwrap().0 != Open::Helper
    });
    w.answers.store(true, Ordering::SeqCst);
    w.until("the banner", |w| !w.seen.lock().unwrap().2.is_empty());
    w.pump(1_500);
    let came = w.seen.lock().unwrap().2.clone();
    let now = ultar_desktop::model::time::SystemClock::default().now_ms();
    assert!(
        came.len() == 1 && now.abs_diff(came[0]) < 60_000,
        "{came:?}"
    );
}

/// The helper waits for the person in another window (the choice of a file to send, the system
/// dialog): the sheet makes room, it lay over "Choose" and kept the keyboard (two devices in
/// QEMU, 25.12.2026). The request goes on, its answer comes as a banner.
#[test]
fn the_sheet_makes_room_for_the_window_that_asks_the_person() {
    let mut w = typed();
    w.key(MUTE[4]);
    assert_eq!(w.asked.recv_timeout(LIMIT).unwrap(), "mute");
    w.pump(300);
    assert_eq!(w.seen.lock().unwrap().0, Open::Helper, "nobody asks yet");
    let waiting = Progress::Waiting("send_file".into());
    w.helper.publish(&waiting).unwrap();
    w.until("the sheet away", |w| w.seen.lock().unwrap().0 == Open::None);
    assert_eq!(
        w.comp.state.glow(),
        Some(ColorRole::Accent),
        "it still works"
    );
    w.answers.store(true, Ordering::SeqCst);
    w.until("the answer", |w| !w.seen.lock().unwrap().2.is_empty());
}

#[test]
fn the_screen_glows_from_the_request_until_the_answer() {
    let mut w = typed();
    assert_eq!(w.comp.state.glow(), None, "nothing works yet");
    w.key(MUTE[4]);
    w.until("the glow", |w| {
        w.comp.state.glow() == Some(ColorRole::Accent)
    });
    assert_eq!(w.asked.recv_timeout(LIMIT).unwrap(), "mute");
    let card = |state| Card {
        id: 5,
        state,
        ..Card::default()
    };
    w.helper.publish(&card(CardState::Working)).unwrap();
    w.pump(300);
    w.picture("helper-glow.png");
    w.answers.store(true, Ordering::SeqCst);
    w.helper.publish(&card(CardState::Done)).unwrap();
    w.until("the glow gone", |w| w.comp.state.glow().is_none());
}
