//! Subtitles inside a video file: the timed text track of an MP4 file (`tx3g`, MPEG-4 part 17,
//! what most tools write for subtitles in `.mp4`/`.m4v`/`.mov`). The file is hostile input: the
//! number of lines, the size of each sample and the bytes read in all are bounded, a sample
//! that claims more is never read, and a fragmented track is left alone.
//!
//! What a line looks like (markup, length) is the player's business; here it is only the text
//! and its time.

use crate::source::Source;
use mp4::{Mp4Reader, TrackType};
use std::io::BufReader;
use std::time::Duration;

/// Most lines taken from a track.
pub const MAX_LINES: usize = 20_000;
/// Largest sample read (a line of timed text is a few hundred bytes).
pub const MAX_SAMPLE: u32 = 16 * 1024;
/// Most bytes of samples read from one file.
pub const MAX_BYTES: u64 = 4 << 20;

/// One line of a text track and when it is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// From this time …
    pub from: Duration,
    /// … until this one.
    pub to: Duration,
    /// The text as the file has it (line breaks kept).
    pub text: String,
}

/// A text track of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    /// The language the file names (ISO 639-2, `und` when it names none).
    pub language: String,
    /// Its lines, in the order of their start; empty samples (the gaps between lines) left out.
    pub lines: Vec<Line>,
}

/// The text of one `tx3g` sample: a 16-bit length, then the text (UTF-8, or UTF-16 after its
/// byte order mark); style boxes behind the text are ignored.
fn sample_text(bytes: &[u8]) -> Option<String> {
    let len = usize::from(u16::from_be_bytes([*bytes.first()?, *bytes.get(1)?]));
    let text = bytes.get(2..2 + len)?;
    let text = match text {
        [0xFE, 0xFF, rest @ ..] => {
            let units: Vec<u16> = rest
                .chunks_exact(2)
                .map(|p| u16::from_be_bytes([p[0], p[1]]))
                .collect();
            String::from_utf16_lossy(&units)
        }
        _ => String::from_utf8_lossy(text).into_owned(),
    };
    (!text.trim().is_empty()).then_some(text)
}

/// The text tracks of the MP4 file in `source`, in the order of their track numbers. Not an
/// MP4 file, or none: empty.
pub fn mp4_tracks(source: &Source) -> Vec<Track> {
    let reader = BufReader::new(source.reader());
    let Ok(mut reader) = Mp4Reader::read_header(reader, source.len()) else {
        return Vec::new();
    };
    let mut ids: Vec<u32> = reader
        .tracks()
        .iter()
        .filter(|(_, t)| matches!(t.track_type(), Ok(TrackType::Subtitle)))
        .filter(|(_, t)| t.trafs.is_empty() && t.trak.mdia.minf.stbl.stsd.tx3g.is_some())
        .map(|(id, _)| *id)
        .collect();
    ids.sort_unstable();
    let mut budget = MAX_BYTES;
    ids.into_iter()
        .filter_map(|id| track(&mut reader, id, &mut budget))
        .collect()
}

/// The lines of the text track `id`, read while `budget` lasts.
fn track<R: std::io::Read + std::io::Seek>(
    reader: &mut Mp4Reader<R>,
    id: u32,
    budget: &mut u64,
) -> Option<Track> {
    let track = reader.tracks().get(&id)?;
    let language = track.language().to_owned();
    let timescale = u64::from(track.timescale().max(1));
    let count = track.sample_count();
    let stsz = &track.trak.mdia.minf.stbl.stsz;
    // the sizes the file claims, looked at before a sample is read
    let sizes: Vec<u32> = (1..=count)
        .map(|n| match stsz.sample_size {
            0 => stsz
                .sample_sizes
                .get(n as usize - 1)
                .copied()
                .unwrap_or(u32::MAX),
            same => same,
        })
        .collect();
    let at = |t: u64| Duration::from_millis(t.saturating_mul(1000) / timescale);
    let mut lines = Vec::new();
    for (n, size) in (1..=count).zip(sizes) {
        if lines.len() >= MAX_LINES || u64::from(size) > *budget {
            break;
        }
        if size > MAX_SAMPLE {
            continue;
        }
        *budget -= u64::from(size);
        let Ok(Some(sample)) = reader.read_sample(id, n) else {
            continue;
        };
        let Some(text) = sample_text(&sample.bytes) else {
            continue;
        };
        let end = sample.start_time.saturating_add(u64::from(sample.duration));
        let (from, to) = (at(sample.start_time), at(end));
        if from < to {
            lines.push(Line { from, to, text });
        }
    }
    lines.sort_by_key(|l| l.from);
    (!lines.is_empty()).then_some(Track { language, lines })
}

