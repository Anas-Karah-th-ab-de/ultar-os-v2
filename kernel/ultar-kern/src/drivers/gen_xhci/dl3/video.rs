//! The picture of a DL-3x00 connector: its sealed stream is opened once after the key exchange,
//! a mode set is bracketed by sink markers, the decoder gets its configuration, and frames follow
//! on the same pipe as the control messages – first a black one, then pictures.

use super::super::Hc;
use super::control::Channel;
use super::head::{announce, stream_id, Video};
use super::Link;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use ultar_dl3::ella::{self, Timing};
use ultar_dl3::seal;

/// The picture stream of one connector.
pub(in super::super) struct Stream {
    video: Video,
    /// Block number of the next sealed record of the stream.
    seq: u32,
    /// Number of the next frame since the mode set.
    frame: u32,
}

impl Stream {
    pub(super) fn new(video: Video) -> Self {
        Self { video, seq: 0, frame: 0 }
    }

    /// Seal `content` as the next record of the stream.
    fn sealed(&mut self, connector: u8, aux: u16, content: &[u8]) -> Vec<u8> {
        let f = seal::seal_stream(&self.video.key, &self.video.nonce, stream_id(connector), aux, self.seq, content);
        self.seq += seal::blocks(content.len());
        f
    }
}

fn token<const N: usize>() -> [u8; N] {
    super::ake::random()
}

fn status(hc: &mut Hc, link: &mut Link, ch: &mut Channel) -> Result<(), String> {
    ch.say(hc, link, 0x14, 0x0c, &[]).map(|_| ())
}

fn marker(hc: &mut Hc, link: &mut Link, ch: &mut Channel, connector: u8, sub: u16, state: u8) -> Result<(), String> {
    ch.say(hc, link, 0x16, sub, &[connector, state]).map(|_| ())
}

/// After the screens are known: greet again, engage the sinks, and open every connector's sealed
/// stream (block 0 of its own counter) with the plane announced behind it.
pub(super) fn open_streams(hc: &mut Hc, link: &mut Link, ch: &mut Channel, streams: &mut [Option<Stream>]) -> Result<(), String> {
    ch.say(hc, link, 0x14, 0, &[])?;
    for connector in 0..streams.len() as u8 {
        ch.say(hc, link, 0x16, 0x23, &[connector, connector])?;
    }
    for (i, stream) in streams.iter_mut().enumerate() {
        let connector = i as u8;
        for _ in 0..if i == 0 { 2 } else { 3 } {
            status(hc, link, ch)?;
        }
        let Some(stream) = stream else { continue };
        let open = stream.sealed(connector, 0x000a, &ella::stream_open(&token()));
        link.send(hc, &open)?;
        announce(hc, link, u16::from(connector), 0)?;
        ch.drain(hc, link, 10);
    }
    for _ in 0..3 {
        status(hc, link, ch)?;
    }
    for connector in 0..streams.len() as u8 {
        ch.say(hc, link, 0x15, 0x53, &[1 << connector])?;
    }
    Ok(())
}

/// A test picture: eight colour bars, a grey ramp below them, a white frame around all.
fn bars(width: usize, height: usize) -> impl FnMut(usize, usize) -> (u8, u8, u8) {
    const BARS: [(u8, u8, u8); 8] = [(255, 255, 255), (255, 255, 0), (0, 255, 255), (0, 255, 0), (255, 0, 255), (255, 0, 0), (0, 0, 255), (0, 0, 0)];
    move |x, y| {
        if y >= height {
            (0, 0, 0)
        } else if x < 4 || y < 4 || x + 4 >= width || y + 4 >= height {
            (255, 255, 255)
        } else if y * 4 >= height * 3 {
            let v = (x * 255 / width) as u8;
            (v, v, v)
        } else {
            BARS[(x * 8 / width).min(7)]
        }
    }
}

