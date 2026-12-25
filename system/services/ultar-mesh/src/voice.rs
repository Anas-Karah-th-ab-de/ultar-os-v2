//! The voice of a call on the wire. Two devices that both have it send an Opus packet per
//! 20 ms (mono, 48 kHz, about 32 kbit/s; silence costs next to nothing); a device without it
//! gets plain PCM ([`crate::audio_link`], 768 kbit/s). The two agree per call: the offer
//! names the codecs of its device, the answer the one both use.
//!
//! The coder is `kodecs-opus`, a port of libopus 1.6.1 without unsafe code. The channel keeps
//! the order; a packet that is missing was left out by its sender (a busy link), and the
//! decoder fills its place, so the voice behind it still fits.

use crate::audio_link::{FRAME_BYTES, FRAME_SAMPLES, RATE};
use kodecs_opus::{Application, Decoder, Encoder, Mapping, Signal};

/// The word for Opus in the frames of a call.
pub const OPUS: &str = "opus";
/// Bits per second of the voice (on average: the rate follows the sound).
pub const BITRATE: u32 = 32_000;
/// Longest packet that is taken from another device.
pub const MAX_PACKET: usize = 600;
/// Most missing packets in a row whose place is filled; after a longer gap the decoder
/// starts afresh.
const MAX_GAP: u64 = 5;

/// Both directions of the voice of one call.
pub struct Codec {
    encoder: Encoder,
    decoder: Decoder,
    /// The packet expected next.
    next: Option<u64>,
}

impl std::fmt::Debug for Codec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Codec").field("next", &self.next).finish()
    }
}

impl Codec {
    /// A fresh one (`None`: the coder refused its settings, which are fixed here).
    pub fn new() -> Option<Codec> {
        let mut encoder = Encoder::new(RATE, 1, Application::Voip).ok()?;
        encoder.set_bitrate(BITRATE).ok()?;
        encoder.set_signal(Signal::Voice).ok()?;
        encoder.set_dtx(true).ok()?;
        let mono = Mapping::family0(1).ok()?;
        Some(Codec {
            encoder,
            decoder: Decoder::new(RATE, &mono).ok()?,
            next: None,
        })
    }

    /// The packet of one PCM frame; `None` when the bytes are no frame.
    pub fn pack(&mut self, pcm: &[u8]) -> Option<Vec<u8>> {
        let samples = crate::audio_link::decode_frame(pcm)?;
        let mut packet = vec![0u8; MAX_PACKET];
        let n = self.encoder.encode(&samples, &mut packet).ok()?;
        packet.truncate(n);
        Some(packet)
    }

    /// Packet `seq` arrived: the PCM frames to hear, with their numbers – the place of missing
    /// packets filled first. Nothing for one that is late or broken.
    pub fn unpack(&mut self, seq: u64, packet: &[u8]) -> Vec<(u64, Vec<u8>)> {
        let next = self.next.unwrap_or(seq);
        let Some(after) = seq.checked_add(1).filter(|_| seq >= next) else {
            return Vec::new();
        };
        if packet.is_empty() || packet.len() > MAX_PACKET {
            return Vec::new();
        }
        let missing = seq - next;
        let mut heard = Vec::new();
        if missing > MAX_GAP {
            let _ = self.decoder.reset();
        } else {
            for lost in next..seq {
                heard.extend(self.decode(&[]).map(|pcm| (lost, pcm)));
            }
        }
        self.next = Some(after);
        heard.extend(self.decode(packet).map(|pcm| (seq, pcm)));
        heard
    }

    /// One frame of PCM (no packet: what was missing); `None` for a broken packet or one of
    /// another length.
    fn decode(&mut self, packet: &[u8]) -> Option<Vec<u8>> {
        let mut pcm = [0i16; FRAME_SAMPLES];
        let n = self.decoder.decode(packet, &mut pcm).ok()?;
        if n != FRAME_SAMPLES {
            return None;
        }
        let bytes = crate::audio_link::encode_frame(&pcm);
        (bytes.len() == FRAME_BYTES).then_some(bytes)
    }
}
