//! Programs that know only X11 (OFFEN-PLAN 3.21), real ones of the Linux area behind the real bridge
//! and compositor: the X server of their cell gives them windows, menus, the keyboard and the
//! clipboard, and lets no other user in. `ULTAR_LINUX_AREA`: an area built with
//! `TEST_EXTRA="nedit xterm xclip"` (`tools/foreign/linux-e2e.sh`); root, for the view of it.
//! Without it the tests say so. Pictures: `ULTAR_WAYLAND_SHOTS`.

mod common;

use common::area::area_with;
use common::hand::{Edges, CTRL, LONG};
use common::native::Peer;
use common::{alt_tab, Harness};
use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixStream};
use std::path::Path;
use std::time::Duration;
use ultar_surface::proto::{Event, Request, CLIP_TEXT_MIME, MAX_CHUNK};

const GREEN: u32 = 0xFF22_AA44;
const SOON: Duration = Duration::from_secs(20);
const ENTER: u16 = 28;

fn text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// The X servers of this machine in the name space without files: the number of the socket each one
/// listens at and its name (a name comes again as soon as its server is gone).
fn displays() -> BTreeSet<(String, String)> {
    // (other programs give their sockets names that are no text)
    let sockets = std::fs::read("/proc/net/unix").unwrap_or_default();
    let sockets = String::from_utf8_lossy(&sockets).into_owned();
    let lines = sockets
        .lines()
        .filter_map(|l| l.split_once(" @/tmp/.X11-unix/"));
    lines
        .filter_map(|(socket, n)| {
            // Num RefCount Protocol Flags Type St Inode
            let fields: Vec<&str> = socket.split_whitespace().collect();
            let listens = fields.get(3) == Some(&"00010000");
            let number = fields.get(6).filter(|_| listens)?;
            Some((number.to_string(), format!("/tmp/.X11-unix/{n}")))
        })
        .collect()
}

