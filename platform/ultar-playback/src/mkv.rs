//! Matroska and WebM files (`.mkv`, `.webm`): their H.264 pictures and their subtitles. The
//! sound is read by symphonia ([`crate::audio`]), which hands out no text track and whose
//! packets do not say what a picture needs.
//!
//! A file is `Segment` → `Tracks` (what is in it) and `Cluster`s (a time, then blocks: a track
//! number, a time against the cluster's, the data). Pictures are read block by block as they
//! are shown; moving goes over the clusters' heads to the last one before the wanted time that
//! begins with a key picture. Subtitle tracks need a walk over every block's head
//! ([`subtitle_tracks`]) – the caller does that off the window's thread.

mod lines;

use crate::ebml::{vint, Ebml, Element};
use crate::h264::{H264, START};
use crate::look::Turn;
use crate::source::Source;
use crate::video::VideoError;
use crate::Picture;
pub use lines::{subtitle_tracks, Subtitles};
use miniz_oxide::inflate::decompress_to_vec_zlib_with_limit;
use std::time::Duration;

const EBML: u32 = 0x1A45_DFA3;
const SEGMENT: u32 = 0x1853_8067;
const INFO: u32 = 0x1549_A966;
const TIMESTAMP_SCALE: u32 = 0x002A_D7B1;
const DURATION: u32 = 0x4489;
const TRACKS: u32 = 0x1654_AE6B;
const TRACK_ENTRY: u32 = 0xAE;
const TRACK_NUMBER: u32 = 0xD7;
const TRACK_TYPE: u32 = 0x83;
const CODEC_ID: u32 = 0x86;
const CODEC_PRIVATE: u32 = 0x63A2;
const LANGUAGE: u32 = 0x0022_B59C;
const LANGUAGE_BCP47: u32 = 0x0022_B59D;
const ENCODINGS: u32 = 0x6D80;
const ENCODING: u32 = 0x6240;
const COMPRESSION: u32 = 0x5034;
const COMPRESSION_ALGO: u32 = 0x4254;
const COMPRESSION_SETTINGS: u32 = 0x4255;
const ENCRYPTION: u32 = 0x5035;
const VIDEO: u32 = 0xE0;
const PIXEL_WIDTH: u32 = 0xB0;
const PIXEL_HEIGHT: u32 = 0xBA;
const DISPLAY_WIDTH: u32 = 0x54B0;
const DISPLAY_HEIGHT: u32 = 0x54BA;
const DISPLAY_UNIT: u32 = 0x54B2;
const PROJECTION: u32 = 0x7670;
const ROLL: u32 = 0x7675;
const CLUSTER: u32 = 0x1F43_B675;
const CLUSTER_TIME: u32 = 0xE7;
const SIMPLE_BLOCK: u32 = 0xA3;
const BLOCK_GROUP: u32 = 0xA0;
const BLOCK: u32 = 0xA1;
const BLOCK_DURATION: u32 = 0x9B;
const REFERENCE: u32 = 0xFB;

/// Most elements looked at in one place outside the clusters.
const MAX_PARTS: usize = 4096;
/// Most tracks of a file.
const MAX_TRACKS: usize = 64;
/// Largest coded picture read.
const MAX_FRAME: usize = 16 << 20;
/// Largest set of decoder parameters.
const MAX_PRIVATE: usize = 64 << 10;
/// Bytes read of a block of which only the beginning is wanted.
const HEAD: usize = 512;

/// Whether `source` is a Matroska or WebM file.
pub fn is_mkv(source: &Source) -> bool {
    let mut e = Ebml::new(source);
    let len = e.len();
    e.element(0, len).is_some_and(|h| h.id == EBML)
}

/// How a track's data is packed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Packed {
    /// As it is.
    Plain,
    /// The same first bytes were left out of every block.
    Stripped(Vec<u8>),
    /// zlib (older tools packed text so).
    Zlib,
    /// Encrypted, or packed in a way not read here.
    Unknown,
}

