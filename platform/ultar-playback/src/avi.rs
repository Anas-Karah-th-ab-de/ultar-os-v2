//! The pictures of an AVI file with Motion JPEG video: what the camera app records
//! (`ultar_mjpeg::avi`) and what many cameras write. Each picture is a JPEG of its own, so every
//! picture is a key picture and moving in the file is exact.
//!
//! The RIFF chunks are walked within the file's real length (a cut file ends early instead of
//! leading the reader astray, a length in a chunk is never trusted beyond it); the pictures are
//! found through the index (`idx1`) or, without one, by walking the `movi` list. Pictures
//! without Huffman tables (as USB cameras send them) get the standard ones
//! (`ultar_mjpeg::with_tables`); each is decoded by `zune-jpeg` (pure Rust). The sound of an AVI
//! (16-bit PCM, as the camera records it with the person's yes) is read by `avi_sound`.

use crate::source::{Reader, Source};
use crate::video::{VideoError, MAX_WIDTH};
use crate::Picture;
use std::io::{Read, Seek, SeekFrom};
use std::time::Duration;
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::options::DecoderOptions;
use zune_jpeg::JpegDecoder;

/// Most pictures taken from one file (a camera's 3 GiB at 30 a second are far fewer).
const MAX_PICTURES: usize = 1 << 21;
/// Largest picture read.
const MAX_JPEG: u32 = 16 << 20;
/// Largest list of stream headers (`hdrl`) read.
const MAX_HEADER: u32 = 64 << 10;
/// Most chunks walked at the top of the file.
const MAX_TOP: usize = 1024;
/// Largest picture decoded, in pixels (and its widest and highest side).
const MAX_PIXELS: usize = 1 << 24;
const MAX_SIDE: usize = 8192;
/// How many pictures at the start may fail before the file counts as damaged.
const PROBE: usize = 16;
/// How long a picture is shown when the file names no usable rate (30 a second).
const DEFAULT_EACH: Duration = Duration::from_micros(33_333);
/// The names a Motion JPEG video goes by.
const MJPEG: [[u8; 4]; 7] = [
    *b"MJPG", *b"mjpg", *b"JPEG", *b"jpeg", *b"AVRn", *b"AVDJ", *b"dmb1",
];

/// Whether `source` is an AVI file (RIFF of the form `AVI `).
pub fn is_avi(source: &Source) -> bool {
    let mut head = [0u8; 12];
    read_at(&mut source.reader(), 0, &mut head) && &head[..4] == b"RIFF" && &head[8..] == b"AVI "
}

pub(crate) fn read_at(r: &mut Reader, at: u64, buf: &mut [u8]) -> bool {
    r.seek(SeekFrom::Start(at)).is_ok() && r.read_exact(buf).is_ok()
}

