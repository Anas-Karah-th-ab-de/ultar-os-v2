//! What an X11 program says of its windows, in the properties every toolkit sets (ICCCM, EWMH and
//! Motif's hints).

use super::wm::{answered, Atoms, Did};
use x11rb::connection::Connection;
use x11rb::properties::{WmHints, WmSizeHints};
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt, Window};

/// Motif's hints: the field of the decorations counts, and there are none.
const MOTIF_DECORATIONS: u32 = 2;
/// Longest text or list read of a property, in words.
const LONGEST: u32 = 1024;

/// What a program says of one window.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct About {
    /// A menu, a tooltip: the program places it itself.
    pub over: bool,
    /// Place on the X screen.
    pub at: (i32, i32),
    /// Its size.
    pub size: (u32, u32),
    /// Its title.
    pub title: String,
    /// The window it belongs to.
    pub above: Option<Window>,
    /// Smallest and largest size (0: none).
    pub least: (u32, u32),
    /// Largest size (0: none).
    pub most: (u32, u32),
    /// It wants no title bar around it.
    pub bare: bool,
}

/// How a window is told of the keyboard and of its end.
#[derive(Clone, Copy, Debug, Default)]
pub struct Manners {
    /// It wants the keyboard given to it.
    pub input: bool,
    /// It takes the keyboard itself when told (`WM_TAKE_FOCUS`).
    pub takes: bool,
    /// It wants to be asked before it is closed (`WM_DELETE_WINDOW`).
    pub closes: bool,
}

fn text(conn: &impl Connection, window: Window, name: u32, kind: u32) -> Did<Option<Vec<u8>>> {
    let cookie = conn.get_property(false, window, name, kind, 0, LONGEST)?;
    let value = answered(cookie.reply())?.map(|r| r.value);
    Ok(value.filter(|v| !v.is_empty()))
}

/// The title: UTF-8 where the program knows it, else the old Latin text.
fn title(conn: &impl Connection, atoms: &Atoms, window: Window) -> Did<String> {
    if let Some(new) = text(conn, window, atoms._NET_WM_NAME, atoms.UTF8_STRING)? {
        return Ok(String::from_utf8_lossy(&new).into_owned());
    }
    let old = text(conn, window, AtomEnum::WM_NAME.into(), AtomEnum::ANY.into())?;
    let old = old.unwrap_or_default();
    Ok(match std::str::from_utf8(&old) {
        Ok(text) => text.to_owned(),
        Err(_) => old.iter().map(|b| char::from(*b)).collect(),
    })
}

fn size((w, h): (i32, i32)) -> (u32, u32) {
    (w.max(0) as u32, h.max(0) as u32)
}

/// Reads what the program says of `window` into `about`; place, size and `over` come with the
/// server's events.
pub fn read(
    conn: &impl Connection,
    atoms: &Atoms,
    window: Window,
    about: &mut About,
) -> Did<Manners> {
    about.title = title(conn, atoms, window)?;
    let hints = WmSizeHints::get_normal_hints(conn, window)?;
    let hints = answered(hints.reply())?.flatten().unwrap_or_default();
    about.least = hints.min_size.map_or((0, 0), size);
    about.most = hints.max_size.map_or((0, 0), size);
    let above = AtomEnum::WM_TRANSIENT_FOR;
    let cookie = conn.get_property(false, window, above, AtomEnum::WINDOW, 0, 1)?;
    let first = |r: x11rb::protocol::xproto::GetPropertyReply| r.value32()?.next();
    about.above = answered(cookie.reply())?
        .and_then(first)
        .filter(|w| *w != 0);
    let motif = atoms._MOTIF_WM_HINTS;
    let cookie = conn.get_property(false, window, motif, motif, 0, 5)?;
    let motif = answered(cookie.reply())?;
    let motif: Vec<u32> = motif
        .and_then(|r| Some(r.value32()?.collect()))
        .unwrap_or_default();
    about.bare = matches!(motif[..], [flags, _, 0, ..] if flags & MOTIF_DECORATIONS != 0);
    let cookie = conn.get_property(false, window, atoms.WM_PROTOCOLS, AtomEnum::ATOM, 0, 32)?;
    let known = answered(cookie.reply())?;
    let known: Vec<u32> = known
        .and_then(|r| Some(r.value32()?.collect()))
        .unwrap_or_default();
    let hints = answered(WmHints::get(conn, window)?.reply())?.flatten();
    Ok(Manners {
        input: hints.and_then(|h| h.input).unwrap_or(true),
        takes: known.contains(&atoms.WM_TAKE_FOCUS),
        closes: known.contains(&atoms.WM_DELETE_WINDOW),
    })
}
