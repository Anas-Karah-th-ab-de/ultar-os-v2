//! The sound nodes of the Ultar kernel and what each of them is (OFFEN-PLAN 4.24): an id that
//! stays with the device, whatever number its node has today, and the name a person knows it by.
//! Both come from the kernel's report (`/proc/ultar/ton`, [`node::described`]).
//!
//! A device on USB is known by its maker's numbers and its serial number; one without a serial
//! number, or two that have the same, by where it is plugged in as well. So the id has both,
//! `usb-046d-0a8f-1b2c3d4e@1-2.1`, and [`again`] finds the device when it comes back somewhere
//! else. The serial number itself stays here: it tells one computer from every other.

use crate::nodecards::{BUILT_IN, DISPLAY};
use std::path::{Path, PathBuf};
use ultar_bus::messages::audio::{DeviceKind, DeviceName};
use ultar_hal_linux::sound::node::{self, Described};

/// Node of the built-in card and of a monitor's speakers.
const BUILT_IN_NODE: &str = "pcm";
const DISPLAY_NODE: &str = "pcm-bild";
/// Most cards listed.
const MAX_CARDS: usize = 16;
/// Longest place in an id.
const MAX_PLACE: usize = 48;

/// One sound node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeCard {
    /// Its id on the bus.
    pub id: String,
    /// The name of its node.
    pub node: String,
    /// What it is called where it plays (`None`: it only records).
    pub plays: Option<DeviceName>,
    /// What it is called where it records (`None`: it only plays).
    pub records: Option<DeviceName>,
}

impl NodeCard {
    fn name(&self) -> DeviceName {
        let name = self.plays.as_ref().or(self.records.as_ref());
        name.cloned().unwrap_or_default()
    }
}

/// The nodes beside the default card's.
#[derive(Clone, Debug)]
pub struct Nodes {
    node: PathBuf,
    report: PathBuf,
}

/// The number at the end of a USB card's node: `(plays, number)`.
fn usb_number(node: &str) -> Option<(bool, &str)> {
    let digits = |n: &&str| !n.is_empty() && n.len() <= 3 && n.bytes().all(|b| b.is_ascii_digit());
    let of = |prefix| node.strip_prefix(prefix).filter(digits);
    let plays = of("pcm-usb").map(|n| (true, n));
    plays.or_else(|| of("mic-usb").map(|n| (false, n)))
}

/// A short number for a serial number (FNV-1a: it stays the same in every version).
fn short(serial: &str) -> u32 {
    serial.bytes().fold(0x811c_9dc5, |h: u32, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    })
}

/// The id of a USB card; without the kernel's word the number of its node.
fn usb_id(d: &Described, (plays, number): (bool, &str)) -> String {
    let hex = |s: &str| s.len() == 4 && s.bytes().all(|b| b.is_ascii_hexdigit());
    let Some((vendor, product)) = d.model.split_once(':').filter(|(v, p)| hex(v) && hex(p)) else {
        return format!("{}{number}", if plays { "usb" } else { "mic" });
    };
    let serial = match d.serial.trim() {
        "" => String::new(),
        s => format!("-{:08x}", short(s)),
    };
    let plain = |c: &char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':');
    let place: String = d.place.chars().filter(plain).take(MAX_PLACE).collect();
    format!("usb-{vendor}-{product}{serial}@{place}")
}

fn usb_name(d: &Described) -> DeviceName {
    DeviceName {
        kind: match (d.plays, d.records) {
            (true, true) => DeviceKind::UsbHeadset,
            (true, false) => DeviceKind::UsbSpeakers,
            _ => DeviceKind::UsbMicrophone,
        },
        own: d.name.clone(),
        maker: d.maker.clone(),
        number: 0,
    }
}

/// The card behind `name`; `None`: no sound node of a device.
fn card(name: &str, said: &[Described]) -> Option<NodeCard> {
    let unsaid = Described {
        plays: !name.starts_with("mic-"),
        records: name != DISPLAY_NODE,
        ..Described::default()
    };
    let d = said.iter().find(|d| d.node == name).unwrap_or(&unsaid);
    let (id, plays, records) = match name {
        BUILT_IN_NODE => {
            let plays = match d.plays_to.as_str() {
                "kopfhoerer" => DeviceKind::Headphones,
                "line-out" => DeviceKind::LineOut,
                "digital" => DeviceKind::DigitalOut,
                _ => DeviceKind::Speakers,
            };
            let hears = match d.hears.as_str() {
                "mikrofon" => DeviceKind::BuiltInMicrophone,
                "mikrofon-buchse" => DeviceKind::MicrophoneSocket,
                "line-in" => DeviceKind::LineIn,
                _ => DeviceKind::Microphone,
            };
            (BUILT_IN.to_owned(), plays.into(), hears.into())
        }
        DISPLAY_NODE => {
            let monitor = DeviceName {
                kind: match d.plays_to.as_str() {
                    "displayport" => DeviceKind::DisplayPort,
                    _ => DeviceKind::Hdmi,
                },
                ..DeviceName::called(&d.name)
            };
            (DISPLAY.to_owned(), monitor.clone(), monitor)
        }
        usb => (usb_id(d, usb_number(usb)?), usb_name(d), usb_name(d)),
    };
    Some(NodeCard {
        id,
        node: name.to_owned(),
        plays: d.plays.then_some(plays),
        records: d.records.then_some(records),
    })
}