#[derive(Debug, Clone)]
struct Entry {
    number: u64,
    kind: u64,
    codec: String,
    private: Vec<u8>,
    language: String,
    packed: Packed,
    size: (u32, u32),
    /// The sides the film is to be shown with, in whatever measure (0: not said).
    shown: (u32, u32),
    turn: Turn,
}

/// The head of a file: everything outside the clusters.
struct Head {
    segment: Element,
    /// Nanoseconds of one tick.
    scale: u64,
    duration: Option<Duration>,
    tracks: Vec<Entry>,
    /// Where the first cluster begins.
    first: u64,
}

impl Head {
    fn read(e: &mut Ebml) -> Option<Head> {
        let len = e.len();
        let start = e.element(0, len).filter(|h| h.id == EBML)?;
        let segment = e.element(start.to, len).filter(|s| s.id == SEGMENT)?;
        let mut head = Head {
            segment,
            scale: 1_000_000,
            duration: None,
            tracks: Vec::new(),
            first: segment.to,
        };
        let mut ticks = None;
        let mut at = segment.from;
        for _ in 0..MAX_PARTS {
            let Some(part) = e.element(at, segment.to) else {
                break;
            };
            match part.id {
                INFO => {
                    for i in e.children(&part, MAX_PARTS) {
                        match i.id {
                            TIMESTAMP_SCALE => {
                                let scale = e.uint(&i).filter(|s| *s > 0);
                                head.scale = scale.unwrap_or(head.scale);
                            }
                            DURATION => ticks = float(&e.bytes(&i, 8).unwrap_or_default()),
                            _ => {}
                        }
                    }
                }
                TRACKS => {
                    for t in e.children(&part, MAX_TRACKS) {
                        if t.id == TRACK_ENTRY {
                            head.tracks.extend(entry(e, &t));
                        }
                    }
                }
                CLUSTER => {
                    head.first = at;
                    break;
                }
                _ => {}
            }
            at = part.to;
        }
        let nanos = ticks.map(|t| t * head.scale as f64);
        head.duration = nanos
            .filter(|n| n.is_finite() && (1.0..1e18).contains(n))
            .map(|n| Duration::from_nanos(n as u64));
        Some(head)
    }

    fn time(&self, ticks: i64) -> Duration {
        Duration::from_nanos((ticks.max(0) as u64).saturating_mul(self.scale))
    }
}

/// A floating point number of four or eight bytes.
fn float(b: &[u8]) -> Option<f64> {
    match b.len() {
        4 => Some(f64::from(f32::from_be_bytes(b.try_into().ok()?))),
        8 => Some(f64::from_be_bytes(b.try_into().ok()?)),
        _ => None,
    }
}

fn entry(e: &mut Ebml, track: &Element) -> Option<Entry> {
    let mut t = Entry {
        number: 0,
        kind: 0,
        codec: String::new(),
        private: Vec::new(),
        language: String::new(),
        packed: Packed::Plain,
        size: (0, 0),
        shown: (0, 0),
        turn: Turn::default(),
    };
    for i in e.children(track, MAX_PARTS) {
        match i.id {
            TRACK_NUMBER => t.number = e.uint(&i)?,
            TRACK_TYPE => t.kind = e.uint(&i)?,
            CODEC_ID => t.codec = e.text(&i, 64)?,
            CODEC_PRIVATE => t.private = e.bytes(&i, MAX_PRIVATE).unwrap_or_default(),
            LANGUAGE => t.language = e.text(&i, 32).unwrap_or_default(),
            LANGUAGE_BCP47 if t.language.is_empty() => {
                t.language = e.text(&i, 32).unwrap_or_default();
            }
            ENCODINGS => t.packed = packed(e, &i),
            VIDEO => {
                (t.size, t.shown) = sides(e, &i);
                t.turn = turn(e, &i).unwrap_or_default();
            }
            _ => {}
        }
    }
    if t.language.is_empty() {
        // the format's own default
        t.language = "eng".to_owned();
    }
    (t.number > 0).then_some(t)
}

