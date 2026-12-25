//! The speech output of the package `espeak-ng` (GPL, a program of its own: only its command
//! line and the sound it writes are used, `docs/archiv/integration/ultar-voiced.md`). The text goes in
//! on standard input, the speech comes out as it is made and goes to the sound server just
//! ahead of the ear, so that silence comes at once when the person wants it.

use crate::mouth::Turn;
use crate::script::Piece;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};
use ultar_audio_stream::client::Stream;
use ultar_audio_stream::{Class, Direction, Hello};

/// Words a minute at 100 %.
const NORMAL: u32 = 175;
/// The slowest and the fastest the program speaks.
const RANGE: (u32, u32) = (80, 450);
/// How far the sound runs ahead of the ear: what may still be heard after a stop.
const AHEAD: Duration = Duration::from_millis(80);
/// Longest wait for the program's next piece of sound.
const STUCK: Duration = Duration::from_secs(10);
/// How often a stop is looked for while waiting.
const LOOK: Duration = Duration::from_millis(10);

/// Something that can speak.
pub trait Voice: Send {
    /// There is a speech output on this device.
    fn there(&self) -> bool;
    /// Speaks `piece` at `rate` percent and returns when it was heard, or soon after `turn` is
    /// over. `letters`: single characters, signs by their names.
    fn speak(&mut self, piece: &Piece, rate: u16, letters: bool, turn: &Turn);
}

/// The `espeak-ng` program and the sound server's socket for this service.
#[derive(Clone, Debug)]
pub struct Espeak {
    /// The program.
    pub bin: PathBuf,
    /// Its data (`None`: where it was built for).
    pub data: Option<PathBuf>,
    /// The stream socket of the sound server.
    pub sound: PathBuf,
}

/// The program's voice for a language tag (`en` is the American one, as in voice control); a tag
/// with anything but letters and `-` has none.
fn voice_of(lang: &str) -> Option<&str> {
    let plain = |c: char| c.is_ascii_alphabetic() || c == '-';
    match lang {
        "en" => Some("en-us"),
        "" => None,
        tag if tag.len() <= 12 && tag.chars().all(plain) => Some(tag),
        _ => None,
    }
}

/// Words a minute at `rate` percent.
fn speed(rate: u16) -> u32 {
    (NORMAL * u32::from(rate) / 100).clamp(RANGE.0, RANGE.1)
}

/// The format of the sound a WAV stream carries, read up to its first sample.
fn wav_head(from: &mut impl Read) -> Option<(u32, u8)> {
    let mut riff = [0u8; 12];
    from.read_exact(&mut riff).ok()?;
    if &riff[..4] != b"RIFF" || &riff[8..] != b"WAVE" {
        return None;
    }
    let mut format = None;
    loop {
        let mut head = [0u8; 8];
        from.read_exact(&mut head).ok()?;
        if &head[..4] == b"data" {
            return format;
        }
        let size = u32::from_le_bytes([head[4], head[5], head[6], head[7]]);
        if size > 4096 {
            return None;
        }
        let mut body = vec![0u8; (size + size % 2) as usize];
        from.read_exact(&mut body).ok()?;
        if &head[..4] == b"fmt " && body.len() >= 16 {
            let word = |at: usize| u16::from_le_bytes([body[at], body[at + 1]]);
            let rate = u32::from_le_bytes([body[4], body[5], body[6], body[7]]);
            let known = word(0) == 1 && word(14) == 16 && (1..=2).contains(&word(2));
            format = known.then_some((rate, word(2) as u8));
        }
    }
}

/// What the helper thread hands over: the format first, then the samples.
enum Sound {
    Format(u32, u8),
    Samples(Vec<i16>),
}

/// Reads the program's output on a thread of its own: a program that hangs holds up nothing.
fn listen(mut from: impl Read + Send + 'static) -> Option<Receiver<Sound>> {
    let (tx, rx) = sync_channel(8);
    let read = move || {
        let Some((rate, channels)) = wav_head(&mut from) else {
            return;
        };
        if tx.send(Sound::Format(rate, channels)).is_err() {
            return;
        }
        let frame = usize::from(channels) * 2;
        let mut carry = Vec::new();
        let mut buf = [0u8; 4096];
        while let Ok(n @ 1..) = from.read(&mut buf) {
            carry.extend_from_slice(&buf[..n]);
            let whole = carry.len() / frame * frame;
            let pairs = carry[..whole].chunks_exact(2);
            let samples = pairs.map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
            carry.drain(..whole);
            if tx.send(Sound::Samples(samples)).is_err() {
                return;
            }
        }
    };
    let thread = std::thread::Builder::new().name("reader-sound".into());
    thread.spawn(read).ok().map(|_| rx)
}

