//! The sound node of the Ultar kernel (`/dev/ultar/pcm`, `pcm-usb<N>`): where its running streams
//! are, and what the kernel knows of the device behind it ([`described`]). The samples themselves
//! go through `read(2)` and `write(2)` on the same descriptor.
#![allow(unsafe_code)]

use rustix::ioctl::{ioctl, Getter, Opcode};
use std::io::Read;
use std::os::fd::AsFd;
use std::path::Path;

/// What the Ultar kernel says of its sound nodes (`svcdev/tonliste.rs`; for the right `sound`).
pub const REPORT: &str = "/proc/ultar/ton";
/// Largest report read, and most nodes taken from it.
const MAX_REPORT: u64 = 64 * 1024;
const MAX_NODES: usize = 16;

/// `PCM_POSITION` of the kernel's `svcdev/pcm.rs`: four `u64`.
pub const POSITION: Opcode = 0x5550_5001;

/// Where the sound of an open node is, in frames since it was opened.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Position {
    /// The place the next frame written gets; silence the driver put in between counts.
    pub written: u64,
    /// Played by the card, which goes on with silence while nobody writes.
    pub played: u64,
    /// Recorded by the card.
    pub recorded: u64,
    /// Taken by reads, and lost because they came too late.
    pub read: u64,
}

/// Asks the node. `ENOTTY`: not such a node (or an older kernel); `EAGAIN`: the card's driver
/// process has not said it yet; `ENODEV`: the card left.
pub fn position(fd: impl AsFd) -> rustix::io::Result<Position> {
    // SAFETY: the kernel writes exactly four `u64` for this request; the output is that array.
    let [written, played, recorded, read] =
        unsafe { ioctl(&fd, Getter::<POSITION, [u64; 4]>::new()) }?;
    Ok(Position {
        written,
        played,
        recorded,
        read,
    })
}

/// The ends of one direction of the built-in card, as far as it has more than one or can tell what
/// is plugged in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ends {
    /// What is there without the socket (`lautsprecher`, `line-out`, `mikrofon`); empty: there is
    /// no socket beside it.
    pub fixed: String,
    /// What the socket is for (`kopfhoerer`, `line-out`, `mikrofon-buchse`).
    pub socket: String,
    /// Something is plugged in; `None`: the card cannot tell.
    pub plugged: Option<bool>,
    /// The one without the socket is in use, the socket is (both: nobody knows what is plugged in,
    /// and nobody chose).
    pub used: (bool, bool),
    /// Nobody hears the card: it has no speakers of its own, and nothing is in any of its sockets.
    /// `None`: it has some, or cannot tell.
    pub empty: Option<bool>,
}

/// A sound node as the kernel describes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Described {
    /// Its name below `/dev/ultar/` (`pcm`, `pcm-usb0`, `mic-usb1`, `pcm-bild`).
    pub node: String,
    /// It has a way out.
    pub plays: bool,
    /// It has a way in.
    pub records: bool,
    /// What is behind its way out (`lautsprecher`, `kopfhoerer`, `line-out`, `digital`, `hdmi`,
    /// `displayport`; empty: not known).
    pub plays_to: String,
    /// What is behind its way in (`mikrofon`, `mikrofon-buchse`, `line-in`).
    pub hears: String,
    /// The ends of both ways of the built-in card, out and in.
    pub ends: [Ends; 2],
    /// Vendor and product of a USB device (`046d:0a8f`).
    pub model: String,
    /// Where it is plugged in.
    pub place: String,
    /// Who made it, by its own word: a stranger's text, like the next two.
    pub maker: String,
    /// What it calls itself.
    pub name: String,
    /// Its serial number.
    pub serial: String,
}

/// Reads the report `path` ([`REPORT`]); empty when there is none or this process may not read it.
pub fn described(path: &Path) -> Vec<Described> {
    let mut text = Vec::new();
    let read = std::fs::File::open(path).and_then(|f| f.take(MAX_REPORT).read_to_end(&mut text));
    match read {
        Ok(_) => sections(&String::from_utf8_lossy(&text)),
        Err(_) => Vec::new(),
    }
}

impl Ends {
    /// Takes `value` for what follows the side's name in the report.
    fn take(&mut self, what: &str, value: &str) {
        let yes = match value {
            "ja" => Some(true),
            "nein" => Some(false),
            _ => None,
        };
        match what {
            "fest" => value.clone_into(&mut self.fixed),
            "buchse" => value.clone_into(&mut self.socket),
            "steckt" => self.plugged = yes,
            "nutzt" => self.used = (value != "buchse", value != "fest"),
            "leer" => self.empty = yes,
            _ => {}
        }
    }
}

