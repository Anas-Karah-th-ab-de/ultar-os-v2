//! Small media files made in memory, for the tests here and of the crates on top (feature
//! `fixtures`).

pub use ultar_subpictures::fixtures as subtitles;

use mp4::{AvcConfig, MediaConfig, Mp4Config, Mp4Sample, Mp4Writer, TrackConfig, TrackType};
use openh264::encoder::Encoder;
use openh264::formats::{RgbSliceU8, YUVBuffer};
use std::io::Cursor;

/// A WAV file of `seconds` of a 440 Hz tone at `rate`, mono.
pub fn wav(rate: u32, seconds: f32) -> Vec<u8> {
    let n = (rate as f32 * seconds) as u32;
    let mut out = Vec::new();
    let data = n * 2;
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for i in 0..n {
        let v = (i as f32 / rate as f32 * 440.0 * std::f32::consts::TAU).sin() * 8000.0;
        out.extend_from_slice(&(v as i16).to_le_bytes());
    }
    out
}

/// NAL units of an Annex B stream.
fn nal_units(stream: &[u8]) -> Vec<&[u8]> {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 3 <= stream.len() {
        if stream[i..i + 3] == [0, 0, 1] {
            starts.push(i + 3);
            i += 3;
        } else {
            i += 1;
        }
    }
    starts
        .iter()
        .enumerate()
        .map(|(n, &s)| {
            let end = starts.get(n + 1).map_or(stream.len(), |&e| e - 3);
            let mut unit = &stream[s..end];
            while unit.last() == Some(&0) {
                unit = &unit[..unit.len() - 1];
            }
            unit
        })
        .collect()
}

type Fallible<T> = Result<T, Box<dyn std::error::Error>>;

/// The two parameter sets of a stream and its pictures as MP4 samples.
struct Encoded {
    sps: Vec<u8>,
    pps: Vec<u8>,
    samples: Vec<Vec<u8>>,
}

/// The pictures as MP4 samples (length-prefixed NAL units), with the two parameter sets.
fn encode(frames: u32, w: usize, h: usize) -> Fallible<Encoded> {
    let mut encoder = Encoder::new()?;
    let (mut sps, mut pps, mut samples) = (Vec::new(), Vec::new(), Vec::new());
    for f in 0..frames {
        let shade = (f * 255 / frames.max(1)) as u8;
        let rgb: Vec<u8> = (0..w * h).flat_map(|_| [255 - shade, 0, shade]).collect();
        let yuv = YUVBuffer::from_rgb_source(RgbSliceU8::new(&rgb, (w, h)));
        let stream = encoder.encode(&yuv)?.to_vec();
        let mut sample = Vec::new();
        for unit in nal_units(&stream) {
            match unit.first().map(|b| b & 0x1F) {
                Some(7) => sps = unit.to_vec(),
                Some(8) => pps = unit.to_vec(),
                Some(_) => {
                    sample.extend_from_slice(&(unit.len() as u32).to_be_bytes());
                    sample.extend_from_slice(unit);
                }
                None => {}
            }
        }
        samples.push(sample);
    }
    Ok(Encoded { sps, pps, samples })
}

fn write(frames: u32, text: &[(u64, u32, &str)]) -> Fallible<Vec<u8>> {
    let (w, h) = (64usize, 48usize);
    let Encoded { sps, pps, samples } = encode(frames, w, h)?;
    let config = Mp4Config {
        major_brand: str::parse("isom")?,
        minor_version: 512,
        compatible_brands: vec![str::parse("isom")?, str::parse("avc1")?],
        timescale: 1000,
    };
    let mut writer = Mp4Writer::write_start(Cursor::new(Vec::new()), &config)?;
    writer.add_track(&TrackConfig {
        track_type: TrackType::Video,
        timescale: 25,
        language: "und".into(),
        media_conf: MediaConfig::AvcConfig(AvcConfig {
            width: w as u16,
            height: h as u16,
            seq_param_set: sps,
            pic_param_set: pps,
        }),
    })?;
    for (i, s) in samples.into_iter().enumerate() {
        let sample = Mp4Sample {
            start_time: i as u64,
            duration: 1,
            rendering_offset: 0,
            is_sync: i == 0,
            bytes: s.into(),
        };
        writer.write_sample(1, &sample)?;
    }
    if !text.is_empty() {
        writer.add_track(&TrackConfig {
            track_type: TrackType::Subtitle,
            timescale: 1000,
            language: "ara".into(),
            media_conf: MediaConfig::TtxtConfig(mp4::TtxtConfig {}),
        })?;
        for (start, duration, line) in text {
            let mut bytes = (line.len() as u16).to_be_bytes().to_vec();
            bytes.extend_from_slice(line.as_bytes());
            let sample = Mp4Sample {
                start_time: *start,
                duration: *duration,
                rendering_offset: 0,
                is_sync: true,
                bytes: bytes.into(),
            };
            writer.write_sample(2, &sample)?;
        }
    }
    writer.write_end()?;
    Ok(writer.into_writer().into_inner())
}