/// Whether the server at `display` takes this process, another user than the app's, as a program.
fn lets_in(display: &str) -> bool {
    let address = SocketAddr::from_abstract_name(display).unwrap();
    let Ok(mut stream) = UnixStream::connect_addr(&address) else {
        return false;
    };
    // the greeting of X11 11.0 in little-endian numbers, without a key
    let greeting = [b'l', 0, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let mut answer = [0];
    stream.set_read_timeout(Some(SOON)).unwrap();
    let heard = stream
        .write_all(&greeting)
        .and_then(|()| stream.read_exact(&mut answer));
    heard.is_ok() && answer != [0]
}

/// Another app beside the program, with its own window (which does not take the keyboard from the
/// one the person works in).
fn other(h: &mut Harness) -> Peer {
    let mut peer = Peer::connect(&mut h.comp);
    peer.pump(&mut h.comp);
    peer.window(&mut h.comp, (120, 80), GREEN);
    peer
}

/// The person pastes in the other app; what it reads.
fn pasted(h: &mut Harness, peer: &mut Peer) -> Vec<u8> {
    alt_tab(h);
    h.tap(30);
    peer.pump(&mut h.comp);
    let mime = CLIP_TEXT_MIME.to_owned();
    let serial = peer.last_serial();
    peer.events.clear();
    peer.send(&Request::ReadSelection { serial, mime });
    let (mut got, mut over) = (Vec::new(), false);
    let end = std::time::Instant::now() + SOON;
    while !over && std::time::Instant::now() < end {
        peer.pump(&mut h.comp);
        for event in peer.events.drain(..) {
            match event {
                Event::Data { data, last, .. } => {
                    got.extend_from_slice(&data);
                    over |= last;
                }
                Event::TransferCancelled { .. } | Event::Error { .. } => over = true,
                _ => {}
            }
        }
    }
    got
}

/// The person copies `what` in the other app and goes back to the program.
fn copies(h: &mut Harness, peer: &mut Peer) {
    h.tap(30);
    peer.pump(&mut h.comp);
    let serial = peer.last_serial();
    let mimes = vec![CLIP_TEXT_MIME.to_owned()];
    peer.send(&Request::SetSelection { serial, mimes });
    peer.pump(&mut h.comp);
    alt_tab(h);
    h.pump(500);
}

/// The other app gives `what` until `done`.
fn gives(h: &mut Harness, peer: &mut Peer, what: &[u8], done: impl Fn() -> bool) -> bool {
    let mut chunks = what.chunks(MAX_CHUNK).peekable();
    let end = std::time::Instant::now() + SOON;
    while !done() && std::time::Instant::now() < end {
        peer.pump(&mut h.comp);
        for event in std::mem::take(&mut peer.events) {
            if let Event::SendRequest { transfer, .. } = event {
                let data = chunks.next().unwrap_or_default().to_vec();
                let last = chunks.peek().is_none();
                peer.send(&Request::SendData {
                    transfer,
                    data,
                    last,
                });
            }
        }
    }
    done()
}

fn width((x0, _, x1, _): Edges) -> u32 {
    x1 - x0
}

/// Window, pointer, keyboard, menu, size and end, with an editor of the old kind (Motif).
#[test]
fn an_x11_editor_is_used_like_any_window() {
    let Some(area) = area_with("/usr/bin/nedit") else {
        return;
    };
    let others = displays();
    let state = [("letter.txt", "dear reader")];
    let program = ["/usr/bin/nedit", "/run/home/letter.txt"];
    let mut h = Harness::in_area("x11-nedit", &area, (&program, &state), None);
    let empty = h.frame().data().to_vec();
    let edges = h.first_window(&empty, "x11-nedit");
    let own = displays().difference(&others).next().cloned();
    let own = own.expect("the cell has a display");
    assert!(!lets_in(&own.1), "another user is not let in");

    let letter = h.home().join("letter.txt");
    let (x0, y0, x1, y1) = edges;
    h.click(f64::from(x0 + x1) / 2.0, f64::from(y0 + y1) / 2.0);
    h.with(&[CTRL], 102);
    h.write("ultar ");
    h.pump(300);
    h.with(&[CTRL], 31);
    let saved = h.pump_until(LONG, |_| text(&letter) == "ultar dear reader\n");
    h.pump(500);
    h.shot("x11-nedit-typed");
    assert!(saved, "typed and saved: {:?}", text(&letter));

    // its menu opens where the person clicks, and goes again
    let calm = h.frame().data().to_vec();
    h.click(f64::from(x0 + 20), f64::from(y0 + 50));
    let open = h.pump_until(SOON, |h| h.changed(&calm).0 > 8_000);
    h.pump(500);
    h.shot("x11-nedit-menu");
    assert!(open, "the menu ({:?})", h.changed(&calm));
    h.tap(1);
    let gone = h.pump_until(SOON, |h| h.changed(&calm).0 < 4_000);
    assert!(gone, "the menu goes ({:?})", h.changed(&calm));

    // Super+Up: larger, and the program fills it
    h.with(&[125], 103);
    let larger = h.pump_until(SOON, |h| width(h.changed(&empty).1) > width(edges) * 3 / 2);
    h.pump(1500);
    h.shot("x11-nedit-large");
    assert!(larger, "{edges:?} -> {:?}", h.changed(&empty).1);

    // Alt+F4: nothing is unsaved, it ends, and its server with it
    h.with(&[56], 62);
    assert_eq!(h.exit_code(LONG), Some(0), "it ends in order");
    let left = h.pump_until(SOON, |_| !displays().contains(&own));
    assert!(left, "the X server ends with the app");
    println!("X11-WINDOW: ALLES OK");
}

/// What the program of the second test does, a step for each time the person presses Enter.
const STEPS: &str = "seq 1 250000 >/run/home/big.txt
read -r _; xclip -selection clipboard -i /run/home/big.txt; echo >/run/home/copied
read -r _; xclip -selection clipboard -o >/run/home/got.txt; echo >/run/home/pasted
read -r _";

/// The clipboard both ways, larger than one message of X11 takes.
#[test]
fn what_x11_programs_copy_and_paste_is_everybodys_clipboard() {
    let Some(area) = area_with("/usr/bin/xclip") else {
        return;
    };
    let state = [("steps.sh", STEPS)];
    let program = ["/usr/bin/xterm", "-e", "/bin/sh", "/run/home/steps.sh"];
    let mut h = Harness::in_area("x11-clip", &area, (&program, &state), None);
    let empty = h.frame().data().to_vec();
    h.first_window(&empty, "x11-xterm");
    let home = h.home();
    h.tap(ENTER);
    let copied = h.pump_until(LONG, |_| home.join("copied").exists());
    assert!(copied, "xclip copies");
    h.pump(500);
    let mut peer = other(&mut h);
    let read = pasted(&mut h, &mut peer);
    let big = std::fs::read(home.join("big.txt")).unwrap();
    assert!(big.len() > 1_500_000, "{}", big.len());
    assert!(read == big, "{} of {} bytes", read.len(), big.len());

    // back: umlauts and Arabic too
    let what = "Grüße, سلام\n".repeat(80_000).into_bytes();
    copies(&mut h, &mut peer);
    h.tap(ENTER);
    let there = home.join("pasted");
    assert!(gives(&mut h, &mut peer, &what, || there.exists()));
    let got = std::fs::read(home.join("got.txt")).unwrap();
    assert!(got == what, "{} of {} bytes", got.len(), what.len());
    h.tap(ENTER);
    assert_eq!(h.exit_code(LONG), Some(0), "it ends in order");
    println!("X11-CLIPBOARD: ALLES OK");
}