/// Wait until `ms` after `anchor` (the vendor's driver spaces the messages around a mode set).
fn until(anchor: u64, ms: u64) {
    while crate::arch::uptime_ms() < anchor + ms {
        crate::arch::sleep_us(500);
    }
}

/// The messages after the mode set, at the vendor's spacing: sink markers, the ring of buffers
/// and the decoder configuration in between, status queries until the sink is up.
fn bracket(hc: &mut Hc, link: &mut Link, ch: &mut Channel, connector: u8, stream: &mut Stream, header: &[u8; 26], anchor: u64) -> Result<(), String> {
    status(hc, link, ch)?;
    for (at, sub, state) in [(5, 0x2f, 1), (9, 0x2e, 3), (12, 0x2f, 1), (14, 0x2e, 0)] {
        until(anchor, at);
        marker(hc, link, ch, connector, sub, state)?;
    }
    link.send(hc, &ella::ring(connector))?;
    let config = ella::decoder_config(header).ok_or("no decoder configuration")?;
    let sealed = stream.sealed(connector, 0, &config);
    link.send(hc, &sealed)?;
    until(anchor, 20);
    marker(hc, link, ch, connector, 0x2f, 1)?;
    status(hc, link, ch)?;
    until(anchor, 26);
    marker(hc, link, ch, connector, 0x2e, 0)?;
    for at in [89, 95, 110] {
        until(anchor, at);
        status(hc, link, ch)?;
    }
    Ok(())
}

/// Set 1920×1080 at 60 Hz on `connector` and show the test picture.
pub(super) fn light(hc: &mut Hc, link: &mut Link, ch: &mut Channel, connector: u8, stream: &mut Stream) -> Result<String, String> {
    let mode = Timing::FULL_HD;
    let (w, h) = ella::padded(usize::from(mode.hactive), usize::from(mode.vactive));
    let header = ella::mode_header(w, h);
    // encode before the mode set: the dock expects the first frame right behind it
    let started = crate::arch::uptime_ms();
    let black = ella::black_frame(w, h, connector).ok_or("no black frame")?;
    let picture = ella::frame(w, h, connector, bars(usize::from(mode.hactive), usize::from(mode.vactive))).ok_or("no picture")?;
    let encoded = crate::arch::uptime_ms() - started;
    let patient = ch.wait;
    ch.wait = 2;
    ch.verbose = true;
    let result = (|| -> Result<(), String> {
        marker(hc, link, ch, connector, 0x2f, 1)?;
        status(hc, link, ch)?;
        let anchor = crate::arch::uptime_ms();
        ch.send(hc, link, &mut ella::set_mode(connector, &mode, &token()))?;
        stream.frame = 0;
        bracket(hc, link, ch, connector, stream, &header, anchor)?;
        for n in 0..6u32 {
            let mut wire = Vec::new();
            if n == 2 {
                wire.extend_from_slice(&stream.sealed(connector, 0x0006, &ella::report(&header, &token())));
            }
            wire.extend_from_slice(if n == 0 { &black } else { &picture });
            wire.extend_from_slice(&ella::frame_close(connector, n));
            link.send(hc, &wire).map_err(|e| format!("frame {n}: {e}"))?;
            stream.frame = n + 1;
            ch.drain(hc, link, 2);
            crate::arch::sleep_us(16_000);
        }
        Ok(())
    })();
    ch.wait = patient;
    let said = ch.drain(hc, link, 30);
    ch.verbose = false;
    for a in said.iter().take(4) {
        crate::kprintln!("[dl3] connector {connector}: the dock says {:#x}/{:#x} ({} bytes)", a.id, a.sub, a.body.len());
    }
    result?;
    Ok(format!("{}x{} at {} Hz set, {} frames sent (black {} bytes, picture {} bytes, encoded in {encoded} ms)", mode.hactive, mode.vactive, mode.refresh_hz, stream.frame, black.len(), picture.len()))
}
