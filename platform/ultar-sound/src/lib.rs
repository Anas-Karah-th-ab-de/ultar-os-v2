//! # ultar-sound – the sound of apps from other systems (`docs/archiv/integration/ultar-foreign.md`)
//!
//! **Area:** platform (area 5). An app from another system (Linux, Windows through Wine,
//! Android) plays through ALSA; the Linux area's default ALSA device writes its PCM into
//! this program (`/etc/asound.conf`: `file "|/.ultar/ultar-sound play"`), which runs in the
//! app's cell with the app's rights and passes the sound to the sound server over the one
//! socket the launcher bound into the cell.
//!
//! What it never does: record (the microphone is the area's ALSA device `pcm_ultar`,
//! `tools/foreign/alsa-ultar`, which asks the sound server itself), choose a class other than media, or hold the app up – without a sound server the
//! sound is thrown away at the speed it would have played.

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]
#![warn(missing_docs)]

use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};
use ultar_audio_stream::{Class, Direction, Hello, Status, REPLY_LEN};

/// Where the launcher binds the app's sound socket in its cell.
pub const SOCKET_IN_CELL: &str = "/.ultar-sound/sound.sock";
/// Longest wait for the sound server's answer to the hello.
const HELLO_WAIT: Duration = Duration::from_secs(2);
/// Bytes taken from the app at once (about 20 ms of 48 kHz stereo).
const CHUNK: usize = 4096;

/// What the ALSA device was opened with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Format {
    /// Sample rate in Hz.
    pub rate: u32,
    /// Channels (1 or 2).
    pub channels: u8,
}

impl Default for Format {
    fn default() -> Self {
        Self {
            rate: 48_000,
            channels: 2,
        }
    }
}

impl Format {
    /// The hello of a play stream of this format (media, unchanged volume).
    pub fn hello(self) -> Option<Hello> {
        let hello = Hello::new(Class::Media, Direction::Play, self.rate, self.channels);
        hello.valid().then_some(hello)
    }

    /// Bytes of one second.
    pub fn bytes_per_second(self) -> u64 {
        u64::from(self.rate) * u64::from(self.channels) * 2
    }
}

/// Reads `--rate N` and `--channels N` (anything else is refused).
pub fn parse(args: &[String]) -> Option<Format> {
    let mut format = Format::default();
    let mut words = args.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--rate" => format.rate = words.next()?.parse().ok()?,
            "--channels" => format.channels = words.next()?.parse().ok()?,
            _ => return None,
        }
    }
    format.hello().map(|_| format)
}

/// Opens the play stream at `socket`; `Err`: no sound server, or it refused.
pub fn open(socket: &Path, format: Format) -> io::Result<UnixStream> {
    let hello = format
        .hello()
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    let mut stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(HELLO_WAIT))?;
    stream.write_all(&hello.encode())?;
    let mut reply = [0u8; REPLY_LEN];
    stream.read_exact(&mut reply)?;
    match Status::decode(&reply) {
        Some(Status::Ok) => Ok(stream),
        status => Err(io::Error::other(format!(
            "the sound server answered {status:?}"
        ))),
    }
}

