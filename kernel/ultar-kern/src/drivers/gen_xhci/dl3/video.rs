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
    /// The stream report that follows a mode set is still to be sent.
    report_due: bool,
}

impl Stream {
    pub(super) fn new(video: Video) -> Self {
        Self {
            video,
            seq: 0,
            frame: 0,
            report_due: false,
        }
    }

    /// Seal `content` as the next record of the stream.
    fn sealed(&mut self, connector: u8, aux: u16, content: &[u8]) -> Vec<u8> {
        let f = seal::seal_stream(
            &self.video.key,
            &self.video.nonce,
            stream_id(connector),
            aux,
            self.seq,
            content,
        );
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

fn marker(
    hc: &mut Hc,
    link: &mut Link,
    ch: &mut Channel,
    connector: u8,
    sub: u16,
    state: u8,
) -> Result<(), String> {
    ch.say(hc, link, 0x16, sub, &[connector, state]).map(|_| ())
}

/// After the screens are known: greet again, engage the sinks, and open every connector's sealed
/// stream (block 0 of its own counter) with the plane announced behind it.
pub(super) fn open_streams(
    hc: &mut Hc,
    link: &mut Link,
    ch: &mut Channel,
    streams: &mut [Option<Stream>],
) -> Result<(), String> {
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
    const BARS: [(u8, u8, u8); 8] = [
        (255, 255, 255),
        (255, 255, 0),
        (0, 255, 255),
        (0, 255, 0),
        (255, 0, 255),
        (255, 0, 0),
        (0, 0, 255),
        (0, 0, 0),
    ];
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

/// One step of bringing both connectors of a chip up.
#[derive(Clone, Copy)]
enum Step {
    /// The mode of a connector.
    SetMode(u8),
    /// A sink marker: connector, sub (0x2e/0x2f), state.
    Marker(u8, u16, u8),
    /// A status query.
    Poll,
    /// The ring of buffers that starts a connector's stream.
    Ring(u8),
    /// The sealed decoder configuration behind it.
    Config(u8),
    /// The connector's first frame (black).
    Carrier(u8),
    /// That many further frames on the connector before the next control record.
    Frames(u8, u32),
}

/// How the vendor's driver brings both connectors of a DL-3x00 chip up, record for record (after
/// the Vino driver's table). One transaction configures both before any picture: the mode sets
/// are adjacent, the second sink is held down until the first one streams. A connector without a
/// screen is configured all the same – a bracket per connector is what this dock stops answering.
const BOTH_UP: [Step; 35] = [
    Step::SetMode(0),
    Step::Marker(0, 0x2f, 1),
    Step::Marker(0, 0x2e, 3),
    Step::SetMode(1),
    Step::Marker(0, 0x2f, 1),
    Step::Marker(0, 0x2e, 0),
    Step::Marker(1, 0x2f, 1),
    Step::Ring(0),
    Step::Poll,
    Step::Config(0),
    Step::Marker(1, 0x2e, 3),
    Step::Marker(0, 0x2f, 1),
    Step::Marker(0, 0x2e, 0),
    Step::Carrier(0),
    Step::Frames(0, 2),
    Step::Marker(1, 0x2f, 1),
    Step::Marker(0, 0x2f, 0),
    Step::Frames(0, 2),
    Step::Marker(1, 0x2e, 0),
    Step::Frames(0, 3),
    Step::Poll,
    Step::Ring(1),
    Step::Marker(0, 0x2e, 0),
    Step::Frames(0, 1),
    Step::Config(1),
    Step::Poll,
    Step::Carrier(1),
    Step::Marker(1, 0x2f, 1),
    Step::Frames(1, 2),
    Step::Poll,
    Step::Marker(1, 0x2e, 0),
    Step::Poll,
    Step::Marker(1, 0x2f, 0),
    Step::Poll,
    Step::Marker(1, 0x2e, 0),
];

/// Send one frame (`records`) on `connector`: the stream report where it is due, the records,
/// the record that closes the frame.
pub(super) fn present(
    hc: &mut Hc,
    link: &mut Link,
    ch: &mut Channel,
    connector: u8,
    stream: &mut Stream,
    header: &[u8; 26],
    records: &[u8],
) -> Result<(), String> {
    present_then(hc, link, ch, connector, stream, header, records, 2)
}

/// [`present`] with the time the dock gets to answer afterwards (0: only what is already there –
/// the running picture must not hold the kernel up).
pub(super) fn present_then(
    hc: &mut Hc,
    link: &mut Link,
    ch: &mut Channel,
    connector: u8,
    stream: &mut Stream,
    header: &[u8; 26],
    records: &[u8],
    answer_ms: u64,
) -> Result<(), String> {
    let mut wire = Vec::with_capacity(records.len() + 128);
    if stream.frame >= 2 && stream.report_due {
        stream.report_due = false;
        let report = stream.sealed(connector, 0x0006, &ella::report(header, &token()));
        wire.extend_from_slice(&report);
    }
    wire.extend_from_slice(records);
    wire.extend_from_slice(&ella::frame_close(connector, stream.frame));
    link.send(hc, &wire)
        .map_err(|e| format!("frame {}: {e}", stream.frame))?;
    stream.frame += 1;
    ch.drain(hc, link, answer_ms);
    Ok(())
}

/// Run the table that brings both connectors up (`black`: each connector's first frame).
fn both_up(
    hc: &mut Hc,
    link: &mut Link,
    ch: &mut Channel,
    both: &mut [&mut Stream; 2],
    screens: [bool; 2],
    mode: &Timing,
    header: &[u8; 26],
    black: &[Vec<u8>; 2],
) -> Result<(), String> {
    for (i, step) in BOTH_UP.into_iter().enumerate() {
        let done: Result<(), String> = (|| {
            match step {
                Step::SetMode(c) => {
                    ch.send(hc, link, &mut ella::set_mode(c, mode, &token()))?;
                    both[usize::from(c)].frame = 0;
                    both[usize::from(c)].report_due = true;
                }
                Step::Marker(c, sub, state) => marker(hc, link, ch, c, sub, state)?,
                Step::Poll => status(hc, link, ch)?,
                Step::Ring(c) => link.send(hc, &ella::ring(c))?,
                Step::Config(c) => {
                    let config = ella::decoder_config(header).ok_or("no decoder configuration")?;
                    let sealed = both[usize::from(c)].sealed(c, 0, &config);
                    link.send(hc, &sealed)?;
                }
                // The second connector without a screen gets its mode and markers but no frames:
                // seen on the chip with the DisplayPort output, whose pipe stops taking anything
                // after the first frame for its empty second connector.
                Step::Carrier(1) | Step::Frames(1, _) if !screens[1] => {}
                Step::Carrier(c) => {
                    present(
                        hc,
                        link,
                        ch,
                        c,
                        both[usize::from(c)],
                        header,
                        &black[usize::from(c)],
                    )?;
                    crate::arch::sleep_us(16_000);
                }
                Step::Frames(c, n) => {
                    for _ in 0..n {
                        present(
                            hc,
                            link,
                            ch,
                            c,
                            both[usize::from(c)],
                            header,
                            &black[usize::from(c)],
                        )?;
                        crate::arch::sleep_us(16_000);
                    }
                }
            }
            Ok(())
        })();
        done.map_err(|e| format!("step {i}: {e}"))?;
    }
    Ok(())
}

/// Bring both connectors up at 1920×1080, 60 Hz, and show the test picture where a screen is.
pub(super) fn light(
    hc: &mut Hc,
    link: &mut Link,
    ch: &mut Channel,
    streams: &mut [Option<Stream>; 2],
    screens: [bool; 2],
) -> Result<String, String> {
    let mode = Timing::FULL_HD;
    let (w, h) = ella::padded(usize::from(mode.hactive), usize::from(mode.vactive));
    let header = ella::mode_header(w, h);
    let [first, second] = streams;
    let (Some(first), Some(second)) = (first.as_mut(), second.as_mut()) else {
        return Err(String::from("a connector without a stream"));
    };
    let mut both = [first, second];
    // encode before the mode set: the dock expects the first frame right behind it
    let black = [
        ella::black_frame(w, h, 0).ok_or("no black frame")?,
        ella::black_frame(w, h, 1).ok_or("no black frame")?,
    ];
    let patient = ch.wait;
    ch.wait = 2;
    ch.verbose = true;
    let result = both_up(hc, link, ch, &mut both, screens, &mode, &header, &black);
    ch.wait = patient;
    ch.drain(hc, link, 200);
    ch.verbose = false;
    // the answers to status queries carry the dock's own log: fetch what it noted meanwhile
    for _ in 0..if result.is_ok() { 8 } else { 0 } {
        status(hc, link, ch)?;
    }
    result?;
    let mut shown = 0;
    for c in 0..2u8 {
        if screens[usize::from(c)] {
            let picture = ella::frame(
                w,
                h,
                c,
                bars(usize::from(mode.hactive), usize::from(mode.vactive)),
            )
            .ok_or("no picture")?;
            for _ in 0..5 {
                present(hc, link, ch, c, both[usize::from(c)], &header, &picture)?;
                crate::arch::sleep_us(16_000);
            }
            shown += 1;
        }
    }
    Ok(format!(
        "both connectors at {}x{}, {} Hz; test picture on {shown} screen(s)",
        mode.hactive, mode.vactive, mode.refresh_hz
    ))
}
