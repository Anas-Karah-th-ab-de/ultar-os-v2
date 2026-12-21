//! The sound of a file, decoded in pure Rust (symphonia; the PCM sound of an AVI file by
//! `avi_sound`) and converted to the sound card's
//! format: 48 kHz, stereo, 16 bit (linear resampling, mono doubled, more channels mixed down).

pub use crate::source::Bytes;
use crate::source::Source;
use crate::RATE;
use std::time::Duration;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{Decoder, DecoderOptions, CODEC_TYPE_NULL, CODEC_TYPE_OPUS};
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::{Time, TimeBase};

/// Why the sound cannot be played.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioError {
    /// No sound track this player can decode (or not a media file).
    Unsupported,
}

/// Longest Opus frame: 120 ms at 48 kHz.
const OPUS_FRAME: usize = 5760;

/// What decodes the track's packets.
enum Codec {
    /// One of symphonia's decoders.
    Symphonia(Box<dyn Decoder>),
    /// Opus (always 48 kHz): the decoder, its channels, and the frames still to drop at the
    /// start (the stream's pre-skip).
    Opus(Box<opus_decoder::OpusDecoder>, usize, usize),
}

/// The decoded sound, chunk by chunk.
pub struct AudioStream {
    inner: Inner,
}

/// Where the sound comes from.
enum Inner {
    /// A file symphonia reads.
    Coded(Coded),
    /// The PCM sound of an AVI file (symphonia reads no AVI).
    Avi(crate::avi_sound::AviSound, Resampler),
}

/// A file symphonia reads, with its decoder.
struct Coded {
    format: Box<dyn FormatReader>,
    decoder: Codec,
    track: u32,
    duration: Option<Duration>,
    time_base: Option<TimeBase>,
    resampler: Resampler,
}

impl AudioStream {
    /// The first sound track of `source` that can be decoded; `mime` helps to find the format.
    /// For an AVI file its 16-bit PCM sound (`AudioError::Unsupported` without one).
    pub fn open(source: impl Into<Source>, mime: &str) -> Result<AudioStream, AudioError> {
        let source = source.into();
        let inner = if crate::avi::is_avi(&source) {
            let avi = crate::avi_sound::AviSound::open(&source).ok_or(AudioError::Unsupported)?;
            Inner::Avi(avi, Resampler::default())
        } else {
            Inner::Coded(Coded::open(source, mime)?)
        };
        Ok(AudioStream { inner })
    }

    /// Length of the sound, when the file says.
    pub fn duration(&self) -> Option<Duration> {
        match &self.inner {
            Inner::Coded(c) => c.duration,
            Inner::Avi(a, _) => Some(a.duration()),
        }
    }

    /// Goes on at `to`; gives the time the next chunk really starts at (a packet's start at or
    /// before `to`). `None`: this file cannot be moved in (the sound then plays on unmoved).
    pub fn seek(&mut self, to: Duration) -> Option<Duration> {
        match &mut self.inner {
            Inner::Coded(c) => c.seek(to),
            Inner::Avi(a, resampler) => {
                *resampler = Resampler::default();
                Some(a.seek(to))
            }
        }
    }

    /// The next chunk in the card's format (interleaved stereo samples); `None` at the end.
    /// A damaged packet is skipped.
    pub fn next_chunk(&mut self) -> Option<Vec<i16>> {
        match &mut self.inner {
            Inner::Coded(c) => c.next_chunk(),
            Inner::Avi(a, resampler) => loop {
                let stereo = a.next_stereo()?;
                let out = resampler.run(&stereo, a.rate());
                if !out.is_empty() {
                    return Some(out);
                }
            },
        }
    }
}

impl Coded {
    fn open(source: Source, mime: &str) -> Result<Coded, AudioError> {
        let reader = Box::new(source.reader());
        let source = MediaSourceStream::new(reader, Default::default());
        let mut hint = Hint::new();
        if !mime.is_empty() {
            hint.mime_type(mime);
        }
        let probed = symphonia::default::get_probe()
            .format(
                &hint,
                source,
                &FormatOptions::default(),
                &MetadataOptions::default(),
            )
            .map_err(|_| AudioError::Unsupported)?;
        let format = probed.format;
        let (track, decoder, params) = format
            .tracks()
            .iter()
            .filter(|t| t.codec_params.codec != CODEC_TYPE_NULL)
            .find_map(|t| Some((t.id, codec_of(&t.codec_params)?, t.codec_params.clone())))
            .ok_or(AudioError::Unsupported)?;
        let duration = params.n_frames.zip(params.time_base).map(|(n, tb)| {
            let t = tb.calc_time(n);
            Duration::from_secs(t.seconds) + Duration::from_secs_f64(t.frac)
        });
        Ok(Coded {
            format,
            decoder,
            track,
            duration,
            time_base: params.time_base,
            resampler: Resampler::default(),
        })
    }