/// Passes the app's PCM to the sound server until the app closes its end: whole frames only;
/// the server takes what it can play, so the app is held to the speed of the sound card.
/// The bytes passed on.
pub fn play(mut input: impl Read, mut output: impl Write, format: Format) -> io::Result<u64> {
    let frame = usize::from(format.channels) * 2;
    let mut buffer = [0u8; CHUNK];
    let (mut held, mut passed) = (0usize, 0u64);
    loop {
        let n = match input.read(&mut buffer[held..]) {
            Ok(0) => return Ok(passed),
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        let have = held + n;
        let whole = have - have % frame;
        output.write_all(&buffer[..whole])?;
        passed += whole as u64;
        buffer.copy_within(whole..have, 0);
        held = have - whole;
    }
}

/// Without a sound server: takes the app's PCM at the speed it would have played and throws
/// it away (an app that could write as fast as it likes would race through its music).
pub fn discard(mut input: impl Read, format: Format) -> io::Result<u64> {
    let (start, mut taken) = (Instant::now(), 0u64);
    let mut buffer = [0u8; CHUNK];
    loop {
        match input.read(&mut buffer) {
            Ok(0) => return Ok(taken),
            Ok(n) => taken += n as u64,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
        let due = Duration::from_millis(taken * 1000 / format.bytes_per_second().max(1));
        if let Some(wait) = due.checked_sub(start.elapsed()) {
            std::thread::sleep(wait.min(Duration::from_millis(200)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    /// Gives the bytes in the pieces named, like a pipe does.
    struct Pieces(Vec<Vec<u8>>);

    impl Read for Pieces {
        fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
            if self.0.is_empty() {
                return Ok(0);
            }
            let piece = self.0.remove(0);
            out[..piece.len()].copy_from_slice(&piece);
            Ok(piece.len())
        }
    }

    #[test]
    fn only_whole_frames_are_passed_on_and_nothing_is_lost_between_pieces() {
        let bytes: Vec<u8> = (0..=22).collect();
        let pieces = Pieces(vec![
            bytes[..3].to_vec(),
            bytes[3..10].to_vec(),
            bytes[10..23].to_vec(),
        ]);
        let mut out = Vec::new();
        let passed = play(pieces, &mut out, Format::default()).unwrap();
        // 23 bytes of stereo: five frames, the last three bytes are no frame
        assert_eq!(passed, 20);
        assert_eq!(out, bytes[..20]);
        let mono = Format {
            rate: 16_000,
            channels: 1,
        };
        let mut out = Vec::new();
        assert_eq!(
            play(Pieces(vec![vec![1, 2, 3]]), &mut out, mono).unwrap(),
            2
        );
        assert_eq!(out, [1, 2]);
    }

    #[test]
    fn the_arguments_are_strict() {
        let words = |s: &str| -> Vec<String> { s.split_whitespace().map(str::to_owned).collect() };
        assert_eq!(parse(&[]), Some(Format::default()));
        assert_eq!(
            parse(&words("--rate 44100 --channels 1")),
            Some(Format {
                rate: 44_100,
                channels: 1
            })
        );
        for bad in [
            "--rate",
            "--rate x",
            "--channels 3",
            "--rate 1",
            "--socket /tmp/x",
            "play",
        ] {
            assert_eq!(parse(&words(bad)), None, "{bad}");
        }
    }

    #[test]
    fn the_stream_opens_with_a_hello_and_a_refusal_is_an_error() {
        let dir = std::env::temp_dir().join(format!("ultar-sound-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sound.sock");
        let listener = UnixListener::bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            let mut seen = Vec::new();
            for status in [Status::Ok, Status::Denied] {
                let (mut peer, _) = listener.accept().unwrap();
                let mut hello = [0u8; ultar_audio_stream::HELLO_LEN];
                peer.read_exact(&mut hello).unwrap();
                seen.push(Hello::decode(&hello).unwrap());
                peer.write_all(&status.encode()).unwrap();
                if status == Status::Ok {
                    let mut pcm = [0u8; 8];
                    peer.read_exact(&mut pcm).unwrap();
                    assert_eq!(pcm, [1, 2, 3, 4, 5, 6, 7, 8]);
                }
            }
            seen
        });
        let stream = open(&path, Format::default()).unwrap();
        let input = Pieces(vec![vec![1, 2, 3, 4, 5, 6, 7, 8]]);
        assert_eq!(play(input, &stream, Format::default()).unwrap(), 8);
        assert!(open(&path, Format::default()).is_err(), "refused");
        let seen = server.join().unwrap();
        assert_eq!(seen[0], Format::default().hello().unwrap());
        assert!(open(&dir.join("missing.sock"), Format::default()).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn without_a_server_the_sound_is_taken_at_its_own_speed() {
        // a tenth of a second of 8 kHz mono
        let slow = Format {
            rate: 8_000,
            channels: 1,
        };
        let start = Instant::now();
        let taken = discard(Pieces(vec![vec![0; 800], vec![0; 800]]), slow).unwrap();
        assert_eq!(taken, 1600);
        assert!(
            start.elapsed() >= Duration::from_millis(90),
            "{:?}",
            start.elapsed()
        );
    }
}