/// How many points a film has, and the sides it is to be shown with (0: not said).
fn sides(e: &mut Ebml, video: &Element) -> ((u32, u32), (u32, u32)) {
    /// "The unit is not known."
    const UNKNOWN: u32 = 4;
    let (mut size, mut shown, mut unit) = ((0, 0), (0, 0), 0);
    for v in e.children(video, MAX_PARTS) {
        let place = match v.id {
            PIXEL_WIDTH => &mut size.0,
            PIXEL_HEIGHT => &mut size.1,
            DISPLAY_WIDTH => &mut shown.0,
            DISPLAY_HEIGHT => &mut shown.1,
            DISPLAY_UNIT => &mut unit,
            _ => continue,
        };
        let number = Some(&v).filter(|v| v.to - v.from <= 8);
        let number = number.and_then(|v| e.uint(v));
        *place = number.and_then(|n| u32::try_from(n).ok()).unwrap_or(0);
    }
    let shown = match (unit, shown) {
        (UNKNOWN, _) => (0, 0),
        // in points, and one side alone: the other is that of the points
        (0, (w @ 1.., 0)) => (w, size.1),
        (0, (0, h @ 1..)) => (size.0, h),
        _ => shown,
    };
    (size, shown)
}

/// How the film is to be turned (`ProjectionPoseRoll`, against the clock).
fn turn(e: &mut Ebml, video: &Element) -> Option<Turn> {
    let inside = e.children(video, MAX_PARTS);
    let projection = inside.iter().find(|i| i.id == PROJECTION)?;
    let inside = e.children(projection, MAX_PARTS);
    let roll = inside.iter().find(|i| i.id == ROLL)?;
    Some(Turn::against_the_clock(float(&e.bytes(roll, 8)?)?))
}

fn packed(e: &mut Ebml, encodings: &Element) -> Packed {
    let list = e.children(encodings, 8);
    let [one] = list.as_slice() else {
        return Packed::Unknown;
    };
    if one.id != ENCODING {
        return Packed::Unknown;
    }
    let mut out = Packed::Unknown;
    for i in e.children(one, 16) {
        match i.id {
            ENCRYPTION => return Packed::Unknown,
            COMPRESSION => {
                let (mut algo, mut settings) = (0, Vec::new());
                for c in e.children(&i, 8) {
                    match c.id {
                        COMPRESSION_ALGO => algo = e.uint(&c).unwrap_or(u64::MAX),
                        COMPRESSION_SETTINGS => settings = e.bytes(&c, 1024).unwrap_or_default(),
                        _ => {}
                    }
                }
                out = match algo {
                    0 => Packed::Zlib,
                    3 => Packed::Stripped(settings),
                    _ => Packed::Unknown,
                };
            }
            _ => {}
        }
    }
    out
}

/// What comes out of the zlib data `data`, at most `max` bytes; `Err`: what came out before it
/// broke off. Both cost work: `None` when `e` has none left.
fn unpack(e: &Ebml, data: &[u8], max: usize) -> Option<Result<Vec<u8>, Vec<u8>>> {
    let out = decompress_to_vec_zlib_with_limit(data, max).map_err(|cut| cut.output);
    let made = out.as_ref().map_or_else(Vec::len, Vec::len);
    e.unpacked(made).then_some(out)
}

impl Packed {
    /// The beginning of what lies packed from `from` to `to`: some 64 bytes, or fewer.
    pub(crate) fn start(&self, e: &mut Ebml, (from, to): (u64, u64)) -> Option<Vec<u8>> {
        let part = (from, to.min(from.saturating_add(HEAD as u64)));
        if *self != Packed::Zlib {
            return self.read(e, part, HEAD);
        }
        let data = e.range(part.0, part.1, HEAD)?;
        Some(unpack(e, &data, 64)?.unwrap_or_else(|some| some))
    }