    fn seek(&mut self, to: Duration) -> Option<Duration> {
        let time = Time::new(to.as_secs(), f64::from(to.subsec_nanos()) / 1e9);
        let target = SeekTo::Time {
            time,
            track_id: Some(self.track),
        };
        let seeked = self.format.seek(SeekMode::Accurate, target).ok()?;
        match &mut self.decoder {
            Codec::Symphonia(decoder) => decoder.reset(),
            Codec::Opus(decoder, _, skip) => {
                decoder.reset();
                *skip = 0;
            }
        }
        self.resampler = Resampler::default();
        let at = self.time_base.map(|tb| tb.calc_time(seeked.actual_ts));
        Some(at.map_or(to, |t| {
            Duration::from_secs(t.seconds) + Duration::from_secs_f64(t.frac)
        }))
    }

    fn next_chunk(&mut self) -> Option<Vec<i16>> {
        loop {
            let packet = self.format.next_packet().ok()?;
            if packet.track_id() != self.track {
                continue;
            }
            let out = match &mut self.decoder {
                Codec::Symphonia(decoder) => {
                    let Ok(decoded) = decoder.decode(&packet) else {
                        continue;
                    };
                    let spec = *decoded.spec();
                    let channels = spec.channels.count().max(1);
                    let mut buf = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
                    buf.copy_interleaved_ref(decoded);
                    let stereo = to_stereo(buf.samples(), channels);
                    self.resampler.run(&stereo, spec.rate)
                }
                Codec::Opus(decoder, channels, skip) => {
                    let mut pcm = vec![0i16; OPUS_FRAME * *channels];
                    let Ok(frames) = decoder.decode(&packet.data, &mut pcm, false) else {
                        continue;
                    };
                    let frames = frames.min(OPUS_FRAME);
                    let drop = (*skip).min(frames);
                    *skip -= drop;
                    opus_stereo(&pcm[drop * *channels..frames * *channels], *channels)
                }
            };
            if !out.is_empty() {
                return Some(out);
            }
        }
    }
}

/// The decoder for a track; `None`: none of ours decodes it.
fn codec_of(params: &symphonia::core::codecs::CodecParameters) -> Option<Codec> {
    if params.codec == CODEC_TYPE_OPUS {
        // mono or stereo (channel mapping family 0); more channels are not decoded
        let channels = params.channels.map_or(2, |c| c.count());
        if !(1..=2).contains(&channels) {
            return None;
        }
        let decoder = opus_decoder::OpusDecoder::new(RATE, channels).ok()?;
        let skip = params.delay.unwrap_or(0) as usize;
        return Some(Codec::Opus(Box::new(decoder), channels, skip));
    }
    let codecs = symphonia::default::get_codecs();
    let decoder = codecs.make(params, &DecoderOptions::default()).ok()?;
    Some(Codec::Symphonia(decoder))
}

/// Opus samples (mono or stereo, 48 kHz) as interleaved stereo.
fn opus_stereo(pcm: &[i16], channels: usize) -> Vec<i16> {
    if channels == 2 {
        return pcm.to_vec();
    }
    pcm.iter().flat_map(|&v| [v, v]).collect()
}

/// Interleaved samples of `channels` channels as interleaved stereo.
fn to_stereo(samples: &[f32], channels: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(samples.len() / channels * 2 + 2);
    for frame in samples.chunks_exact(channels) {
        let (l, r) = match frame {
            [m] => (*m, *m),
            [l, r] => (*l, *r),
            [l, r, rest @ ..] => {
                let mix = rest.iter().sum::<f32>() / rest.len() as f32 * 0.5;
                (l + mix, r + mix)
            }
            [] => (0.0, 0.0),
        };
        out.push(l);
        out.push(r);
    }
    out
}

/// Linear resampling of interleaved stereo to [`RATE`], across chunks.
#[derive(Default)]
struct Resampler {
    /// Position of the next output frame in input frames, counted from `last`.
    pos: f64,
    /// The last input frame of the previous chunk.
    last: Option<(f32, f32)>,
}