/// The number of each of `names` among those before it that read the same (0: the first of them).
pub fn numbers(names: &[DeviceName]) -> Vec<u8> {
    let before = |i: usize| {
        names[..i]
            .iter()
            .filter(|n| n.reads_like(&names[i]))
            .count()
    };
    let number = |i| match before(i) {
        0 => 0,
        n => u8::try_from(n + 1).unwrap_or(u8::MAX),
    };
    (0..names.len()).map(number).collect()
}

impl Nodes {
    /// The nodes beside `node`, the default card's (`/dev/ultar/pcm`).
    pub fn new(node: &Path) -> Nodes {
        Nodes {
            node: node.to_owned(),
            report: node::REPORT.into(),
        }
    }

    /// With the kernel's report in another file (tests).
    pub fn described_in(self, report: PathBuf) -> Nodes {
        Nodes { report, ..self }
    }

    /// The cards that are there: the built-in one, a monitor, those on USB by their numbers,
    /// first the ones that play.
    pub fn cards(&self) -> Vec<NodeCard> {
        let dir = self.node.parent().and_then(|d| std::fs::read_dir(d).ok());
        let names = dir.into_iter().flatten().flatten();
        let mut names: Vec<String> = names
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| usb_number(n).is_some() || n == DISPLAY_NODE)
            .collect();
        names.sort_by_key(|n| (n != DISPLAY_NODE, !n.starts_with("pcm"), n.clone()));
        if self.node.exists() {
            names.insert(0, BUILT_IN_NODE.to_owned());
        }
        let said = node::described(&self.report);
        let cards = names.iter().filter_map(|n| card(n, &said));
        let mut cards: Vec<NodeCard> = cards.take(MAX_CARDS).collect();
        let read: Vec<DeviceName> = cards.iter().map(NodeCard::name).collect();
        for (c, number) in cards.iter_mut().zip(numbers(&read)) {
            for name in [&mut c.plays, &mut c.records].into_iter().flatten() {
                name.number = number;
            }
        }
        cards
    }

    fn path(&self, card: &NodeCard) -> PathBuf {
        match card.node.as_str() {
            BUILT_IN_NODE => self.node.clone(),
            other => self.node.with_file_name(other),
        }
    }

    /// The node the card `id` plays on, if it is there and plays.
    pub fn output(&self, id: &str) -> Option<PathBuf> {
        let cards = self.cards();
        let card = cards.iter().find(|c| c.id == id && c.plays.is_some());
        card.map(|c| self.path(c))
    }

    /// The node the card `id` records on, if it is there and records.
    pub fn input(&self, id: &str) -> Option<PathBuf> {
        let cards = self.cards();
        let card = cards.iter().find(|c| c.id == id && c.records.is_some());
        card.map(|c| self.path(c))
    }

    /// The default card's node.
    pub fn default_node(&self) -> &Path {
        &self.node
    }
}

/// What in an id names the device itself, wherever it is plugged in.
fn device(id: &str) -> Option<&str> {
    id.split_once('@').map(|(device, _)| device)
}

/// The card among those that just `came` which the saved id `old` means: the same device at
/// another place. Two devices nothing tells apart are one another's as long as they are not
/// plugged in together – then neither of them "just came". An id saved before there was a report
/// names the number of a node (`usb0`, `mic1`).
pub fn again<'a>(old: &str, came: &'a [NodeCard]) -> Option<&'a NodeCard> {
    if let Some(device_of_old) = device(old) {
        let mut all = came.iter();
        return all.find(|c| device(&c.id) == Some(device_of_old));
    }
    let node = match old.strip_prefix("usb") {
        Some(n) => format!("pcm-usb{n}"),
        None => format!("mic-usb{}", old.strip_prefix("mic")?),
    };
    came.iter().find(|c| c.node == node)
}

/// What a card that is not there was, as far as its id says it.
pub fn guessed(id: &str) -> DeviceName {
    match id {
        BUILT_IN => DeviceKind::Speakers.into(),
        DISPLAY => DeviceKind::Hdmi.into(),
        mic if mic.starts_with("mic") => DeviceKind::UsbMicrophone.into(),
        usb if usb.starts_with("usb") => DeviceKind::UsbHeadset.into(),
        other => DeviceName::called(other),
    }
}

#[cfg(test)]
#[path = "cards_tests.rs"]
mod tests;