/// The sound server's stream and the clock of what was heard.
struct Playing {
    stream: Stream,
    per_second: u64,
    begun: Instant,
    sent: u64,
}

impl Playing {
    /// How far the sound runs ahead of the ear.
    fn ahead(&self) -> Duration {
        let sent = Duration::from_millis(self.sent * 1000 / self.per_second);
        sent.saturating_sub(self.begun.elapsed())
    }

    /// Waits until at most `rest` is still to be heard; `false`: the turn is over.
    fn wait(&mut self, rest: Duration, turn: &Turn) -> bool {
        while self.ahead() > rest {
            if turn.over() || self.stream.flush().is_err() {
                return false;
            }
            std::thread::sleep(LOOK.min(self.ahead()));
        }
        !turn.over()
    }
}

impl Espeak {
    fn start(&self, piece: &Piece, rate: u16, letters: bool) -> Option<Child> {
        let voice = voice_of(&piece.lang)?;
        let mut command = Command::new(&self.bin);
        command.args(["-v", voice, "-s", &speed(rate).to_string()]);
        command.args(["--stdout", "--stdin"]);
        if letters {
            command.arg("--punct");
        }
        if let Some(data) = &self.data {
            command.arg(format!("--path={}", data.display()));
        }
        let quiet = command.stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut child = quiet.stderr(Stdio::null()).spawn().ok()?;
        if let Some(mut stdin) = child.stdin.take() {
            // it reads everything before it speaks; a broken pipe shows as no sound
            let _ = stdin.write_all(piece.text.as_bytes());
        }
        Some(child)
    }

    /// Plays what the program says until it ends, hangs, or the turn is over.
    fn play(&self, sound: &Receiver<Sound>, turn: &Turn) {
        let mut playing: Option<Playing> = None;
        let mut last = Instant::now();
        while !turn.over() && last.elapsed() < STUCK {
            let samples = match sound.recv_timeout(LOOK) {
                Ok(Sound::Samples(samples)) => samples,
                Ok(Sound::Format(rate, channels)) => {
                    let hello = Hello::new(Class::Prompt, Direction::Play, rate, channels);
                    let Ok(stream) = Stream::connect(&self.sound, hello) else {
                        return; // no sound card, or the sound server is starting
                    };
                    playing = Some(Playing {
                        stream,
                        per_second: u64::from(rate.max(1)) * u64::from(channels),
                        begun: Instant::now(),
                        sent: 0,
                    });
                    continue;
                }
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => break,
            };
            last = Instant::now();
            let Some(p) = &mut playing else { return };
            if !p.wait(AHEAD, turn) || p.stream.push(&samples).is_err() {
                return;
            }
            p.sent += samples.len() as u64;
        }
        if let Some(p) = &mut playing {
            p.wait(Duration::ZERO, turn);
        }
    }
}

impl Voice for Espeak {
    fn there(&self) -> bool {
        self.bin.is_file()
    }

    fn speak(&mut self, piece: &Piece, rate: u16, letters: bool, turn: &Turn) {
        let Some(mut child) = self.start(piece, rate, letters) else {
            return;
        };
        if let Some(sound) = child.stdout.take().and_then(listen) {
            self.play(&sound, turn);
        }
        let _ = child.kill();
        let _ = child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voices_and_speeds_stay_in_their_range() {
        assert_eq!(voice_of("ar"), Some("ar"));
        assert_eq!(voice_of("en"), Some("en-us"));
        assert_eq!(voice_of("pt-BR"), Some("pt-BR"));
        assert_eq!(voice_of("../de"), None);
        assert_eq!(voice_of(""), None);
        assert_eq!(speed(100), 175);
        assert_eq!(speed(300), 450);
        assert_eq!(speed(10), 80);
    }

    #[test]
    fn the_head_of_a_streamed_wav_gives_the_format() {
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF\xff\xff\xff\x7fWAVEfmt \x10\x00\x00\x00");
        wav.extend_from_slice(&[1, 0, 1, 0]);
        wav.extend_from_slice(&22_050u32.to_le_bytes());
        wav.extend_from_slice(&44_100u32.to_le_bytes());
        wav.extend_from_slice(&[2, 0, 16, 0]);
        wav.extend_from_slice(b"data\xff\xff\xff\x7f\x01\x00");
        let mut from = wav.as_slice();
        assert_eq!(wav_head(&mut from), Some((22_050, 1)));
        assert_eq!(from, [1, 0], "the samples follow");
        assert_eq!(wav_head(&mut b"not a wav file".as_slice()), None);
    }
}
