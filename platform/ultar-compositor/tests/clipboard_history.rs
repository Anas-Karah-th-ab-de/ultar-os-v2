//! The clipboard's history (`ui.clipboard-history`, OFFEN-PLAN 11.14): the desktop shell is told
//! of every copy, reads it, offers an earlier one again and has it pasted where the person types.
//! A password never gets there, and while the screen is locked nothing is read or pasted.

mod common;

use common::*;
use ultar_compositor::config::RightsTable;
use ultar_compositor::{Compositor, Config};
use ultar_surface::proto::{ErrorCode, Event, Modifiers, Request, CLIP_TEXT_MIME};

const SHELL: u32 = 816;
const BRIDGE: u32 = 833;

fn world() -> Compositor {
    let rights = "816 = \"ui.shell, ui.clipboard-history\"\n833 = \"ui.clipboard-bridge\"\n\
                  814 = \"ui.lock-screen\"\n";
    let config = Config {
        lang: ultar_ui::Lang::En,
        inline_only: true,
        cursor: false,
        rights: RightsTable::parse(rights).unwrap(),
        ..Config::default()
    };
    compositor(config, &[(320, 200)])
}

fn text() -> Vec<String> {
    vec![CLIP_TEXT_MIME.to_owned()]
}

/// A new window of `peer` that has the keys.
fn in_front(peer: &mut Peer, comp: &mut Compositor, id: u32) {
    let before: Vec<_> = comp.state.windows.iter().map(|w| w.key).collect();
    peer.window(comp, id, 0x0000ff);
    let new = comp.state.windows.iter().find(|w| !before.contains(&w.key));
    let key = new.expect("its window").key;
    comp.state.focus_window(key);
    peer.pump(comp);
    peer.take();
}

/// The serial of a press that `peer` gets.
fn press(peer: &mut Peer, comp: &mut Compositor) -> u32 {
    key(comp, 28, true);
    key(comp, 28, false);
    peer.pump(comp);
    let press = peer.take().into_iter().find_map(|e| match e {
        Event::Key {
            serial, state: 1, ..
        } => Some(serial),
        _ => None,
    });
    press.expect("the press")
}

fn copies(app: &mut Peer, comp: &mut Compositor, mimes: Vec<String>) {
    let serial = press(app, comp);
    app.send(&Request::SetSelection { serial, mimes });
    app.pump(comp);
}

/// Answers the question for what was copied.
fn gives(owner: &mut Peer, comp: &mut Compositor, text: &str) {
    owner.pump(comp);
    let asked = owner.take().into_iter().find_map(|e| match e {
        Event::SendRequest { transfer, .. } => Some(transfer),
        _ => None,
    });
    owner.send(&Request::SendData {
        transfer: asked.expect("asked for the text"),
        data: text.as_bytes().to_vec(),
        last: true,
    });
    owner.pump(comp);
}

/// What `peer` was told: the copies (their types, confidential) and the text that came.
fn heard(peer: &mut Peer, comp: &mut Compositor) -> (Vec<(Vec<String>, bool)>, Option<String>) {
    peer.pump(comp);
    let (mut told, mut came) = (Vec::new(), None);
    for e in peer.take() {
        match e {
            Event::SelectionChange {
                mimes,
                confidential,
            } => told.push((mimes, confidential)),
            Event::Data { data, .. } => came = Some(String::from_utf8(data).unwrap()),
            Event::TransferCancelled { .. } => came = Some("nothing".into()),
            Event::Error { code } => panic!("its connection is lost: {code:?}"),
            _ => {}
        }
    }
    (told, came)
}

fn read(shell: &mut Peer) {
    shell.send(&Request::BridgeReadSelection {
        mime: CLIP_TEXT_MIME.into(),
    });
}

#[test]
fn an_earlier_copy_is_chosen_and_pasted_where_the_person_types() {
    let mut comp = world();
    let mut shell = Peer::hello_as(&mut comp, SHELL);
    let mut bridge = Peer::hello_as(&mut comp, BRIDGE);
    let mut app = Peer::hello(&mut comp);
    in_front(&mut app, &mut comp, 1);
    let window = comp.state.windows[0].key;
    copies(&mut app, &mut comp, text());
    assert_eq!(heard(&mut shell, &mut comp).0, [(text(), false)]);
    read(&mut shell);
    shell.pump(&mut comp);
    gives(&mut app, &mut comp, "first copy");
    let came = heard(&mut shell, &mut comp).1;
    assert_eq!(came.as_deref(), Some("first copy"));
    heard(&mut bridge, &mut comp);

    // the history comes up, an entry is chosen, the window is in front again
    in_front(&mut shell, &mut comp, 1);
    let serial = press(&mut shell, &mut comp);
    shell.send(&Request::BridgeSetSelection { mimes: text() });
    shell.pump(&mut comp);
    let told = heard(&mut bridge, &mut comp).0;
    assert_eq!(told, [(text(), false)], "the paired devices get it again");
    comp.state.focus_window(window);
    shell.send(&Request::ClipboardPaste { serial });
    shell.pump(&mut comp);
    app.pump(&mut comp);
    let keys: Vec<_> = (app.take().into_iter())
        .filter_map(|e| match e {
            Event::Key {
                code,
                state,
                modifiers,
                character,
                serial,
                ..
            } => Some((
                code,
                state,
                modifiers.has(Modifiers::CTRL),
                character,
                serial,
            )),
            _ => None,
        })
        .collect();
    let shape: Vec<_> = keys.iter().map(|k| (k.0, k.1, k.2, k.3)).collect();
    let v = u32::from('v');
    let down = [(29, 1, true, 0), (47, 1, true, v)];
    assert_eq!(
        shape,
        [down, [(47, 0, true, 0), (29, 0, false, 0)]].concat()
    );
    // the app pastes for this press, and the shell is asked for the text
    app.send(&Request::ReadSelection {
        serial: keys[1].4,
        mime: CLIP_TEXT_MIME.into(),
    });
    app.pump(&mut comp);
    gives(&mut shell, &mut comp, "first copy");
    let came = heard(&mut app, &mut comp).1;
    assert_eq!(came.as_deref(), Some("first copy"));
}