pub(crate) fn u32_at(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 4)
        .map_or(0, |s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// A chunk's name and length at `at`.
pub(crate) fn chunk(r: &mut Reader, at: u64) -> Option<([u8; 4], u32)> {
    let mut head = [0u8; 8];
    read_at(r, at, &mut head).then(|| {
        let id = [head[0], head[1], head[2], head[3]];
        (id, u32_at(&head, 4))
    })
}

/// What the stream headers say about the video stream.
#[derive(Debug, Clone, PartialEq)]
struct Head {
    /// The stream's number as its chunks are named (`00` of `00dc`).
    tag: [u8; 2],
    codec: [u8; 4],
    each: Duration,
    size: (u32, u32),
}

/// How long one picture is shown: the stream's rate, else the main header's, else 30 a second.
fn each_of(scale: u32, rate: u32, micros: u32) -> Duration {
    let sane = |d: Duration| (Duration::from_millis(1)..=Duration::from_secs(10)).contains(&d);
    let stream = (scale > 0 && rate > 0)
        .then(|| Duration::from_secs_f64(f64::from(scale) / f64::from(rate)));
    let main = Duration::from_micros(u64::from(micros));
    stream
        .filter(|d| sane(*d))
        .or_else(|| sane(main).then_some(main))
        .unwrap_or(DEFAULT_EACH)
}

/// The video stream in the stream headers `hdrl` (its body, after the list's name).
fn head_of(hdrl: &[u8]) -> Option<Head> {
    let (mut at, mut stream, mut micros, mut found) = (0usize, 0u8, 0u32, None);
    while at + 8 <= hdrl.len() {
        let size = u32_at(hdrl, at + 4) as usize;
        let body = hdrl.get(at + 8..(at + 8).saturating_add(size).min(hdrl.len()))?;
        match &hdrl[at..at + 4] {
            b"avih" => micros = u32_at(body, 0),
            // the streams are numbered in the order of their lists
            b"LIST" if body.get(..4) == Some(b"strl") => {
                if found.is_none() {
                    found = strl(&body[4..], stream);
                }
                stream = stream.saturating_add(1);
            }
            _ => {}
        }
        at = at
            .saturating_add(8)
            .saturating_add(size)
            .saturating_add(size & 1);
    }
    found.map(|(head, scale, rate)| Head {
        each: each_of(scale, rate, micros),
        ..head
    })
}

/// One stream's headers (`strh`, `strf`) when it is video: its head without the rate, and the
/// rate's scale and rate.
fn strl(list: &[u8], stream: u8) -> Option<(Head, u32, u32)> {
    let (mut at, mut strh, mut strf) = (0usize, None, None);
    while at + 8 <= list.len() {
        let size = u32_at(list, at + 4) as usize;
        let body = list.get(at + 8..(at + 8).saturating_add(size).min(list.len()))?;
        match &list[at..at + 4] {
            b"strh" => strh = Some(body),
            b"strf" => strf = Some(body),
            _ => {}
        }
        at = at
            .saturating_add(8)
            .saturating_add(size)
            .saturating_add(size & 1);
    }
    let strh = strh.filter(|h| h.get(..4) == Some(b"vids"))?;
    let strf = strf.unwrap_or_default();
    // the codec is named in the stream header and in the picture format; either will do
    let named = |b: &[u8], at: usize| b.get(at..at + 4).and_then(|s| <[u8; 4]>::try_from(s).ok());
    let codec = [named(strh, 4), named(strf, 16)]
        .into_iter()
        .flatten()
        .find(|c| MJPEG.contains(c))
        .or_else(|| named(strf, 16))
        .unwrap_or_default();
    let size = (u32_at(strf, 4), u32_at(strf, 8));
    let digits = [b'0' + stream / 10 % 10, b'0' + stream % 10];
    let head = Head {
        tag: digits,
        codec,
        each: DEFAULT_EACH,
        size,
    };
    Some((head, u32_at(strh, 20), u32_at(strh, 24)))
}

/// Whether `id` names a picture of the stream `tag` (`00dc`, `00db`).
fn is_picture(id: &[u8; 4], tag: [u8; 2]) -> bool {
    id[..2] == tag && (&id[2..] == b"dc" || &id[2..] == b"db")
}

/// Where the top-level parts of the file are.
#[derive(Default)]
pub(crate) struct Parts {
    /// The stream headers' body (after the list's name).
    pub(crate) hdrl: Option<Vec<u8>>,
    /// Where the `movi` list's name is (the index counts from there).
    pub(crate) movi: Option<u64>,
    /// The index: where its entries start and their length in bytes.
    pub(crate) index: Option<(u64, u32)>,
}

/// Walks the chunks at the top of the file (within its real length).
pub(crate) fn parts(r: &mut Reader, len: u64) -> Parts {
    let mut found = Parts::default();
    let mut at = 12u64;
    for _ in 0..MAX_TOP {
        let Some((id, size)) = chunk(r, at) else {
            break;
        };
        let body = at + 8;
        let mut kind = [0u8; 4];
        if &id == b"LIST" && read_at(r, body, &mut kind) {
            if &kind == b"hdrl" && found.hdrl.is_none() {
                let mut hdrl = vec![0u8; size.clamp(4, MAX_HEADER) as usize - 4];
                found.hdrl = read_at(r, body + 4, &mut hdrl).then_some(hdrl);
            } else if &kind == b"movi" && found.movi.is_none() {
                found.movi = Some(body);
            }
        } else if &id == b"idx1" {
            found.index = Some((body, size));
        }
        at = body + u64::from(size) + u64::from(size & 1);
        if at >= len {
            break;
        }
    }
    found
}

/// The pictures the index names: where each one's bytes are and how many (0: none, the one
/// before stays). `None` when the index does not lead to the pictures.
fn from_index(
    r: &mut Reader,
    index: (u64, u32),
    movi: u64,
    tag: [u8; 2],
    len: u64,
) -> Option<Vec<(u64, u32)>> {
    chunks_of(r, index, movi, &|id| is_picture(id, tag), len)
}

/// The chunks the index names that `ours` takes (pictures of a stream, or its sound): where
/// each one's bytes are and how many (0: too large). `None` when the index does not lead to them.
pub(crate) fn chunks_of(
    r: &mut Reader,
    (at, size): (u64, u32),
    movi: u64,
    ours: &dyn Fn(&[u8; 4]) -> bool,
    len: u64,
) -> Option<Vec<(u64, u32)>> {
    // a cut index is read as far as it goes
    let count = (size / 16) as usize;
    let there = usize::try_from(len.saturating_sub(at) / 16).unwrap_or(usize::MAX);
    let mut entries = vec![0u8; count.min(there).min(MAX_PICTURES) * 16];
    if !read_at(r, at, &mut entries) {
        return None;
    }
    let ours = entries
        .chunks_exact(16)
        .filter(|e| ours(&[e[0], e[1], e[2], e[3]]));
    // offsets count from the `movi` list's name, or (some writers) from the file's start
    let (first_id, first_at) = ours
        .clone()
        .find(|e| u32_at(e, 12) > 0)
        .map(|e| ([e[0], e[1], e[2], e[3]], u32_at(e, 8)))?;
    let base = [movi, 0]
        .into_iter()
        .find(|base| chunk(r, base + u64::from(first_at)).is_some_and(|(id, _)| id == first_id))?;
    let mut pictures = Vec::new();
    for e in ours {
        let (data, bytes) = (base + u64::from(u32_at(e, 8)) + 8, u32_at(e, 12));
        if data.saturating_add(u64::from(bytes)) > len {
            break; // the file was cut here
        }
        pictures.push((data, if bytes > MAX_JPEG { 0 } else { bytes }));
    }
    Some(pictures)
}

/// The pictures found by walking the `movi` list from `at` to the file's end: for a file
/// without an index, or one whose recording was cut off before it was written.
fn walk(r: &mut Reader, at: u64, tag: [u8; 2], len: u64) -> Vec<(u64, u32)> {
    walk_for(r, at, &|id| is_picture(id, tag), len)
}

/// The chunks `ours` takes, found by walking the `movi` list from `at` to the file's end.
pub(crate) fn walk_for(
    r: &mut Reader,
    mut at: u64,
    ours: &dyn Fn(&[u8; 4]) -> bool,
    len: u64,
) -> Vec<(u64, u32)> {
    let mut pictures = Vec::new();
    while pictures.len() < MAX_PICTURES {
        let Some((id, size)) = chunk(r, at) else {
            break;
        };
        let body = at + 8;
        if &id == b"LIST" {
            at = body + 4; // a group of chunks (`rec `): its chunks follow
            continue;
        }
        // a stream's chunk (`00dc`, `01wb`), padding, or an index of the newer kind (`ix00`)
        let stream =
            id[..2].iter().all(u8::is_ascii_digit) && id[2..].iter().all(u8::is_ascii_alphabetic);
        let known = stream || &id == b"JUNK" || &id[..2] == b"ix";
        if !known || body + u64::from(size) > len {
            break; // the index, something else, or the cut end
        }
        if ours(&id) {
            pictures.push((body, if size > MAX_JPEG { 0 } else { size }));
        }
        at = body + u64::from(size) + u64::from(size & 1);
    }
    pictures
}

/// A JPEG picture as `0xXXRRGGBB` rows, at most [`MAX_WIDTH`] wide; `None` when it is none.
pub(crate) fn decode(jpeg: &[u8]) -> Option<Picture> {
    let full = ultar_mjpeg::with_tables(jpeg)?;
    let options = DecoderOptions::default()
        .set_max_width(MAX_SIDE)
        .set_max_height(MAX_SIDE);
    let mut d = JpegDecoder::new_with_options(ZCursor::new(&full[..]), options);
    d.decode_headers().ok()?;
    let info = d.info()?;
    let (w, h) = (usize::from(info.width), usize::from(info.height));
    if w == 0 || h == 0 || w * h > MAX_PIXELS {
        return None;
    }
    let pixels = d.decode().ok()?;
    let n = d.output_colorspace()?.num_components();
    if n == 0 || pixels.len() < w * h * n {
        return None;
    }
    let step = w.div_ceil(MAX_WIDTH).max(1);
    let (ow, oh) = (w / step, h / step);
    let mut xrgb = Vec::with_capacity(ow * oh * 4);
    for y in 0..oh {
        for x in 0..ow {
            let at = ((y * step) * w + x * step) * n;
            let (r, g, b) = if n >= 3 {
                (pixels[at], pixels[at + 1], pixels[at + 2])
            } else {
                (pixels[at], pixels[at], pixels[at])
            };
            xrgb.extend_from_slice(&[b, g, r, 0xFF]);
        }
    }
    Some(Picture {
        width: u32::try_from(ow).ok()?,
        height: u32::try_from(oh).ok()?,
        shape: (u32::try_from(w).ok()?, u32::try_from(h).ok()?),
        xrgb,
    })
}

/// The Motion JPEG pictures of an AVI file.
pub(crate) struct AviVideo {
    reader: Reader,
    /// Where each picture's bytes are and how many (0: none, the picture before stays).
    pictures: Vec<(u64, u32)>,
    /// How long each picture is shown.
    each: Duration,
    next: usize,
    /// Width and height of the video.
    pub(crate) size: (u32, u32),
}

impl AviVideo {
    /// The video of the AVI file in `source`: `NoVideo` when it is none or has no video stream,
    /// `Codec` for a video that is not Motion JPEG, `Damaged` when no picture can be found or
    /// none of the first can be decoded.
    pub(crate) fn open(source: &Source) -> Result<AviVideo, VideoError> {
        let len = source.len();
        let mut reader = source.reader();
        if !is_avi(source) {
            return Err(VideoError::NoVideo);
        }
        let found = parts(&mut reader, len);
        let head = found
            .hdrl
            .as_deref()
            .and_then(head_of)
            .ok_or(VideoError::NoVideo)?;
        if !MJPEG.contains(&head.codec) {
            let name: String = head
                .codec
                .iter()
                .filter(|b| b.is_ascii_graphic())
                .map(|&b| char::from(b))
                .collect();
            let name = if name.is_empty() {
                "?".to_owned()
            } else {
                name
            };
            return Err(VideoError::Codec(name));
        }
        let movi = found.movi.ok_or(VideoError::Damaged)?;
        let indexed = found
            .index
            .and_then(|index| from_index(&mut reader, index, movi, head.tag, len));
        let pictures = match indexed {
            Some(pictures) if !pictures.is_empty() => pictures,
            _ => walk(&mut reader, movi + 4, head.tag, len),
        };
        let mut video = AviVideo {
            reader,
            pictures,
            each: head.each,
            next: 0,
            size: head.size,
        };
        // a file whose first pictures are no pictures is damaged, not a black film
        let probe: Vec<(u64, u32)> = video.pictures.iter().take(PROBE).copied().collect();
        let first = probe
            .into_iter()
            .find_map(|(at, bytes)| video.read(at, bytes));
        let picture = first.ok_or(VideoError::Damaged)?;
        if video.size.0 == 0 || video.size.1 == 0 {
            video.size = (picture.width, picture.height);
        }
        Ok(video)
    }

    /// Length of the video.
    pub(crate) fn duration(&self) -> Duration {
        self.each
            .saturating_mul(u32::try_from(self.pictures.len()).unwrap_or(u32::MAX))
    }

    /// Number (from 0) of the picture shown at `at`; the last one for a time behind the end.
    pub(crate) fn picture_at(&self, at: Duration) -> usize {
        let n = (at.as_secs_f64() / self.each.as_secs_f64()) as usize;
        n.min(self.pictures.len().saturating_sub(1))
    }

    /// Goes on at `to` (every picture is a key picture).
    pub(crate) fn seek(&mut self, to: Duration) {
        self.next = self.picture_at(to);
    }

    /// The next picture and when it is shown; `None` at the end. A picture that cannot be read
    /// or decoded is passed over (the one before stays on the screen).
    pub(crate) fn next_picture(&mut self) -> Option<(Duration, Picture)> {
        while let Some(&(at, bytes)) = self.pictures.get(self.next) {
            let n = self.next;
            self.next += 1;
            if let Some(picture) = self.read(at, bytes) {
                let shown = self
                    .each
                    .saturating_mul(u32::try_from(n).unwrap_or(u32::MAX));
                return Some((shown, picture));
            }
        }
        None
    }

    /// The picture of `bytes` bytes at `at`, decoded; `None` for none.
    fn read(&mut self, at: u64, bytes: u32) -> Option<Picture> {
        if bytes == 0 {
            return None;
        }
        let mut jpeg = vec![0u8; bytes as usize];
        read_at(&mut self.reader, at, &mut jpeg).then(|| decode(&jpeg))?
    }
}

#[cfg(test)]
#[path = "avi_tests.rs"]
mod tests;
