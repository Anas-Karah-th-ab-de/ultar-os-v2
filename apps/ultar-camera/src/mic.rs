//! The sound of a video (OFFEN-PLAN 4.1c, the owner's decision of 21.12.2026): the camera may use
//! the microphone, but only after the person said yes in the system dialog.
//!
//! Before a recording the window asks once ([`MicAsk`], on a thread of its own: the dialog may
//! take long, the picture keeps moving). The sound server (`ultar-audiod`) asks the person the
//! first time and refuses the app's recording stream without the yes – whatever the app does.
//! "No" (or no sound server) and the video is recorded without sound, as before; the window does
//! not ask again while it runs. The sound goes into the video file as 16-bit PCM, mono, 48 kHz.

use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

/// Frames of sound a second.
pub const RATE: u32 = 48_000;
/// Samples a frame.
pub const CHANNELS: u16 = 1;
/// The format the sound is recorded in (the server's own rate: nothing is converted).
pub const SOUND: crate::video::Sound = crate::video::Sound {
    rate: RATE,
    channels: CHANNELS,
};

/// A recording stream of the microphone.
pub trait Mic: Send {
    /// Appends what was recorded since the last call; `false` when the stream is gone (the
    /// person took the microphone back, the sound server ended): the video goes on silent.
    fn pull(&mut self, out: &mut Vec<i16>) -> bool;
}

/// Asks for the microphone (may wait for the person's answer); `None`: no sound this time.
pub type MicAsk = Arc<dyn Fn() -> Option<Box<dyn Mic>> + Send + Sync>;

/// The window's side of the microphone: how to ask, the question that runs, and whether the
/// person said no while the window runs.
#[derive(Default)]
pub(crate) struct MicSide {
    /// How the microphone is asked for (`None`: videos without sound).
    pub(crate) ask: Option<MicAsk>,
    /// The question that runs.
    pub(crate) asking: Option<Asking>,
    /// The person said no (or there is no sound): not asked again while the window runs.
    pub(crate) refused: bool,
}

/// A question for the microphone that runs.
pub(crate) struct Asking {
    rx: Receiver<Option<Box<dyn Mic>>>,
    /// Seconds since 1970 when the person pressed "record" (the file's name).
    pub(crate) wall: u64,
}

impl Asking {
    /// Asks on a thread of its own.
    pub(crate) fn start(ask: &MicAsk, wall: u64) -> Asking {
        let (tx, rx) = channel();
        let ask = ask.clone();
        let started = std::thread::Builder::new()
            .name("camera-mic".into())
            .spawn(move || {
                let _ = tx.send(ask());
            });
        if started.is_err() {
            // no thread: no sound, the recording starts at the next look
            let (tx, rx2) = channel();
            let _ = tx.send(None);
            return Asking { rx: rx2, wall };
        }
        Asking { rx, wall }
    }

    /// The answer, once it is there: `Some(None)` no sound, `Some(Some(mic))` with sound.
    pub(crate) fn answer(&self) -> Option<Option<Box<dyn Mic>>> {
        match self.rx.try_recv() {
            Ok(mic) => Some(mic),
            Err(TryRecvError::Disconnected) => Some(None),
            Err(TryRecvError::Empty) => None,
        }
    }
}

/// The microphone as the sound server gives it: a recording stream on the app's own socket.
pub struct ServerMic(pub ultar_audio_stream::Stream);

impl Mic for ServerMic {
    fn pull(&mut self, out: &mut Vec<i16>) -> bool {
        self.0.pull(out).is_ok()
    }
}

/// Opens the recording stream at the app's socket of the sound server (`path`); `None` when it
/// is refused (no yes from the person) or there is no sound server.
pub fn open_stream(path: &std::path::Path) -> Option<Box<dyn Mic>> {
    use ultar_audio_stream::{Class, Direction, Hello, Stream};
    let hello = Hello::new(Class::Media, Direction::Capture, RATE, CHANNELS as u8);
    Stream::connect(path, hello)
        .ok()
        .map(|s| Box::new(ServerMic(s)) as Box<dyn Mic>)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::video::{movi_start_with_sound, Recorder};
    use std::io::{Cursor, Read, Write};
    use std::os::unix::net::UnixListener;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    /// A sound server that opens one recording stream and sends `samples`, then ends it.
    fn server(path: &Path, status: ultar_audio_stream::Status, samples: Vec<i16>) {
        let listener = UnixListener::bind(path).unwrap();
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut hello = [0u8; ultar_audio_stream::HELLO_LEN];
            s.read_exact(&mut hello).unwrap();
            let h = ultar_audio_stream::Hello::decode(&hello).unwrap();
            assert!(h.direction.records() && h.rate == RATE && u16::from(h.channels) == CHANNELS);
            s.write_all(&status.encode()).unwrap();
            let bytes: Vec<u8> = samples.iter().flat_map(|v| v.to_le_bytes()).collect();
            s.write_all(&bytes).unwrap();
            // a moment later the stream ends: the microphone is gone
            std::thread::sleep(Duration::from_millis(300));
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
        server(&sock, ultar_audio_stream::Status::Ok, tone);
        let mut mic = open_stream(&sock).expect("stream");
        let mut rec = Recorder::with_sound(Cursor::new(Vec::new()), 8, 8, SOUND).unwrap();
        rec.frame(&[0xFF, 0xD8, 0xFF, 0xD9]).unwrap();
        // the server's samples arrive within a moment
        let end = Instant::now() + Duration::from_secs(5);
        let mut alive = true;
        while rec.sound_frames() < 960 && Instant::now() < end {
            let mut samples = Vec::new();
            alive = mic.pull(&mut samples);
            rec.sound(&samples).unwrap();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(rec.sound_frames(), 960);
        // the server closed: the microphone is gone, the recording itself is fine
        while alive && Instant::now() < end {
            alive = mic.pull(&mut Vec::new());
        }
        assert!(!alive);
        rec.frame(&[0xFF, 0xD8, 0xFF, 0xD9]).unwrap();
        let file = rec.finish(100_000).unwrap().into_inner();
        assert_eq!(&file[movi_start_with_sound() as usize..][..4], b"movi");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn without_a_yes_or_a_server_the_video_is_silent() {
        let d = dir("refused");
        let sock = d.join("app.camera.sock");
        server(&sock, ultar_audio_stream::Status::Denied, Vec::new());
        assert!(open_stream(&sock).is_none());
        assert!(open_stream(&d.join("nobody.sock")).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }
}