#[test]
fn what_came_from_another_device_is_in_the_history_too() {
    let mut comp = world();
    let mut shell = Peer::hello_as(&mut comp, SHELL);
    let mut bridge = Peer::hello_as(&mut comp, BRIDGE);
    bridge.send(&Request::BridgeSetSelection { mimes: text() });
    bridge.pump(&mut comp);
    assert_eq!(heard(&mut shell, &mut comp).0, [(text(), false)]);
    read(&mut shell);
    // a second question while the first is on its way is answered with nothing, not an error
    read(&mut shell);
    shell.pump(&mut comp);
    let second = heard(&mut shell, &mut comp).1;
    assert_eq!(second.as_deref(), Some("nothing"));
    gives(&mut bridge, &mut comp, "from the phone");
    let came = heard(&mut shell, &mut comp).1;
    assert_eq!(came.as_deref(), Some("from the phone"));
}

#[test]
fn a_password_never_gets_into_the_history() {
    let mut comp = world();
    let mut shell = Peer::hello_as(&mut comp, SHELL);
    let mut app = Peer::hello(&mut comp);
    in_front(&mut app, &mut comp, 1);
    // a password manager marks its copy
    let marked = vec![
        CLIP_TEXT_MIME.to_owned(),
        ultar_surface::proto::CONFIDENTIAL_MIME.to_owned(),
    ];
    copies(&mut app, &mut comp, marked.clone());
    assert_eq!(heard(&mut shell, &mut comp).0, [(marked, true)]);
    read(&mut shell);
    let came = heard(&mut shell, &mut comp).1;
    assert_eq!(came.as_deref(), Some("nothing"));
    // and a copy out of a password field is one by itself
    let surface = comp.state.windows[0].key.surface;
    app.send(&Request::TextInput {
        surface,
        enabled: true,
        purpose: 2,
    });
    app.pump(&mut comp);
    copies(&mut app, &mut comp, text());
    assert_eq!(heard(&mut shell, &mut comp).0, [(text(), true)]);
    read(&mut shell);
    let came = heard(&mut shell, &mut comp).1;
    assert_eq!(came.as_deref(), Some("nothing"));
}

#[test]
fn a_locked_screen_gives_nothing_and_a_paste_needs_the_press_that_chose_it() {
    let mut comp = world();
    let mut shell = Peer::hello_as(&mut comp, SHELL);
    let mut app = Peer::hello(&mut comp);
    in_front(&mut shell, &mut comp, 1);
    let serial = press(&mut shell, &mut comp);
    in_front(&mut app, &mut comp, 1);
    let mut keys = |comp: &mut Compositor, shell: &mut Peer, serial| {
        shell.send(&Request::ClipboardPaste { serial });
        shell.pump(comp);
        app.pump(comp);
        app.take_keys()
    };
    assert_eq!(keys(&mut comp, &mut shell, serial), 0, "it offered nothing");
    shell.send(&Request::BridgeSetSelection { mimes: text() });
    shell.pump(&mut comp);
    assert_eq!(keys(&mut comp, &mut shell, serial + 1000), 0, "no press");
    assert_eq!(keys(&mut comp, &mut shell, serial), 4);

    let _lock_screen = Peer::hello_as(&mut comp, 814);
    assert!(comp.state.lock());
    assert_eq!(keys(&mut comp, &mut shell, serial), 0);
    read(&mut shell);
    shell.send(&Request::BridgeSetSelection { mimes: text() });
    let came = heard(&mut shell, &mut comp).1;
    assert_eq!(came.as_deref(), Some("nothing"), "too late is no mistake");
}

#[test]
fn an_app_cannot_have_something_pasted() {
    let mut comp = world();
    let mut app = Peer::hello(&mut comp);
    in_front(&mut app, &mut comp, 1);
    let serial = press(&mut app, &mut comp);
    app.send(&Request::ClipboardPaste { serial });
    app.pump(&mut comp);
    assert_eq!(app.error(), Some(ErrorCode::Permission));
}
