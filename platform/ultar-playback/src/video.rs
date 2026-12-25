//! The pictures of a video file: H.264 in MP4 (samples read with the `mp4` crate, pure Rust) or
//! in Matroska/WebM ([`crate::mkv`]), decoded by OpenH264 ([`crate::h264`]), or Motion JPEG in
//! AVI, as the camera records ([`crate::avi`]). Each picture as `0xXXRRGGBB` rows, larger ones
//! reduced to [`MAX_WIDTH`], standing as it is to be shown ([`crate::look`]).

use crate::avi::{is_avi, AviVideo};
use crate::h264::{H264, START};
use crate::look::{Look, Turn};
use crate::mkv::{is_mkv, MkvVideo};
use crate::source::{Reader, Source};
use crate::Picture;
use mp4::{MediaType, Mp4Reader, TrackType};
use std::io::BufReader;
use std::time::Duration;

/// Widest picture kept: Full HD as it is, a wider video is reduced.
pub const MAX_WIDTH: usize = 1920;

/// Why the pictures cannot be shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VideoError {
    /// Not an MP4 file, or no video track.
    NoVideo,
    /// A video codec this player cannot decode (VP9, H.265 …), named.
    Codec(String),
    /// The decoder could not start.
    Decoder,
    /// An AVI file whose pictures cannot be found or decoded (cut off or damaged).
    Damaged,
}

/// The pictures of a video: H.264 of an MP4 or Matroska file or Motion JPEG of an AVI file.
pub struct VideoStream {
    inner: Inner,
    /// Width and height of the video.
    pub size: (u32, u32),
}

enum Inner {
    Mp4(Box<Mp4Video>),
    Mkv(Box<MkvVideo>),
    Avi(AviVideo),
}

impl VideoStream {
    /// The video of the file in `source`: AVI and Matroska by their heads, MP4 otherwise.
    pub fn open(source: impl Into<Source>) -> Result<VideoStream, VideoError> {
        let source = source.into();
        if is_avi(&source) {
            let avi = AviVideo::open(&source)?;
            return Ok(VideoStream {
                size: avi.size,
                inner: Inner::Avi(avi),
            });
        }
        if is_mkv(&source) {
            let mkv = MkvVideo::open(&source)?;
            return Ok(VideoStream {
                size: mkv.size(),
                inner: Inner::Mkv(Box::new(mkv)),
            });
        }
        let mp4 = Mp4Video::open(source)?;
        Ok(VideoStream {
            size: mp4.size,
            inner: Inner::Mp4(Box::new(mp4)),
        })
    }

    /// Length of the video, when the file says.
    pub fn duration(&self) -> Option<Duration> {
        match &self.inner {
            Inner::Mp4(v) => v.duration(),
            Inner::Mkv(v) => v.duration(),
            Inner::Avi(v) => Some(v.duration()).filter(|d| !d.is_zero()),
        }
    }

    /// Number (from 1) of the picture shown at `at`; the last one for a time behind the end.
    #[cfg(test)]
    pub(crate) fn sample_at(&self, at: Duration) -> u32 {
        match &self.inner {
            Inner::Mp4(v) => v.sample_at(at),
            Inner::Mkv(_) => 0,
            Inner::Avi(v) => u32::try_from(v.picture_at(at) + 1).unwrap_or(u32::MAX),
        }
    }

    /// Goes on at `to`: decoding starts again at the key picture at or before it; the player
    /// skips the pictures before `to`.
    pub fn seek(&mut self, to: Duration) {
        match &mut self.inner {
            Inner::Mp4(v) => v.seek(to),
            Inner::Mkv(v) => v.seek(to),
            Inner::Avi(v) => v.seek(to),
        }
    }

    /// The next picture and when it is shown; `None` at the end.
    pub fn next_picture(&mut self) -> Option<(Duration, Picture)> {
        match &mut self.inner {
            Inner::Mp4(v) => v.next_picture(),
            Inner::Mkv(v) => v.next_picture(),
            Inner::Avi(v) => v.next_picture(),
        }
    }
}

/// The pictures of an H.264 track of an MP4 file.
struct Mp4Video {
    reader: Mp4Reader<BufReader<Reader>>,
    track: u32,
    next: u32,
    count: u32,
    timescale: u32,
    /// What the edit list adds to every time ([`shift`]).
    shift: i64,
    /// Runs of samples of one length (`stts`): how many, and how long each.
    runs: Vec<(u32, u32)>,
    /// The key pictures (`stss`), ascending; `None`: every sample is one.
    keys: Option<Vec<u32>>,
    duration: Duration,
    decoder: H264,
    /// Width and height of the video.
    size: (u32, u32),
}

