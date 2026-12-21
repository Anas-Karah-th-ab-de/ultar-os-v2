//! Recording: the camera's pictures as they come, in an AVI file ("Motion JPEG"), with the sound
//! of the microphone when the sound server gives it (4.1c). The writer is [`ultar_mjpeg::avi`] –
//! shared with the media player's tests, so that what the player is tested with is what the
//! camera writes.
//!
//! The sound comes from a capture stream of the sound server (`ultar-audiod`, 48 kHz stereo)
//! through the camera's own stream socket ([`MIC_SOCKET`]). The server opens it only if the bus
//! policy gives `app.camera` the right `audio.capture` and its socket list names the app; without
//! that (or without a microphone) the video is recorded silent, as before.

use std::io;
use std::path::{Path, PathBuf};
pub use ultar_mjpeg::avi::{movi_start, movi_start_with_sound, Recorder, Sound, MAX_BYTES};

/// The camera app's stream socket at the sound server.
pub const MIC_SOCKET: &str = "/run/ultar/audio/app.camera.sock";
/// The format the sound is recorded in (the server's own rate: nothing is converted).
pub const SOUND: Sound = Sound {
    rate: 48_000,
    channels: 2,
};

/// Where the recording's sound comes from.
pub trait Microphone {
    /// Appends the samples recorded since the last call (interleaved, whole frames); `Err`
    /// when the source is gone.
    fn pull(&mut self, out: &mut Vec<i16>) -> io::Result<usize>;
}

impl Microphone for ultar_audio_stream::Stream {
    fn pull(&mut self, out: &mut Vec<i16>) -> io::Result<usize> {
        ultar_audio_stream::Stream::pull(self, out)
    }
}

/// A capture stream of the sound server at `socket`; `None` when there is none, the server
/// refuses (no right, no microphone) or it answers wrong: then the video is silent.
pub fn microphone(socket: &Path) -> Option<Box<dyn Microphone>> {
    use ultar_audio_stream::{Class, Direction, Hello, Stream};
    let hello = Hello::new(
        Class::Media,
        Direction::Capture,
        SOUND.rate,
        SOUND.channels as u8,
    );
    Stream::connect(socket, hello)
        .ok()
        .map(|s| Box::new(s) as Box<dyn Microphone>)
}

/// The camera's socket at the sound server.
pub fn mic_socket() -> PathBuf {
    PathBuf::from(MIC_SOCKET)
}

/// Moves what `mic` recorded into `rec`; `false` when the microphone is gone (the recording goes
/// on silent).
pub fn take_sound<W: io::Write + io::Seek>(
    mic: &mut dyn Microphone,
    rec: &mut Recorder<W>,
) -> io::Result<bool> {
    let mut samples = Vec::new();
    if mic.pull(&mut samples).is_err() {
        return Ok(false);
    }
    rec.sound(&samples)?;
    Ok(true)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::io::{Cursor, Read, Write};
    use std::os::unix::net::UnixListener;

    /// A sound server that opens one capture stream and sends `samples`.
    fn server(path: &Path, status: ultar_audio_stream::Status, samples: Vec<i16>) {
        let listener = UnixListener::bind(path).unwrap();
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut hello = [0u8; ultar_audio_stream::HELLO_LEN];
            s.read_exact(&mut hello).unwrap();
            let h = ultar_audio_stream::Hello::decode(&hello).unwrap();
            assert!(h.direction.records() && h.rate == 48_000 && h.channels == 2);
            s.write_all(&status.encode()).unwrap();
            let bytes: Vec<u8> = samples.iter().flat_map(|v| v.to_le_bytes()).collect();
            s.write_all(&bytes).unwrap();
            // a moment later the stream ends: the microphone is gone
            std::thread::sleep(std::time::Duration::from_millis(300));
        });
    }

    fn dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("camera-mic-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_microphone_goes_into_the_video_and_its_end_leaves_it_silent() {
        let d = dir("ok");
        let sock = d.join("app.camera.sock");
        let tone: Vec<i16> = (0..960).map(|i| i as i16).collect();
        server(&sock, ultar_audio_stream::Status::Ok, tone.clone());
        let mut mic = microphone(&sock).expect("stream");
        let mut rec = Recorder::with_sound(Cursor::new(Vec::new()), 8, 8, SOUND).unwrap();
        rec.frame(&[0xFF, 0xD8, 0xFF, 0xD9]).unwrap();
        // the server's samples arrive within a moment
        let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut alive = true;
        while rec.sound_bytes() < 1920 && std::time::Instant::now() < end {
            alive = take_sound(mic.as_mut(), &mut rec).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(rec.sound_bytes(), 1920);
        // the server closed: the microphone is gone, the recording itself is fine
        while alive && std::time::Instant::now() < end {
            alive = take_sound(mic.as_mut(), &mut rec).unwrap();
        }
        assert!(!alive);
        rec.frame(&[0xFF, 0xD8, 0xFF, 0xD9]).unwrap();
        let file = rec.finish(100_000).unwrap().into_inner();
        assert_eq!(&file[movi_start_with_sound() as usize..][..4], b"movi");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn without_a_right_or_a_server_the_video_is_silent() {
        let d = dir("refused");
        let sock = d.join("app.camera.sock");
        server(&sock, ultar_audio_stream::Status::Denied, Vec::new());
        assert!(microphone(&sock).is_none());
        assert!(microphone(&d.join("nobody.sock")).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }
}