    /// What lies packed from `from` to `to`, when it is at most `max` bytes packed and unpacked.
    pub(crate) fn read(
        &self,
        e: &mut Ebml,
        (from, to): (u64, u64),
        max: usize,
    ) -> Option<Vec<u8>> {
        let data = e.range(from, to, max)?;
        match self {
            Packed::Plain => Some(data),
            Packed::Stripped(first) => Some([first.as_slice(), &data].concat()),
            Packed::Zlib => unpack(e, &data, max)?.ok(),
            Packed::Unknown => None,
        }
    }
}

/// One block: whose it is, when it is shown, and where its data lies.
struct Block {
    track: u64,
    ticks: i64,
    key: bool,
    /// Its length in ticks, when the file says.
    length: Option<u64>,
    from: u64,
    to: u64,
}

/// Walks the blocks of the clusters, forward.
struct Walk {
    e: Ebml,
    segment: Element,
    at: u64,
    /// The end of the cluster `at` is in (a cluster without a size: the segment's end).
    cluster_end: u64,
    cluster_ticks: u64,
}

impl Walk {
    fn new(e: Ebml, head: &Head) -> Walk {
        Walk {
            e,
            segment: head.segment,
            at: head.first,
            cluster_end: head.first,
            cluster_ticks: 0,
        }
    }

    /// Goes on at the cluster that begins at `at`.
    fn go_to(&mut self, at: u64) {
        (self.at, self.cluster_end, self.cluster_ticks) = (at, at, 0);
    }

    fn block(&mut self, b: &Element, key: Option<bool>, length: Option<u64>) -> Option<Block> {
        let head = self.e.head(b, 12);
        let (track, n) = vint(head)?;
        let rest = head.get(n..n + 3)?;
        let rel = i64::from(i16::from_be_bytes([rest[0], rest[1]]));
        let flags = rest[2];
        if flags & 0x06 != 0 {
            // several frames in one block: used for sound only
            return None;
        }
        Some(Block {
            track: track?,
            ticks: i64::try_from(self.cluster_ticks).ok()?.checked_add(rel)?,
            key: key.unwrap_or(flags & 0x80 != 0),
            length,
            from: b.from + n as u64 + 3,
            to: b.to,
        })
    }

    fn group(&mut self, group: &Element) -> Option<Block> {
        let (mut block, mut length, mut key) = (None, None, true);
        for i in self.e.children(group, 32) {
            match i.id {
                BLOCK => block = Some(i),
                BLOCK_DURATION => length = self.e.uint(&i),
                REFERENCE => key = false,
                _ => {}
            }
        }
        self.block(&block?, Some(key), length)
    }

    /// The next block of any track; `None` at the end.
    fn next(&mut self) -> Option<Block> {
        loop {
            let e = self.e.element(self.at, self.segment.to)?;
            if self.at >= self.cluster_end || e.id == CLUSTER {
                // between clusters: only a cluster is gone into
                if e.id == CLUSTER {
                    self.at = e.from;
                    self.cluster_end = e.to;
                    self.cluster_ticks = 0;
                } else {
                    self.at = e.to;
                }
                continue;
            }
            self.at = e.to.max(self.at + 1);
            let block = match e.id {
                CLUSTER_TIME => {
                    self.cluster_ticks = self.e.uint(&e).unwrap_or(0);
                    None
                }
                SIMPLE_BLOCK => self.block(&e, None, None),
                BLOCK_GROUP => self.group(&e),
                _ => None,
            };
            if block.is_some() {
                return block;
            }
        }
    }
}

/// The H.264 pictures of a Matroska or WebM file.
pub(crate) struct MkvVideo {
    walk: Walk,
    head: Head,
    track: Entry,
    decoder: H264,
    /// Nothing is decoded before the first key picture.
    keyed: bool,
}

/// SPS and PPS with start codes and the length of a unit's length, out of `avcC`.
fn parameters(avcc: &[u8]) -> Option<(Vec<u8>, usize)> {
    let length = usize::from(avcc.get(4)? & 3) + 1;
    let mut out = Vec::new();
    let mut at = 5;
    for mask in [0x1F, 0xFF] {
        let count = avcc.get(at)? & mask;
        at += 1;
        for _ in 0..count {
            let n = usize::from(u16::from_be_bytes([*avcc.get(at)?, *avcc.get(at + 1)?]));
            out.extend_from_slice(&START);
            out.extend_from_slice(avcc.get(at + 2..at + 2 + n)?);
            at += 2 + n;
        }
    }
    (!out.is_empty()).then_some((out, length))
}

