//! The microphone of an app from another system.
//!
//! The Linux area's ALSA capture device reads a FIFO in the app's private `/tmp`
//! ([`FIFO_IN_CELL`]). `ultar-sound mic -- PROGRAM…` (put before the app by the launcher)
//! makes that FIFO, leaves `ultar-sound feed` behind and becomes the program. The feeder
//! waits until the app opens its capture device – only then does it ask the sound server
//! for a recording stream – and stops recording as soon as the app closes the device. An
//! app the person did not allow the microphone is refused by the sound server and hears
//! silence at the speed of a real microphone, exactly like an app without the permission on
//! a phone; when the person allows it meanwhile, the sound comes within a second.

use crate::{Format, HELLO_WAIT};
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};
use ultar_audio_stream::{Class, Direction, Hello, Status, REPLY_LEN};

/// The FIFO the area's ALSA capture device reads (`/etc/asound.conf`, `infile`).
pub const FIFO_IN_CELL: &str = "/tmp/.ultar-mic";
/// One piece handed to the app (20 ms).
const PIECE: Duration = Duration::from_millis(20);
/// How often a refused microphone is asked for again.
const AGAIN: Duration = Duration::from_secs(1);

/// Opens the recording stream at `socket`; `Err`: no sound server, or the app may not record.
pub fn open_capture(socket: &Path, format: Format) -> io::Result<UnixStream> {
    let hello = Hello::new(
        Class::Media,
        Direction::Capture,
        format.rate,
        format.channels,
    );
    if !hello.valid() {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    }
    let mut stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(HELLO_WAIT))?;
    stream.write_all(&hello.encode())?;
    let mut reply = [0u8; REPLY_LEN];
    stream.read_exact(&mut reply)?;
    match Status::decode(&reply) {
        Some(Status::Ok) => {
            stream.set_read_timeout(Some(PIECE * 5))?;
            Ok(stream)
        }
        _ => Err(io::Error::from(io::ErrorKind::PermissionDenied)),
    }
}

/// Bytes of one [`PIECE`] of `format` (whole frames).
fn piece_bytes(format: Format) -> usize {
    let frame = usize::from(format.channels) * 2;
    (format.bytes_per_second() as usize / 50) / frame * frame
}

/// Gives the app the microphone until it closes its end (`output` fails): the sound
/// server's recording while there is one, silence at the same speed otherwise. Returns the
/// bytes of real recording passed on.
pub fn feed(mut output: impl Write, socket: &Path, format: Format) -> u64 {
    let silence = vec![0u8; piece_bytes(format).max(2)];
    let mut buffer = vec![0u8; silence.len()];
    let mut stream: Option<UnixStream> = None;
    let mut asked: Option<Instant> = None;
    let mut passed = 0u64;
    loop {
        if stream.is_none() && asked.is_none_or(|at| at.elapsed() >= AGAIN) {
            asked = Some(Instant::now());
            stream = open_capture(socket, format).ok();
        }
        let piece = match stream.as_mut().map(|s| s.read(&mut buffer)) {
            Some(Ok(n)) if n > 0 => {
                passed += n as u64;
                &buffer[..n]
            }
            // nothing in time: the app is not held up, it gets silence
            Some(Err(e))
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                &silence[..]
            }
            // the sound server closed (the microphone was taken back) or is not there
            Some(_) => {
                stream = None;
                continue;
            }
            None => {
                std::thread::sleep(PIECE);
                &silence[..]
            }
        };
        if output.write_all(piece).is_err() {
            return passed;
        }
    }
}

/// Makes the FIFO at `path` anew (only the app's user reads and writes it).
pub fn make_fifo(path: &Path) -> io::Result<()> {
    use rustix::fs::{mknodat, FileType, Mode, CWD};
    let _ = std::fs::remove_file(path);
    mknodat(CWD, path, FileType::Fifo, Mode::RUSR | Mode::WUSR, 0)?;
    Ok(())
}

/// The feeder: for every time the app opens its capture device, one recording.
pub fn feed_forever(fifo: &Path, socket: &Path, format: Format) -> io::Result<()> {
    loop {
        // blocks until the app opens the device: nothing is recorded before
        let app = std::fs::OpenOptions::new().write(true).open(fifo)?;
        feed(app, socket, format);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    /// Takes `room` bytes, then fails like a FIFO whose reader has gone.
    struct Until(Vec<u8>, usize);

    impl Write for Until {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            if self.0.len() >= self.1 {
                return Err(io::Error::from(io::ErrorKind::BrokenPipe));
            }
            self.0.extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("ultar-sound-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_recording_reaches_the_app_and_a_refused_app_hears_silence() {
        let d = dir("mic");
        let socket = d.join("sound.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        let server = std::thread::spawn(move || {
            // first the person has not allowed it, then they have
            for status in [Status::Denied, Status::Ok] {
                let (mut s, _) = listener.accept().unwrap();
                let mut hello = [0u8; ultar_audio_stream::HELLO_LEN];
                s.read_exact(&mut hello).unwrap();
                let hello = Hello::decode(&hello).unwrap();
                assert_eq!(hello.direction, Direction::Capture);
                assert_eq!(hello.class, Class::Media);
                s.write_all(&status.encode()).unwrap();
                if status == Status::Ok {
                    let _ = s.write_all(&[7u8; 4000]);
                    std::thread::sleep(Duration::from_millis(300));
                }
            }
        });
        let format = Format::default();
        let mut app = Until(Vec::new(), 250_000);
        let passed = feed(&mut app, &socket, format);
        server.join().unwrap();
        assert_eq!(
            passed, 4000,
            "what the sound server recorded, nothing made up"
        );
        let first = app.0.iter().position(|b| *b == 7).unwrap();
        // about a second of silence before (refused, asked again after a second)
        assert!(
            (150_000..=230_000).contains(&first),
            "silence first: {first}"
        );
        assert!(app.0[..first].iter().all(|b| *b == 0));
        assert_eq!(app.0.iter().filter(|b| **b == 7).count(), 4000);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_fifo_is_the_users_alone_and_the_feeder_records_only_while_it_is_read() {
        use std::os::unix::fs::{FileTypeExt, PermissionsExt};
        let d = dir("fifo");
        let fifo = d.join("mic");
        std::fs::write(&fifo, b"old").unwrap();
        make_fifo(&fifo).unwrap();
        let meta = std::fs::metadata(&fifo).unwrap();
        assert!(meta.file_type().is_fifo());
        assert_eq!(meta.permissions().mode() & 0o777, 0o600);
        let socket = d.join("none.sock");
        let (f, s) = (fifo.clone(), socket.clone());
        std::thread::spawn(move || feed_forever(&f, &s, Format::default()));
        // no sound server: silence at the speed of a microphone, twice (two openings)
        for _ in 0..2 {
            let started = Instant::now();
            let mut reader = std::fs::File::open(&fifo).unwrap();
            let mut got = vec![0u8; 19_200];
            reader.read_exact(&mut got).unwrap();
            assert!(got.iter().all(|b| *b == 0));
            assert!(started.elapsed() >= Duration::from_millis(60));
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