impl Resampler {
    fn run(&mut self, stereo: &[f32], rate: u32) -> Vec<i16> {
        let frames: Vec<(f32, f32)> = stereo.chunks_exact(2).map(|c| (c[0], c[1])).collect();
        if rate == RATE || rate == 0 {
            self.last = frames.last().copied();
            return frames
                .iter()
                .flat_map(|&(l, r)| [sample(l), sample(r)])
                .collect();
        }
        let step = f64::from(rate) / f64::from(RATE);
        // input frames with the last one of the previous chunk in front (index 0)
        let prev = self
            .last
            .unwrap_or(frames.first().copied().unwrap_or((0.0, 0.0)));
        let at = |i: usize| {
            if i == 0 {
                prev
            } else {
                frames.get(i - 1).copied().unwrap_or(prev)
            }
        };
        let mut out = Vec::with_capacity((frames.len() as f64 / step) as usize * 2 + 4);
        while self.pos < frames.len() as f64 {
            let i = self.pos.floor() as usize;
            let f = (self.pos - i as f64) as f32;
            let (a, b) = (at(i), at(i + 1));
            out.push(sample(a.0 + (b.0 - a.0) * f));
            out.push(sample(a.1 + (b.1 - a.1) * f));
            self.pos += step;
        }
        self.pos -= frames.len() as f64;
        self.last = frames.last().copied().or(self.last);
        out
    }
}

fn sample(v: f32) -> i16 {
    (v.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::fixtures::wav;
    use std::sync::Arc;

    /// The camera's video with the person's yes (OFFEN-PLAN 4.1c): the media app plays its PCM
    /// sound; a silent recording has none, and its pictures are never taken for sound.
    #[test]
    fn the_sound_of_a_camera_video_is_played() {
        use crate::fixtures::camera_avi_sound;
        let avi = camera_avi_sound(6, 16, 16, 600_000, true);
        let mut s = AudioStream::open(Bytes(Arc::new(avi)), "video/x-msvideo").unwrap();
        assert_eq!(s.duration(), Some(Duration::from_millis(200)));
        let mut samples = Vec::new();
        while let Some(chunk) = s.next_chunk() {
            samples.extend(chunk);
        }
        // 9600 mono frames at 48 kHz: as many stereo frames, every one the recorded value
        assert_eq!(samples.len(), 9600 * 2);
        let want = (1000.0f32 / 32768.0 * f32::from(i16::MAX)) as i16;
        assert!(
            samples.iter().all(|&v| v.abs_diff(want) <= 1),
            "{:?}",
            &samples[..4]
        );
        assert_eq!(
            s.seek(Duration::from_millis(50)),
            Some(Duration::from_secs_f64(1600.0 / 48_000.0))
        );
        let silent = camera_avi_sound(6, 16, 16, 600_000, false);
        assert!(AudioStream::open(Bytes(Arc::new(silent)), "video/x-msvideo").is_err());
    }

    #[test]
    fn a_wav_file_becomes_48k_stereo() {
        let mut s = AudioStream::open(Bytes(Arc::new(wav(16_000, 0.5))), "audio/wav").unwrap();
        let d = s.duration().unwrap();
        assert!(
            d >= Duration::from_millis(490) && d <= Duration::from_millis(510),
            "{d:?}"
        );
        let mut samples = 0;
        while let Some(chunk) = s.next_chunk() {
            assert_eq!(chunk.len() % 2, 0);
            samples += chunk.len();
        }
        // half a second at 48 kHz, two channels (within one frame of rounding)
        assert!((47_990..=48_010).contains(&samples), "{samples}");
    }

    #[test]
    fn the_sound_goes_on_where_it_is_moved_to() {
        let mut s = AudioStream::open(Bytes(Arc::new(wav(48_000, 1.0))), "audio/wav").unwrap();
        let at = s.seek(Duration::from_millis(750)).unwrap();
        assert!(
            at <= Duration::from_millis(750) && at >= Duration::from_millis(600),
            "{at:?}"
        );
        let mut samples = 0;
        while let Some(chunk) = s.next_chunk() {
            samples += chunk.len();
        }
        let rest = (Duration::from_secs(1) - at).as_secs_f64() * 96_000.0;
        assert!((samples as f64 - rest).abs() < 200.0, "{samples} {rest}");
    }

    #[test]
    fn an_ogg_opus_file_is_decoded() {
        let file = crate::fixtures::opus_silence(50);
        let mut s = AudioStream::open(Bytes(Arc::new(file)), "audio/ogg").unwrap();
        let mut samples = 0;
        while let Some(chunk) = s.next_chunk() {
            assert!(chunk.iter().all(|v| v.abs() < 64), "silence");
            samples += chunk.len();
        }
        // 50 frames of 20 ms, stereo, less the pre-skip of 312 frames
        assert_eq!(samples, (50 * 960 - 312) * 2);
    }

    #[test]
    fn not_a_media_file() {
        let r = AudioStream::open(Bytes(Arc::new(b"<html>".to_vec())), "text/html");
        assert_eq!(r.err(), Some(AudioError::Unsupported));
    }

    #[test]
    fn channels_become_stereo() {
        assert_eq!(to_stereo(&[0.5], 1), [0.5, 0.5]);
        assert_eq!(to_stereo(&[0.1, 0.2, 0.4, 0.4], 4).len(), 2);
    }
}
