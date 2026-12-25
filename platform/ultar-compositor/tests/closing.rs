//! The shell's list says of a window that its app was asked to close it: the launcher then knows
//! that an app that ends was wanted to (`ultar-launcher`, `windows.rs`). Only for a while – the
//! person may have answered "Save the changes?" with "Cancel" and gone on.

mod common;

use common::*;
use ultar_compositor::{Compositor, Config, RightsTable};
use ultar_surface::proto::{Event, Request, Rights, ShellWindow, WindowAction};

const SHELL_UID: u32 = 5001;
const APP_UID: u32 = 5003;

/// The windows as the shell was told last.
fn told(comp: &mut Compositor, shell: &mut Peer) -> Vec<ShellWindow> {
    shell.pump(comp);
    let list = shell.events.iter().rev().find_map(|e| match e {
        Event::WindowsChanged { windows } => Some(windows.clone()),
        _ => None,
    });
    list.expect("a window list")
}

#[test]
fn the_list_names_a_window_that_was_asked_to_close_for_a_minute() {
    let mut rights = RightsTable::default();
    rights.grant(SHELL_UID, Rights::SHELL);
    let config = Config {
        rights,
        ..test_config()
    };
    let mut comp = compositor(config, &[(1280, 800)]);
    let mut shell = Peer::hello_as(&mut comp, SHELL_UID);
    let mut app = Peer::hello_as(&mut comp, APP_UID);
    app.window(&mut comp, 1, 0x20_4060);
    app.window(&mut comp, 2, 0xc0_8020);
    let closing = |list: &[ShellWindow]| list.iter().map(|w| w.closing).collect::<Vec<_>>();
    let list = told(&mut comp, &mut shell);
    assert_eq!(closing(&list), [false, false]);
    let ask = |comp: &mut Compositor, shell: &mut Peer| {
        shell.send(&Request::WindowAction {
            window: list[0].id,
            action: WindowAction::Close,
        });
        closing(&told(comp, shell))
    };
    assert_eq!(ask(&mut comp, &mut shell), [true, false]);
    app.pump(&mut comp);
    let asked = |e: &&Event| matches!(e, Event::CloseRequested { .. });
    assert_eq!(app.events.iter().filter(asked).count(), 1);
    // it is still there after a minute: the person went on with it …
    comp.state.now += 60_000;
    let list = told(&mut comp, &mut shell);
    assert_eq!(closing(&list), [false, false]);
    // … and asks again
    assert_eq!(ask(&mut comp, &mut shell), [true, false]);
}