/// An MP4 file with `frames` red-to-blue pictures of 64×48 at 25 per second (only the first
/// one is a key picture). Empty when the encoder fails: the test using it then fails on it.
pub fn mp4_file(frames: u32) -> Vec<u8> {
    write(frames, &[]).unwrap_or_default()
}

/// The same with a timed text track (`tx3g`, language `ara`) of `text`: start and length in
/// milliseconds, and the line. The samples follow each other (the writer takes their times from
/// the lengths): a gap is an empty line.
pub fn mp4_file_with_text(frames: u32, text: &[(u64, u32, &str)]) -> Vec<u8> {
    write(frames, text).unwrap_or_default()
}

/// One Ogg page: `kind` 2 starts the stream, 4 ends it; every packet is shorter than 255 bytes.
fn ogg_page(kind: u8, granule: u64, sequence: u32, packets: &[&[u8]]) -> Vec<u8> {
    let mut page = b"OggS\0".to_vec();
    page.push(kind);
    page.extend_from_slice(&granule.to_le_bytes());
    page.extend_from_slice(&0x5545_u32.to_le_bytes());
    page.extend_from_slice(&sequence.to_le_bytes());
    page.extend_from_slice(&[0; 4]);
    page.push(packets.len() as u8);
    page.extend(packets.iter().map(|p| p.len() as u8));
    for packet in packets {
        page.extend_from_slice(packet);
    }
    let mut crc = 0u32;
    for &byte in &page {
        crc ^= u32::from(byte) << 24;
        for _ in 0..8 {
            crc = if crc & 0x8000_0000 != 0 {
                (crc << 1) ^ 0x04C1_1DB7
            } else {
                crc << 1
            };
        }
    }
    page[22..26].copy_from_slice(&crc.to_le_bytes());
    page
}

/// An Ogg Opus file of `frames` silent mono frames of 20 ms (pre-skip 312).
pub fn opus_silence(frames: u32) -> Vec<u8> {
    let mut head = b"OpusHead\x01\x01".to_vec();
    head.extend_from_slice(&312u16.to_le_bytes());
    head.extend_from_slice(&48_000u32.to_le_bytes());
    head.extend_from_slice(&[0, 0, 0]);
    let mut tags = b"OpusTags".to_vec();
    tags.extend_from_slice(&5u32.to_le_bytes());
    tags.extend_from_slice(b"ultar");
    tags.extend_from_slice(&0u32.to_le_bytes());
    let mut out = ogg_page(2, 0, 0, &[&head]);
    out.extend(ogg_page(0, 0, 1, &[&tags]));
    // the frame every Opus decoder knows as silence: CELT, full band, 20 ms, mono
    let silence: &[u8] = &[0xF8, 0xFF, 0xFE];
    for i in 0..frames {
        let kind = if i + 1 == frames { 4 } else { 0 };
        out.extend(ogg_page(kind, u64::from(i + 1) * 960, i + 2, &[silence]));
    }
    out
}

/// The colour of picture `f` of `frames`: from red to blue.
pub fn shade(f: u32, frames: u32) -> [u8; 3] {
    let blue = (f * 255 / frames.max(1)) as u8;
    [255 - blue, 0, blue]
}

/// A video as the camera app records it – written by the camera's own recorder
/// (`ultar_mjpeg::avi::Recorder`): `frames` JPEG pictures of `w`×`h`, from red to blue
/// ([`shade`]), taken in `micros` microseconds in all. Empty when writing fails: the test using
/// it then fails on it.
pub fn camera_avi(frames: u32, w: u16, h: u16, micros: u64) -> Vec<u8> {
    camera_avi_sound(frames, w, h, micros, false)
}

