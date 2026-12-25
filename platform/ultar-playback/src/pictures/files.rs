//! Picture subtitles in files beside a film: `.sup` (a Blu-ray's), and `.sub` (a DVD's packets)
//! with or without its `.idx`, the text that says where each line begins, in which language and
//! with which colours.

use super::{Collect, Form, Track, MAX_LINES};
use crate::ebml::Ebml;
use crate::source::Source;
use crate::Effort;
use std::time::Duration;
use ultar_subpictures::packet::{self, at_90k, Packet};
use ultar_subpictures::{idx, pgs, vobsub};

/// Most bytes of one packet, and those looked through for a line: packets of other languages may
/// stand between its own.
const MAX_PACKET: usize = 1 << 16;
const MAX_AROUND: u64 = 1 << 20;

/// The track of the `.sup` file in `source`, as far as `effort` lasts; `None`: it is none, or
/// nobody waits for it any more.
pub fn sup_track(source: &Source, effort: &Effort) -> Option<Track> {
    let mut file = Ebml::within(source, effort);
    let mut collect = Collect::new(source, Form::Pgs { headed: true }, "");
    let (mut at, mut set) = (0, None);
    // a display set lasts from one composition to the next
    while let Some(head) = file.range(at, at + 13, 13) {
        if !head.starts_with(b"PG") {
            break;
        }
        let end = at + 13 + u64::from(u16::from_be_bytes([head[11], head[12]]));
        if head[10] == pgs::COMPOSITION {
            if let Some((from, time)) = set {
                collect.block(&mut file, (from, at), time, None);
            }
            let ticks = u32::from_be_bytes([head[2], head[3], head[4], head[5]]);
            set = Some((at, at_90k(ticks.into())));
        }
        if collect.is_full() {
            break;
        }
        at = end;
    }
    if let Some((from, time)) = set {
        let end = at.min(file.len());
        collect.block(&mut file, (from, end), time, None);
    }
    collect.finish().filter(|_| !effort.is_stopped())
}

/// The tracks an `.idx` file names, one for each language, their pictures out of the `.sub` file
/// in `sub`: those (and the lines of the last one) `effort` lasts for.
pub fn idx_tracks(index: &str, sub: &Source, effort: &Effort) -> Vec<Track> {
    let head = vobsub::Head::read(index);
    let mut file = Ebml::within(sub, effort);
    let mut tracks = Vec::new();
    for language in idx::languages(index) {
        let form = Form::Packets(head.clone(), language.number);
        let mut collect = Collect::new(sub, form, &language.name);
        for (time, at) in language.lines {
            let end = at.saturating_add(MAX_AROUND).min(file.len());
            collect.packets(&mut file, (at, end), time);
        }
        tracks.extend(collect.finish());
    }
    if effort.is_stopped() {
        tracks.clear();
    }
    tracks
}

/// The first language of a `.sub` file without its `.idx`, as far as `effort` lasts: the times
/// are in the packets, the colours are greys.
pub fn sub_track(sub: &Source, effort: &Effort) -> Option<Track> {
    let mut file = Ebml::within(sub, effort);
    let (mut at, mut collect) = (0, None);
    while let Some(packet) = packet_at(&mut file, at) {
        // (a line begins with the packet that has a time)
        if let (Some(number), Some(time)) = (packet.number, packet.time) {
            let form = || Form::Packets(vobsub::Head::default(), number);
            let (collect, own) =
                collect.get_or_insert_with(|| (Collect::new(sub, form(), ""), number));
            if *own == number {
                let end = at.saturating_add(MAX_AROUND).min(file.len());
                Collect::packets(collect, &mut file, (at, end), time);
            }
        }
        at += packet.long;
    }
    let track = collect.and_then(|(collect, _)| collect.finish());
    track.filter(|_| !effort.is_stopped())
}

impl Collect {
    /// Whether no more lines are taken.
    fn is_full(&self) -> bool {
        self.track.lines.len() >= MAX_LINES
    }

    /// Takes the line whose packets begin at `at`, at the latest before `end`.
    fn packets(&mut self, file: &mut Ebml, (at, end): (u64, u64), time: Duration) {
        let Form::Packets(_, number) = &self.track.form else {
            return;
        };
        let Some(whole) = packets(file, at, end, *number) else {
            return;
        };
        let (from, to) = vobsub::times(&whole);
        let long = to.and_then(|to| to.checked_sub(from));
        self.add(time + from, long, (at, end), (true, true));
    }
}

/// The packet at `at`.
fn packet_at(file: &mut Ebml, at: u64) -> Option<Packet> {
    let end = at.checked_add(packet::HEAD as u64)?.min(file.len());
    packet::read(&file.range(at, end, packet::HEAD)?)
}

/// The whole line whose first packet lies at `at`, put together from the packets of `number`
/// before `end`.
pub(super) fn packets(file: &mut Ebml, mut at: u64, end: u64, number: u8) -> Option<Vec<u8>> {
    let mut whole = Vec::new();
    while at < end {
        let packet = packet_at(file, at)?;
        if packet.number == Some(number) {
            let (from, to) = (at + packet.data.0, at + packet.data.1);
            whole.extend(file.range(from, to, MAX_PACKET)?);
            let size = vobsub::size(&whole)?;
            if whole.len() >= size {
                whole.truncate(size);
                return Some(whole);
            }
        }
        at += packet.long;
    }
    None
}
