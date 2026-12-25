//! Picture subtitles in files beside a film: `.sup` (a Blu-ray's), and `.sub` (a DVD's packets)
//! with or without its `.idx`, the text that says where each line begins, in which language and
//! with which colours.

use super::{be16, pgs, stopped, vobsub, Collect, Form, Track, MAX_LINES};
use crate::ebml::Ebml;
use crate::source::Source;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// Most languages of an `.idx` file.
const MAX_LANGUAGES: usize = 32;
/// Largest line of a DVD (its size has two bytes), and the bytes looked through for it: packets
/// of other languages may stand between its own.
const MAX_WHOLE: usize = 1 << 16;
const MAX_AROUND: u64 = 1 << 20;
/// The numbers of a DVD's subtitle languages in its packets.
const FIRST: u8 = 0x20;

/// A time in steps of 1/90 000 s.
fn at_90k(ticks: u64) -> Duration {
    Duration::from_micros(ticks.saturating_mul(100) / 9)
}

/// The track of the `.sup` file in `source`; `None`: it is none, or `stop` ended the walk.
pub fn sup_track(source: &Source, stop: &AtomicBool) -> Option<Track> {
    let mut file = Ebml::new(source);
    let mut collect = Collect::new(source, Form::Pgs { headed: true }, "");
    let (mut at, mut set) = (0, None);
    // a display set lasts from one composition to the next
    while let Some(head) = file.range(at, at + 13, 13) {
        if stopped(stop) || !head.starts_with(b"PG") {
            break;
        }
        let end = at + 13 + u64::from(be16(&head, 11)?);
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
    collect.finish().filter(|_| !stopped(stop))
}

/// `hh:mm:ss:mmm`, as an `.idx` writes it.
fn clock(text: &str) -> Option<Duration> {
    let mut parts = text.trim().split(':');
    let mut number = || parts.next()?.trim().parse::<u64>().ok().filter(|n| *n < 1000);
    let (hours, minutes, seconds, millis) = (number()?, number()?, number()?, number()?);
    let seconds = (hours * 60 + minutes) * 60 + seconds;
    Some(Duration::from_millis(seconds * 1000 + millis))
}

/// A language of an `.idx`: its number, its name and where its lines begin.
struct Language {
    number: u8,
    name: String,
    lines: Vec<(Duration, u64)>,
}

fn languages(index: &str) -> Vec<Language> {
    let mut all: Vec<Language> = Vec::new();
    for line in index.lines() {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        match name.trim() {
            // id: en, index: 0
            "id" => {
                let (name, number) = value.split_once(',').unwrap_or((value, ""));
                let number = number.trim().strip_prefix("index:");
                let number = number.and_then(|n| n.trim().parse::<u8>().ok());
                if all.len() >= MAX_LANGUAGES {
                    break;
                }
                all.push(Language {
                    number: number.filter(|n| *n < 32).unwrap_or(all.len() as u8),
                    name: name.trim().chars().take(16).collect(),
                    lines: Vec::new(),
                });
            }
            // timestamp: 00:00:01:101, filepos: 0000003000
            "timestamp" => {
                let place = value.split_once(',').and_then(|(time, place)| {
                    let place = place.trim().strip_prefix("filepos:")?;
                    let place = u64::from_str_radix(place.trim(), 16).ok()?;
                    Some((clock(time)?, place))
                });
                if let (Some(place), Some(language)) = (place, all.last_mut()) {
                    if language.lines.len() < MAX_LINES {
                        language.lines.push(place);
                    }
                }
            }
            _ => {}
        }
    }
    all
}

/// The tracks an `.idx` file names, one for each language, their pictures out of the `.sub` file
/// in `sub`.
pub fn idx_tracks(index: &str, sub: &Source, stop: &AtomicBool) -> Vec<Track> {
    let head = vobsub::Head::read(index);
    let mut file = Ebml::new(sub);
    let mut tracks = Vec::new();
    for language in languages(index) {
        let form = Form::Packets(head.clone(), FIRST + language.number);
        let mut collect = Collect::new(sub, form, &language.name);
        for (time, at) in language.lines {
            if stopped(stop) {
                return Vec::new();
            }
            let end = at.saturating_add(MAX_AROUND).min(file.len());
            collect.packets(&mut file, (at, end), time);
        }
        tracks.extend(collect.finish());
    }
    tracks
}

/// The first language of a `.sub` file without its `.idx`: the times are in the packets, the
/// colours are greys.
pub fn sub_track(sub: &Source, stop: &AtomicBool) -> Option<Track> {
    let mut file = Ebml::new(sub);
    let (mut at, mut collect) = (0, None);
    while let Some(packet) = Packet::read(&mut file, at) {
        if stopped(stop) {
            return None;
        }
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
        at = packet.end;
    }
    collect.and_then(|(collect, _)| collect.finish())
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

/// One packet of a DVD's stream.
struct Packet {
    /// Whose it is, when it is a subtitle's.
    number: Option<u8>,
    time: Option<Duration>,
    /// Where its data lies, and where the next packet begins.
    data: (u64, u64),
    end: u64,
}

impl Packet {
    fn read(file: &mut Ebml, at: u64) -> Option<Packet> {
        let start = file.range(at, at.checked_add(6)?, 6)?;
        let [0, 0, 1, kind] = start[..4] else {
            return None;
        };
        let other = |end| Packet {
            number: None,
            time: None,
            data: (at, at),
            end,
        };
        if kind == 0xBA {
            // the head of a pack: 14 bytes and what fills it up
            let fill = file.range(at + 13, at + 14, 1)?[0] & 7;
            return Some(other(at + 14 + u64::from(fill)));
        }
        let end = at + 6 + u64::from(be16(&start, 4)?);
        if kind != 0xBD {
            return (kind > 0xB9).then(|| other(end));
        }
        let head = file.range(at + 6, at + 9, 3)?;
        let from = at + 9 + u64::from(head[2]);
        if from >= end {
            return Some(other(end));
        }
        let number = file.range(from, from + 1, 1)?[0];
        let time = match head[1] & 0x80 != 0 && head[2] >= 5 {
            true => Some(at_90k(pts(&file.range(at + 9, at + 14, 5)?))),
            false => None,
        };
        Some(Packet {
            number: (FIRST..FIRST + 32).contains(&number).then_some(number),
            time,
            data: (from + 1, end),
            end,
        })
    }
}

/// A time of 33 bits, spread over five bytes.
fn pts(b: &[u8]) -> u64 {
    let part = |at: usize, mask: u8| u64::from(b[at] & mask);
    (part(0, 0x0E) << 29)
        | (part(1, 0xFF) << 22)
        | (part(2, 0xFE) << 14)
        | (part(3, 0xFF) << 7)
        | (part(4, 0xFE) >> 1)
}

/// The whole line whose first packet lies at `at`, put together from the packets of `number`
/// before `end`.
pub(super) fn packets(file: &mut Ebml, mut at: u64, end: u64, number: u8) -> Option<Vec<u8>> {
    let mut whole = Vec::new();
    while at < end {
        let packet = Packet::read(file, at)?;
        if packet.number == Some(number) {
            whole.extend(file.range(packet.data.0, packet.data.1, MAX_WHOLE)?);
            let size = vobsub::size(&whole)?;
            if whole.len() >= size {
                whole.truncate(size);
                return Some(whole);
            }
        }
        at = packet.end;
    }
    None
}