#[cfg(test)]
mod tests {
    use super::*;
    use mp4::{MediaConfig, Mp4Config, Mp4Sample, Mp4Writer, TrackConfig, TtxtConfig};
    use std::io::Cursor;

    fn tx3g(text: &[u8]) -> Vec<u8> {
        let mut out = (text.len() as u16).to_be_bytes().to_vec();
        out.extend_from_slice(text);
        out
    }

    /// An MP4 file with one timed text track (timescale 1000) of `samples`.
    fn file(samples: &[(u64, u32, Vec<u8>)]) -> Vec<u8> {
        let config = Mp4Config {
            major_brand: str::parse("isom").unwrap(),
            minor_version: 512,
            compatible_brands: vec![str::parse("isom").unwrap()],
            timescale: 1000,
        };
        let mut writer = Mp4Writer::write_start(Cursor::new(Vec::new()), &config).unwrap();
        writer
            .add_track(&TrackConfig {
                track_type: TrackType::Subtitle,
                timescale: 1000,
                language: "ara".into(),
                media_conf: MediaConfig::TtxtConfig(TtxtConfig {}),
            })
            .unwrap();
        for (start, duration, bytes) in samples {
            let sample = Mp4Sample {
                start_time: *start,
                duration: *duration,
                rendering_offset: 0,
                is_sync: true,
                bytes: bytes.clone().into(),
            };
            writer.write_sample(1, &sample).unwrap();
        }
        writer.write_end().unwrap();
        writer.into_writer().into_inner()
    }

    #[test]
    fn the_text_track_of_an_mp4_file_becomes_lines_in_time() {
        let utf16: Vec<u8> = [0xFE, 0xFF]
            .into_iter()
            .chain("Hi".encode_utf16().flat_map(u16::to_be_bytes))
            .collect();
        let data = file(&[
            (0, 1000, tx3g("مرحبا\nبكم".as_bytes())),
            // an empty sample: the gap between two lines
            (1000, 500, tx3g(b"")),
            (1500, 1500, tx3g(&utf16)),
        ]);
        let tracks = mp4_tracks(&Source::from(bytes_of(data)));
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].language, "ara");
        let seen: Vec<_> = tracks[0]
            .lines
            .iter()
            .map(|l| (l.from.as_millis(), l.to.as_millis(), l.text.as_str()))
            .collect();
        assert_eq!(seen, [(0, 1000, "مرحبا\nبكم"), (1500, 3000, "Hi")]);
    }

    #[test]
    fn files_without_a_text_track_and_hostile_samples_give_nothing() {
        assert!(mp4_tracks(&Source::from(bytes_of(b"not an mp4".to_vec()))).is_empty());
        assert!(mp4_tracks(&Source::from(bytes_of(crate::fixtures::mp4_file(3)))).is_empty());
        // a sample that claims more text than it holds, and one far too large
        let big = tx3g(&vec![b'x'; MAX_SAMPLE as usize]);
        let data = file(&[
            (0, 100, vec![0xFF, 0xFF, b'a']),
            (100, 100, big),
            (200, 100, tx3g(b"ok")),
        ]);
        let tracks = mp4_tracks(&Source::from(bytes_of(data)));
        let texts: Vec<_> = tracks[0].lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(texts, ["ok"]);
        assert_eq!(sample_text(&[]), None);
        assert_eq!(sample_text(&[0]), None);
    }

    fn bytes_of(data: Vec<u8>) -> crate::source::Bytes {
        crate::source::Bytes(std::sync::Arc::new(data))
    }
}