/// The name of a video codec for the person.
fn codec_name(id: &str) -> String {
    match id {
        "V_VP8" => "VP8",
        "V_VP9" => "VP9",
        "V_AV1" => "AV1",
        "V_MPEGH/ISO/HEVC" => "H.265",
        other => other.strip_prefix("V_").unwrap_or(other),
    }
    .to_owned()
}

impl MkvVideo {
    pub(crate) fn open(source: &Source) -> Result<MkvVideo, VideoError> {
        let mut e = Ebml::new(source);
        let head = Head::read(&mut e).ok_or(VideoError::NoVideo)?;
        let track = head.tracks.iter().find(|t| t.kind == 1).cloned();
        let track = track.ok_or(VideoError::NoVideo)?;
        if track.codec != "V_MPEG4/ISO/AVC" || track.packed == Packed::Unknown {
            return Err(VideoError::Codec(codec_name(&track.codec)));
        }
        let (header, length) = parameters(&track.private).ok_or(VideoError::Decoder)?;
        let mut decoder = H264::new(header, length)?;
        decoder.look.shown_as(track.size, track.shown);
        decoder.look.turn = track.turn;
        Ok(MkvVideo {
            walk: Walk::new(e, &head),
            head,
            track,
            decoder,
            keyed: false,
        })
    }

    pub(crate) fn size(&self) -> (u32, u32) {
        self.track.size
    }

    pub(crate) fn duration(&self) -> Option<Duration> {
        self.head.duration
    }

    /// Goes on at the last cluster that begins at or before `to` with a key picture.
    pub(crate) fn seek(&mut self, to: Duration) {
        let mut clusters = Vec::new();
        let mut at = self.head.first;
        while let Some(c) = self.walk.e.element(at, self.head.segment.to) {
            if c.id == CLUSTER {
                // a cluster without a size hides the ones behind it: from the start then
                let time = self.walk.e.children(&c, 4);
                let time = time.iter().find(|t| t.id == CLUSTER_TIME);
                let ticks = time.and_then(|t| self.walk.e.uint(t)).unwrap_or(0);
                let ticks = i64::try_from(ticks).unwrap_or(i64::MAX);
                if self.head.time(ticks) > to && !clusters.is_empty() {
                    break;
                }
                clusters.push(at);
                if c.open {
                    break;
                }
            }
            at = c.to;
        }
        // back to one whose first picture is a key picture (as a rule the first try)
        let begins_with_key = |walk: &mut Walk, at: u64, track: u64| {
            walk.go_to(at);
            while let Some(b) = walk.next() {
                if b.track == track {
                    return b.key;
                }
            }
            false
        };
        let track = self.track.number;
        let start = clusters.iter().rev().take(64);
        let start = start
            .copied()
            .find(|at| begins_with_key(&mut self.walk, *at, track));
        self.walk.go_to(start.unwrap_or(self.head.first));
        self.keyed = false;
        self.decoder.restart();
    }

    pub(crate) fn next_picture(&mut self) -> Option<(Duration, Picture)> {
        while let Some(b) = self.walk.next() {
            if b.track != self.track.number {
                continue;
            }
            self.keyed |= b.key;
            if !self.keyed {
                continue;
            }
            let (packed, place) = (&self.track.packed, (b.from, b.to));
            let Some(data) = packed.read(&mut self.walk.e, place, MAX_FRAME) else {
                continue;
            };
            let at = self.head.time(b.ticks);
            if let Some(ready) = self.decoder.feed(at, &data) {
                return Some(ready);
            }
        }
        self.decoder.end()
    }
}

#[cfg(test)]
#[path = "mkv_tests.rs"]
pub(crate) mod tests;
