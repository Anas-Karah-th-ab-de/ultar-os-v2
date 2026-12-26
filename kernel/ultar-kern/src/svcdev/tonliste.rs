//! `/proc/ultar/ton`: what the sound nodes are, one section per node. The sound server makes of it the names a person
//! reads and knows a device again by it (OFFEN-PLAN 4.24).
//!
//! ```text
//! [pcm]
//! spielt=ja
//! nimmt_auf=ja
//! ausgang=kopfhoerer
//! eingang=mikrofon-buchse
//! ausgang-leer=ja
//! [pcm-bild]
//! spielt=ja
//! nimmt_auf=nein
//! ausgang=hdmi
//! name=LG TV
//! [pcm-usb0]
//! spielt=ja
//! nimmt_auf=ja
//! kennung=046d:0a8f
//! ort=1-2.1
//! hersteller=Logitech
//! name=USB Headset
//! serie=0123
//! ```
//!
//! What the built-in card says of its ends: `ultar_hda::ways::Ways::about` (`ausgang-leer=ja`: nobody hears it).
//!
//! Only who holds the right [`Rights::SOUND`] reads it: a serial number tells one computer from every other. What a
//! device or a monitor says of itself is a stranger's text; here nothing in it ends a line (`ultar_uac::who`).

use super::pci::ton;
use super::pcm;
use crate::drivers::gen_hda::{self, bild};
use crate::drivers::gen_xhci::uac;
use crate::drivers::intel_display;
use crate::isolation::rights::Rights;
use alloc::format;
use alloc::string::String;
use ultar_hda::eld::Plug;
use ultar_uac::who;

fn section(out: &mut String, node: &str, plays: bool, records: bool, about: &str) {
    let word = |yes| if yes { "ja" } else { "nein" };
    *out += &format!("[{node}]\nspielt={}\nnimmt_auf={}\n{about}", word(plays), word(records));
}

/// The monitor that plays sound: its plug, and the name it gives itself.
fn monitor() -> Option<String> {
    let (_, _, eld) = intel_display::ton::sink().filter(|_| bild::present())?;
    let plug = if eld.plug == Plug::DisplayPort { "displayport" } else { "hdmi" };
    Some(who::checked(&format!("ausgang={plug}\nname={}\n", eld.name), ""))
}

/// The content of the file; `None` for a program without the right (the kernel's own shell is none).
pub fn text() -> Option<String> {
    if !crate::syscall::with(|p| p.g.iso.rights.has(Rights::SOUND)).unwrap_or(true) {
        return None;
    }
    let mut out = String::new();
    // the built-in card: its driver process goes first, as for the node
    let built_in = ton::about(ton::HDA).map(|(_, records, about)| (records, about));
    if let Some((records, about)) = built_in.or_else(gen_hda::about) {
        section(&mut out, "pcm", true, records, &about);
    }
    if let Some(about) = monitor() {
        section(&mut out, "pcm-bild", true, false, &about);
    }
    let bridged = (0..ton::MAX_USB).filter(|&i| pcm::usb_bridged(i));
    let bridged = bridged.filter_map(|i| ton::about(ton::USB + i).map(|(p, r, about)| (i, p, r, about)));
    for (i, plays, records, about) in uac::about().into_iter().chain(bridged) {
        let kind = if plays { "pcm" } else { "mic" };
        section(&mut out, &format!("{kind}-usb{i}"), plays, records, &about);
    }
    Some(out)
}
