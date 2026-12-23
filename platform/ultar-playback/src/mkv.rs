//! Matroska and WebM files (`.mkv`, `.webm`): their H.264 pictures and their text tracks. The
//! sound is read by symphonia ([`crate::audio`]), which hands out no text track and whose
//! packets do not say what a picture needs.
//!
//! A file is `Segment` → `Tracks` (what is in it) and `Cluster`s (a time, then blocks: a track
//! number, a time against the cluster's, the data). Pictures are read block by block as they
//! are shown; moving goes over the clusters' heads to the last one before the wanted time that
//! begins with a key picture. Text tracks need a walk over every block's head
//! ([`text_tracks`]) – the caller does that off the window's thread.

use crate::ebml::{vint, Ebml, Element};
use crate::h264::{H264, START};
use crate::source::Source;
use crate::text::{Line, Track, MAX_BYTES, MAX_LINES, MAX_SAMPLE};
use crate::video::VideoError;
use crate::Picture;
use std::sync::atomic::{AtomicBool, Ordering};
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
/// How long a line without a length is shown at most.
const DEFAULT_LINE: Duration = Duration::from_secs(5);

/// Whether `source` is a Matroska or WebM file.
pub fn is_mkv(source: &Source) -> bool {
    let mut e = Ebml::new(source);
    let len = e.len();
    e.element(0, len).is_some_and(|h| h.id == EBML)
}

/// How a track's data is packed.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Packed {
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
                for v in e.children(&i, MAX_PARTS) {
                    let n = || u32::try_from(v.to - v.from).unwrap_or(9);
                    if n() <= 8 && matches!(v.id, PIXEL_WIDTH | PIXEL_HEIGHT) {
                        let side = e.uint(&v).and_then(|s| u32::try_from(s).ok());
                        let side = side.unwrap_or(0);
                        if v.id == PIXEL_WIDTH {
                            t.size.0 = side;
                        } else {
                            t.size.1 = side;
                        }
                    }
                }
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

impl Packed {
    fn open(&self, data: Vec<u8>, max: usize) -> Option<Vec<u8>> {
        match self {
            Packed::Plain => Some(data),
            Packed::Stripped(first) => {
                let mut whole = first.clone();
                whole.extend(data);
                Some(whole)
            }
            Packed::Zlib => {
                miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&data, max).ok()
            }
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
        Ok(MkvVideo {
            walk: Walk::new(e, &head),
            head,
            track,
            decoder: H264::new(header, length)?,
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
            let data = self.walk.e.range(b.from, b.to, MAX_FRAME);
            let data = data.and_then(|d| self.track.packed.open(d, MAX_FRAME));
            let Some(data) = data else {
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

/// The text of an `S_TEXT/ASS` block: the last of its nine fields, line breaks as such;
/// drawings are left out.
fn ass_text(block: &str) -> Option<String> {
    let text = block.splitn(9, ',').nth(8)?;
    if ["\\p1", "\\p2", "\\p4"].iter().any(|p| text.contains(p)) {
        return None;
    }
    Some(
        text.replace("\\N", "\n")
            .replace("\\n", "\n")
            .replace("\\h", " "),
    )
}

/// The text of one block of a text track of the form `codec`.
fn line_text(codec: &str, data: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(data);
    let text = match codec {
        "S_TEXT/ASS" | "S_TEXT/SSA" | "S_ASS" | "S_SSA" => ass_text(&text)?,
        // WebM: an id line and a settings line in front
        "D_WEBVTT/SUBTITLES" | "D_WEBVTT/CAPTIONS" => text.splitn(3, '\n').nth(2)?.to_owned(),
        _ => text.into_owned(),
    };
    (!text.trim().is_empty()).then_some(text)
}

fn is_text(codec: &str) -> bool {
    matches!(
        codec,
        "S_TEXT/UTF8"
            | "S_TEXT/ASCII"
            | "S_TEXT/WEBVTT"
            | "S_TEXT/ASS"
            | "S_TEXT/SSA"
            | "S_ASS"
            | "S_SSA"
            | "D_WEBVTT/SUBTITLES"
            | "D_WEBVTT/CAPTIONS"
    )
}

/// The text tracks of the Matroska or WebM file in `source`, in the order of the file; tracks
/// without a line are left out. Not such a file, or none: empty. Every block's head is looked
/// at, so a long film takes a while: `stop` ends the walk (the answer is empty then).
pub fn text_tracks(source: &Source, stop: &AtomicBool) -> Vec<Track> {
    let mut e = Ebml::new(source);
    let Some(head) = Head::read(&mut e) else {
        return Vec::new();
    };
    let wanted = |t: &&Entry| is_text(&t.codec) && t.packed != Packed::Unknown;
    let entries: Vec<Entry> = head.tracks.iter().filter(wanted).cloned().collect();
    if entries.is_empty() {
        return Vec::new();
    }
    // a line without a length ends with the next one, at most after DEFAULT_LINE
    let mut lines: Vec<Vec<(Line, bool)>> = vec![Vec::new(); entries.len()];
    let mut budget = MAX_BYTES;
    let mut walk = Walk::new(e, &head);
    while let Some(b) = walk.next() {
        if stop.load(Ordering::Relaxed) {
            return Vec::new();
        }
        let Some(i) = entries.iter().position(|t| t.number == b.track) else {
            continue;
        };
        let size = b.to - b.from;
        if size > budget {
            break;
        }
        if size > u64::from(MAX_SAMPLE) || lines[i].len() >= MAX_LINES {
            continue;
        }
        budget -= size;
        let data = walk.e.range(b.from, b.to, MAX_SAMPLE as usize);
        let data = data.and_then(|d| entries[i].packed.open(d, MAX_SAMPLE as usize));
        let Some(text) = data.and_then(|d| line_text(&entries[i].codec, &d)) else {
            continue;
        };
        let from = head.time(b.ticks);
        let length = b.length.and_then(|l| i64::try_from(l).ok());
        let length = length.filter(|l| *l > 0).map(|l| head.time(l));
        let to = from + length.unwrap_or(DEFAULT_LINE);
        lines[i].push((Line { from, to, text }, length.is_some()));
    }
    let tracks = entries.into_iter().zip(lines);
    tracks
        .filter(|(_, lines)| !lines.is_empty())
        .map(|(t, mut lines)| {
            lines.sort_by_key(|l| l.0.from);
            for i in 1..lines.len() {
                let next = lines[i].0.from;
                let (line, known) = &mut lines[i - 1];
                if !*known && next > line.from {
                    line.to = line.to.min(next);
                }
            }
            Track {
                language: t.language,
                lines: lines.into_iter().map(|l| l.0).collect(),
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "mkv_tests.rs"]
mod tests;
