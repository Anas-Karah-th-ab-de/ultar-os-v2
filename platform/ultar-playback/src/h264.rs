//! One H.264 stream taken apart into pictures by OpenH264, whatever file it came from.
//!
//! A picture may refer to one that is shown later (B pictures, in nearly every film): the file
//! then holds the later one first. The decoder puts them into the order of showing and holds
//! some back for that, so a picture that comes out is not the one just put in: the times
//! wait here ([`H264::feed`]) and each picture takes the earliest one.

use crate::video::{picture, VideoError};
use crate::{shape, Picture};
use openh264::decoder::{Decoder, DecoderConfig, Flush};
use openh264::OpenH264API;
use std::collections::{BTreeSet, VecDeque};
use std::time::Duration;

/// The Annex B start code.
pub(crate) const START: [u8; 4] = [0, 0, 0, 1];
/// Times waiting for their picture at most (the format lets a decoder hold back 16).
const MAX_WAITING: usize = 32;

pub(crate) struct H264 {
    decoder: Decoder,
    /// SPS and PPS with start codes.
    header: Vec<u8>,
    /// How many bytes the length of a unit takes.
    length: usize,
    /// The shape of the film's points.
    point: (u32, u32),
    /// `false` until the decoder got the parameter sets.
    primed: bool,
    waiting: BTreeSet<Duration>,
    /// The pictures the decoder still held at the end of the file.
    tail: Option<VecDeque<Picture>>,
}

impl H264 {
    pub(crate) fn new(header: Vec<u8>, length: usize) -> Result<H264, VideoError> {
        Ok(H264 {
            decoder: decoder()?,
            point: shape::of_stream(&header),
            header,
            length,
            primed: false,
            waiting: BTreeSet::new(),
            tail: None,
        })
    }

    /// The file itself says how the film is to be shown: `shown` for its `size`.
    pub(crate) fn show_as(&mut self, size: (u32, u32), shown: (u32, u32)) {
        let point = (shown.0.checked_mul(size.1), shown.1.checked_mul(size.0));
        if let (Some(across @ 1..), Some(down @ 1..)) = point {
            self.point = (across, down);
        }
    }

    /// One coded picture (units with their length in front), shown at `at`; gives a picture
    /// that is ready, which may be an earlier one. What the decoder cannot use gives none.
    pub(crate) fn feed(&mut self, at: Duration, data: &[u8]) -> Option<(Duration, Picture)> {
        let mut annex_b = Vec::new();
        if !self.primed {
            annex_b.clone_from(&self.header);
            self.primed = true;
        }
        annex_b.extend(to_annex_b(data, self.length));
        self.waiting.insert(at);
        if self.waiting.len() > MAX_WAITING {
            self.waiting.pop_first();
        }
        let yuv = self.decoder.decode(&annex_b).ok()??;
        let picture = picture(&yuv, self.point);
        Some((self.waiting.pop_first()?, picture))
    }

    /// The end of the file: the pictures the decoder still held, one by one.
    pub(crate) fn end(&mut self) -> Option<(Duration, Picture)> {
        if self.tail.is_none() {
            let rest = self.decoder.flush_remaining().unwrap_or_default();
            let whole = rest.iter().map(|yuv| picture(yuv, self.point));
            self.tail = Some(whole.collect());
        }
        let picture = self.tail.as_mut()?.pop_front()?;
        Some((self.waiting.pop_first()?, picture))
    }

    /// Goes on somewhere else in the file, at a key picture. A decoder of its own: what the
    /// old one held belongs to the place left.
    pub(crate) fn restart(&mut self) {
        if let Ok(new) = decoder() {
            self.decoder = new;
        }
        self.primed = false;
        self.waiting.clear();
        self.tail = None;
    }
}

fn decoder() -> Result<Decoder, VideoError> {
    // without "flush after decode" the decoder keeps the order of showing
    let config = DecoderConfig::new().flush_after_decode(Flush::NoFlush);
    Decoder::with_api_config(OpenH264API::from_source(), config).map_err(|_| VideoError::Decoder)
}

/// Units with their length in front (MP4, Matroska) as an Annex B stream.
pub(crate) fn to_annex_b(sample: &[u8], length: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(sample.len() + 16);
    let mut rest = sample;
    while rest.len() > length {
        let n = rest[..length]
            .iter()
            .fold(0usize, |a, b| (a << 8) | usize::from(*b));
        rest = &rest[length..];
        let take = n.min(rest.len());
        out.extend_from_slice(&START);
        out.extend_from_slice(&rest[..take]);
        rest = &rest[take..];
    }
    out
}
