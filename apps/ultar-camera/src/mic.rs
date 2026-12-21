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