/// [`camera_avi`], with `sound` a mono 48 kHz sound stream between the pictures (the camera
/// with the person's yes for the microphone, OFFEN-PLAN 4.1c).
pub fn camera_avi_sound(frames: u32, w: u16, h: u16, micros: u64, sound: bool) -> Vec<u8> {
    let write = || -> Fallible<Vec<u8>> {
        let size = usize::from(w) * usize::from(h);
        let out = Cursor::new(Vec::new());
        let mut rec = if sound {
            let mono = ultar_mjpeg::avi::Sound {
                rate: 48_000,
                channels: 1,
            };
            ultar_mjpeg::avi::Recorder::with_sound(out, w.into(), h.into(), mono)?
        } else {
            ultar_mjpeg::avi::Recorder::new(out, w.into(), h.into())?
        };
        for f in 0..frames {
            let rgb: Vec<u8> = (0..size).flat_map(|_| shade(f, frames)).collect();
            let mut jpeg = Vec::new();
            jpeg_encoder::Encoder::new(&mut jpeg, 90).encode(
                &rgb,
                w,
                h,
                jpeg_encoder::ColorType::Rgb,
            )?;
            rec.frame(&jpeg)?;
            if sound {
                rec.sound(&[1000; 1600])?;
            }
        }
        Ok(rec.finish(micros)?.into_inner())
    };
    write().unwrap_or_default()
}

/// A Matroska file (`ffmpeg`): 50 pictures of 64×48 in H.264 with B pictures at 25 a second, an
/// Arabic text track (200–900 ms, 1000–1500 ms) and an English one (500–1200 ms).
pub fn mkv_file() -> Vec<u8> {
    include_bytes!("testdata/bframes.mkv").to_vec()
}

/// The same pictures with a German track of Blu-ray subtitles and an Arabic one of DVD subtitles,
/// both a framed box at 0.2–0.9 s and a small one from 1.1 s on.
pub fn mkv_file_with_pictures() -> Vec<u8> {
    include_bytes!("testdata/pictures.mkv").to_vec()
}

/// Two seconds of red, 64×48 points that are shown 16:9 as on a DVD (`ffmpeg`, x264): an MP4 file
/// whose stream says so, and a Matroska file that says it itself over a stream of square points.
pub fn wide_files() -> [(&'static str, Vec<u8>); 2] {
    [
        ("wide.mp4", include_bytes!("testdata/wide.mp4").to_vec()),
        ("wide.mkv", include_bytes!("testdata/wide.mkv").to_vec()),
    ]
}

/// Two pictures of the four [`SQUARES`], two above and two below (`ffmpeg` from RGB, x264). Three
/// films say how their colours were made into numbers; two do not: a small one, and one as large
/// as new films are.
pub fn coloured_files() -> [(&'static str, Vec<u8>); 5] {
    [
        (
            "colours.mp4",
            include_bytes!("testdata/colours.mp4").to_vec(),
        ),
        (
            "colours-709.mp4",
            include_bytes!("testdata/colours-709.mp4").to_vec(),
        ),
        (
            "colours-full.mp4",
            include_bytes!("testdata/colours-full.mp4").to_vec(),
        ),
        (
            "colours-2020.mp4",
            include_bytes!("testdata/colours-2020.mp4").to_vec(),
        ),
        (
            "colours-hd.mp4",
            include_bytes!("testdata/colours-hd.mp4").to_vec(),
        ),
    ]
}

/// The colours of the four squares (red, green, blue).
pub const SQUARES: [[u8; 3]; 4] = [[200, 60, 40], [40, 180, 90], [50, 70, 210], [230, 210, 60]];

/// `colours.mp4` as a phone held upright records it (`ffmpeg -display_rotation -90`): the file
/// says that its pictures are to be turned once with the clock. As MP4 and as Matroska file.
pub fn turned_files() -> [(&'static str, Vec<u8>); 2] {
    [
        ("turned.mp4", include_bytes!("testdata/turned.mp4").to_vec()),
        ("turned.mkv", include_bytes!("testdata/turned.mkv").to_vec()),
    ]
}