fn sections(text: &str) -> Vec<Described> {
    let mut all: Vec<Described> = Vec::new();
    for line in text.lines() {
        let node = line.strip_prefix('[').and_then(|l| l.strip_suffix(']'));
        if let Some(node) = node {
            if all.len() == MAX_NODES {
                break;
            }
            all.push(Described {
                node: node.to_owned(),
                ..Described::default()
            });
        } else if let (Some(d), Some((key, value))) = (all.last_mut(), line.split_once('=')) {
            let side = |name: &str| key.strip_prefix(name)?.strip_prefix('-');
            for (ends, name) in d.ends.iter_mut().zip(["ausgang", "eingang"]) {
                if let Some(what) = side(name) {
                    ends.take(what, value);
                }
            }
            let to = match key {
                "spielt" => {
                    d.plays = value == "ja";
                    continue;
                }
                "nimmt_auf" => {
                    d.records = value == "ja";
                    continue;
                }
                "ausgang" => &mut d.plays_to,
                "eingang" => &mut d.hears,
                "kennung" => &mut d.model,
                "ort" => &mut d.place,
                "hersteller" => &mut d.maker,
                "name" => &mut d.name,
                "serie" => &mut d.serial,
                _ => continue,
            };
            value.clone_into(to);
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kernels_report_is_read_node_by_node() {
        let text = "name=before any node\n[pcm]\nspielt=ja\nnimmt_auf=ja\nausgang=lautsprecher\n\
                    eingang=mikrofon\n[pcm-bild]\nspielt=ja\nnimmt_auf=nein\nausgang=hdmi\n\
                    name=LG TV\n[mic-usb1]\nspielt=nein\nnimmt_auf=ja\nkennung=046d:0a8f\n\
                    ort=1-2.1\nhersteller=Logitech\nname=A=B [pcm]\nserie=01\nneu=später\nx\n";
        let all = sections(text);
        let nodes: Vec<&str> = all.iter().map(|d| d.node.as_str()).collect();
        assert_eq!(nodes, ["pcm", "pcm-bild", "mic-usb1"]);
        assert_eq!((all[0].plays, all[0].records), (true, true));
        assert_eq!(
            (&*all[0].plays_to, &*all[0].hears),
            ("lautsprecher", "mikrofon")
        );
        assert_eq!((all[1].plays, all[1].records), (true, false));
        assert_eq!((&*all[1].plays_to, &*all[1].name), ("hdmi", "LG TV"));
        let mic = &all[2];
        assert_eq!((mic.plays, mic.records), (false, true));
        assert_eq!(
            (&*mic.model, &*mic.place, &*mic.serial),
            ("046d:0a8f", "1-2.1", "01")
        );
        assert_eq!((&*mic.maker, &*mic.name), ("Logitech", "A=B [pcm]"));
        assert!(described(Path::new("/nonexistent/ton")).is_empty());
        assert_eq!(sections(&"[pcm]\n".repeat(100)).len(), MAX_NODES);
    }

    #[test]
    fn a_socket_beside_the_speakers_is_told_apart() {
        let text = "[pcm]\nspielt=ja\nnimmt_auf=ja\nausgang=kopfhoerer\nausgang-fest=lautsprecher\n\
                    ausgang-buchse=kopfhoerer\nausgang-steckt=ja\nausgang-nutzt=buchse\n\
                    eingang=mikrofon\neingang-fest=mikrofon\neingang-buchse=mikrofon-buchse\n\
                    eingang-steckt=nein\neingang-nutzt=fest\neingang-neu=1\n[pcm-bild]\nausgang=hdmi\n";
        let all = sections(text);
        let ends = |fixed: &str, socket: &str, plugged, used| Ends {
            fixed: fixed.into(),
            socket: socket.into(),
            plugged,
            used,
            empty: None,
        };
        let out = ends("lautsprecher", "kopfhoerer", Some(true), (false, true));
        let inn = ends("mikrofon", "mikrofon-buchse", Some(false), (true, false));
        assert_eq!(all[0].ends, [out, inn]);
        assert_eq!(
            (&*all[0].plays_to, &*all[0].hears),
            ("kopfhoerer", "mikrofon")
        );
        assert_eq!(all[1].ends, <[Ends; 2]>::default());
        let unknown = sections("[pcm]\nausgang-steckt=unbekannt\nausgang-nutzt=beide\n");
        let of = &unknown[0].ends[0];
        assert_eq!((of.plugged, of.used), (None, (true, true)));
    }

    #[test]
    fn a_regular_file_has_no_position() {
        let path = std::env::temp_dir().join(format!("hal-pcmnode-{}", std::process::id()));
        std::fs::write(&path, b"").unwrap();
        let file = std::fs::File::open(&path).unwrap();
        assert_eq!(position(&file), Err(rustix::io::Errno::NOTTY));
        let _ = std::fs::remove_file(&path);
    }
}