impl Mp4Video {
    /// The H.264 track of the MP4 file in `source`.
    fn open(source: Source) -> Result<Mp4Video, VideoError> {
        let reader = BufReader::new(source.reader());
        let reader =
            Mp4Reader::read_header(reader, source.len()).map_err(|_| VideoError::NoVideo)?;
        let track = reader
            .tracks()
            .values()
            .find(|t| matches!(t.track_type(), Ok(TrackType::Video)))
            .ok_or(VideoError::NoVideo)?;
        match track.media_type() {
            Ok(MediaType::H264) => {}
            Ok(other) => return Err(VideoError::Codec(other.to_string())),
            Err(_) => return Err(VideoError::Codec("?".into())),
        }
        let mut header = Vec::new();
        for set in [
            track.sequence_parameter_set(),
            track.picture_parameter_set(),
        ] {
            let set = set.map_err(|_| VideoError::Decoder)?;
            header.extend_from_slice(&START);
            header.extend_from_slice(set);
        }
        let length = track
            .trak
            .mdia
            .minf
            .stbl
            .stsd
            .avc1
            .as_ref()
            .map_or(4, |a| usize::from(a.avcc.length_size_minus_one & 3) + 1);
        let (id, count, timescale) = (
            track.track_id(),
            track.sample_count(),
            track.timescale().max(1),
        );
        let size = (u32::from(track.width()), u32::from(track.height()));
        let (runs, keys) = tables(track);
        let duration = track.duration();
        let shift = shift(track, reader.timescale());
        let mut decoder = H264::new(header, length)?;
        told(track, size, &mut decoder.look);
        Ok(Mp4Video {
            reader,
            track: id,
            next: 1,
            count,
            timescale,
            shift,
            runs,
            keys,
            duration,
            decoder,
            size,
        })
    }

    /// Length of the track, when the file says.
    fn duration(&self) -> Option<Duration> {
        (!self.duration.is_zero()).then_some(self.duration)
    }

    /// Number (from 1) of the sample shown at `at`; the last one for a time behind the end.
    fn sample_at(&self, at: Duration) -> u32 {
        let target = (at.as_secs_f64() * f64::from(self.timescale)) as u64;
        let (mut id, mut start) = (1u64, 0u64);
        for &(count, delta) in &self.runs {
            let span = u64::from(count) * u64::from(delta);
            if delta > 0 && target < start + span {
                id += (target - start) / u64::from(delta);
                return (id as u32).min(self.count.max(1));
            }
            id += u64::from(count);
            start += span;
        }
        self.count.max(1)
    }

    /// Goes on at `to`: decoding starts again at the key picture at or before it (a picture
    /// can only be decoded from there); the player skips the pictures before `to`.
    fn seek(&mut self, to: Duration) {
        let wanted = self.sample_at(to);
        let key = match &self.keys {
            None => wanted,
            Some(keys) => {
                let after = keys.partition_point(|&k| k <= wanted);
                after.checked_sub(1).map_or(1, |i| keys[i])
            }
        };
        self.next = key.max(1);
        self.decoder.restart();
    }

    /// The next picture and when it is shown; `None` at the end. Samples the decoder cannot
    /// use yet (it waits for more) are read on.
    fn next_picture(&mut self) -> Option<(Duration, Picture)> {
        while self.next <= self.count {
            let id = self.next;
            self.next += 1;
            let Ok(Some(sample)) = self.reader.read_sample(self.track, id) else {
                continue;
            };
            let shown = sample.start_time as i64 + i64::from(sample.rendering_offset) + self.shift;
            let at = Duration::from_secs_f64(shown.max(0) as f64 / f64::from(self.timescale));
            if let Some(ready) = self.decoder.feed(at, &sample.bytes) {
                return Some(ready);
            }
        }
        self.decoder.end()
    }
}

/// What the track's edit list adds to the times of its pictures, in the track's units: a file
/// with B pictures starts its first picture later and takes that away again here; an empty
/// edit in front lets the track begin later. `movie`: units a second of the whole file.
fn shift(track: &mp4::Mp4Track, movie: u32) -> i64 {
    let list = track.trak.edts.as_ref().and_then(|e| e.elst.as_ref());
    let mut wait = 0;
    for e in list.map_or(&[][..], |l| &l.entries[..]) {
        // -1 in the version's width: an empty edit
        if e.media_time == u64::MAX || e.media_time == u64::from(u32::MAX) {
            let units = u128::from(e.segment_duration) * u128::from(track.timescale());
            wait += i64::try_from(units / u128::from(movie.max(1))).unwrap_or(0);
        } else {
            return wait - i64::try_from(e.media_time).unwrap_or(0);
        }
    }
    wait
}

/// What the head of the track says about how the film is to be shown.
fn told(track: &mp4::Mp4Track, size: (u32, u32), look: &mut Look) {
    let head = &track.trak.tkhd;
    let matrix = &head.matrix;
    look.turn = Turn::of_matrix([matrix.a, matrix.b, matrix.c, matrix.d]);
    // the stream's own words are more exact
    if look.said.point == (1, 1) {
        let shown = (head.width.value(), head.height.value());
        look.shown_as(size, (shown.0.into(), shown.1.into()));
    }
}

/// The track's runs of samples of one length (`stts`) and its key pictures (`stss`).
fn tables(track: &mp4::Mp4Track) -> (Vec<(u32, u32)>, Option<Vec<u32>>) {
    let table = &track.trak.mdia.minf.stbl;
    let runs = table
        .stts
        .entries
        .iter()
        .map(|e| (e.sample_count, e.sample_delta))
        .collect();
    (runs, table.stss.as_ref().map(|s| s.entries.clone()))
}

#[cfg(test)]
#[path = "video_tests.rs"]
pub(crate) mod tests;
