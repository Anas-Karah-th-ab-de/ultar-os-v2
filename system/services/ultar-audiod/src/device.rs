//! The sound card as the engine sees it: 48 kHz, 16 bit, interleaved stereo, little
//! endian, and never blocking.
//!
//! A card runs only what is used: the microphone while somebody hears it ([`Device::listen`]), the
//! output until nobody has played anything for a while ([`Device::rest`]).
//!
//! * [`NodeDevice`]: the running streams of the Ultar kernel (`/dev/ultar/pcm`, kernel
//!   right `sound`, one holder of each direction: this service). It says where its sound is.
//! * [`FileDevice`]: two plain files, one that everything played is appended to and one
//!   that is read as the microphone (a regular file at its end reads nothing, like a
//!   microphone that is quiet). For development and the process tests; no card needed.
//! * [`AlsaDevice`]: the ALSA streams of a Linux card ([`ultar_hal_linux::sound::pcm`]); the
//!   engine takes every card through the same trait ([`Device`]).

use crate::cards::DISPLAY_NODE;
use std::fs::{File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use ultar_audio_stream::CARD_RATE;
use ultar_hal_linux::sound::node::{self, Position};
use ultar_hal_linux::sound::pcm::{Direction, Pcm};

/// `O_NONBLOCK`.
const NONBLOCK: i32 = 0o4000;
/// Frames of a USB card that are on their way (48 packets of a millisecond in the kernel's driver,
/// 32 in the driver process).
const USB_PACKETS: u64 = 2304;
/// How often the second half of a cut frame is tried before the card counts as stuck.
const FINISH_TRIES: usize = 64;

/// The microphones somebody hears now; every other one is off.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Listen {
    /// The card's microphone, or the one of another card that records in its place
    /// ([`SplitDevice`]).
    pub main: bool,
    /// The microphone of the card that plays ([`Device::read_own`]).
    pub own: bool,
}

/// The card's two streams.
pub trait Device: Send {
    /// Plays interleaved stereo samples (whole frames); returns how many samples the card
    /// took now (0: it is full). `Err` when the card is gone.
    fn write(&mut self, samples: &[i16]) -> io::Result<usize>;
    /// Reads recorded interleaved stereo samples into `out`; returns how many (0: nothing
    /// recorded yet). `Err` when the card is gone.
    fn read(&mut self, out: &mut [i16]) -> io::Result<usize>;
    /// The same from the microphone of the card that plays (another card may record beside it,
    /// [`SplitDevice`]).
    fn read_own(&mut self, out: &mut [i16]) -> io::Result<usize> {
        self.read(out)
    }
    /// Where the card is in both streams, by its own count; `None`: it does not say, and the
    /// engine goes by the clock of the system.
    fn position(&mut self) -> Option<Position> {
        None
    }
    /// The same of the card that plays, with its own microphone.
    fn position_own(&mut self) -> Option<Position> {
        self.position()
    }
    /// Somebody hears the microphones `who`: those run, every other one is switched off, not only
    /// unread. `Err`: one that is wanted does not start (it records nothing).
    fn listen(&mut self, who: Listen) -> io::Result<()> {
        let _ = who;
        Ok(())
    }
    /// Frames of its queue the card has in its hands already (packets on their way over USB): sound
    /// that comes late does not get there any more.
    fn committed(&self) -> u64 {
        0
    }
    /// Nobody has played anything for a while: the output stops until the next write. (A monitor's
    /// goes on in silence, [`NodeDevice`].)
    fn rest(&mut self) {}
    /// The output is stopped, or never ran yet.
    fn resting(&self) -> bool {
        false
    }
    /// The card is there; asked while its output rests and no write would tell.
    fn there(&self) -> bool {
        true
    }
}

fn bytes_of(samples: &[i16]) -> Vec<u8> {
    samples.iter().flat_map(|s| s.to_le_bytes()).collect()
}

/// Writes `samples`; a frame the card took only half of is finished first (a stream that
/// continues in the middle of a frame swaps the channels for ever), so the count is whole
/// frames unless the card is stuck.
fn write_frames(file: &mut File, samples: &[i16]) -> io::Result<usize> {
    let bytes = bytes_of(samples);
    let mut done = 0;
    let mut stuck = 0;
    while done < bytes.len() && stuck < FINISH_TRIES {
        match file.write(&bytes[done..]) {
            Ok(0) if done % 4 == 0 => break,
            Ok(0) => stuck += 1,
            Ok(n) => done += n,
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                if done % 4 == 0 {
                    break;
                }
                stuck += 1;
                std::thread::yield_now();
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(done / 4 * 2)
}
fn read_frames(file: &mut File, carry: &mut Vec<u8>, out: &mut [i16]) -> io::Result<usize> {
    let want = out.len() / 2 * 4;
    let mut bytes = std::mem::take(carry);
    let have = bytes.len();
    bytes.resize(have + want, 0);
    let mut got = have;
    loop {
        match file.read(&mut bytes[got..]) {
            Ok(0) => break,
            Ok(n) => {
                got += n;
                if got >= bytes.len() {
                    break;
                }
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => break,
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    let whole = got / 4 * 4;
    *carry = bytes[whole..got].to_vec();
    for (o, c) in out.iter_mut().zip(bytes[..whole].chunks_exact(2)) {
        *o = i16::from_le_bytes([c[0], c[1]]);
    }
    Ok(whole / 2)
}

/// The kernel's node of a card. Its two directions are opened apart: the output with the first
/// sound, the microphone while somebody hears it.
///
/// A monitor's output stays open from then on and plays silence: screens are silent for a moment
/// when a stream starts, and would swallow the short sound of a message.
pub struct NodeDevice {
    path: PathBuf,
    play: Option<File>,
    mic: Option<File>,
    rcarry: Vec<u8>,
}

fn open_node(path: &Path, write: bool) -> io::Result<File> {
    let mut how = OpenOptions::new();
    how.read(!write).write(write).custom_flags(NONBLOCK);
    how.open(path)
}

impl NodeDevice {
    /// The card of the node `path`; nothing of it runs yet. `Err`: there is no such node.
    pub fn open(path: &Path) -> io::Result<Self> {
        std::fs::metadata(path)?;
        Ok(Self {
            path: path.to_path_buf(),
            play: None,
            mic: None,
            rcarry: Vec::new(),
        })
    }

    /// The name of its node.
    fn name(&self) -> &str {
        let name = self.path.file_name().and_then(|n| n.to_str());
        name.unwrap_or_default()
    }
}

/// One card plays, another records (the camera's microphone with the built-in speakers).
pub struct SplitDevice {
    /// The card that plays.
    pub play: Box<dyn Device>,
    /// The card that records.
    pub mic: Box<dyn Device>,
}

impl Device for SplitDevice {
    fn write(&mut self, samples: &[i16]) -> io::Result<usize> {
        self.play.write(samples)
    }

    fn read(&mut self, out: &mut [i16]) -> io::Result<usize> {
        // a microphone that was pulled out records silence; the sound goes on
        Ok(self.mic.read(out).unwrap_or(0))
    }

    fn read_own(&mut self, out: &mut [i16]) -> io::Result<usize> {
        self.play.read(out)
    }

    fn position(&mut self) -> Option<Position> {
        self.mic.position()
    }

    fn position_own(&mut self) -> Option<Position> {
        self.play.position_own()
    }

    fn committed(&self) -> u64 {
        self.play.committed()
    }

    fn listen(&mut self, who: Listen) -> io::Result<()> {
        let alone = |main| Listen { main, own: false };
        let own = self.play.listen(alone(who.own));
        self.mic.listen(alone(who.main)).and(own)
    }

    fn rest(&mut self) {
        self.play.rest();
    }

    fn resting(&self) -> bool {
        self.play.resting()
    }

    fn there(&self) -> bool {
        self.play.there()
    }
}

impl Device for NodeDevice {
    fn write(&mut self, samples: &[i16]) -> io::Result<usize> {
        let file = match &mut self.play {
            Some(f) => f,
            none => none.insert(open_node(&self.path, true)?),
        };
        write_frames(file, samples)
    }

    fn read(&mut self, out: &mut [i16]) -> io::Result<usize> {
        match &mut self.mic {
            Some(f) => read_frames(f, &mut self.rcarry, out),
            None => Ok(0),
        }
    }

    fn position(&mut self) -> Option<Position> {
        node::position(self.mic.as_ref()?).ok()
    }

    fn position_own(&mut self) -> Option<Position> {
        node::position(self.play.as_ref()?).ok()
    }

    fn committed(&self) -> u64 {
        if self.name().starts_with("pcm-usb") {
            USB_PACKETS
        } else {
            0
        }
    }

    fn listen(&mut self, who: Listen) -> io::Result<()> {
        let on = who.main || who.own;
        if on != self.mic.is_some() {
            self.rcarry.clear();
            self.mic = None;
            if on {
                self.mic = Some(open_node(&self.path, false)?);
            }
        }
        Ok(())
    }

    fn rest(&mut self) {
        if self.name() != DISPLAY_NODE {
            self.play = None;
        }
    }

    fn resting(&self) -> bool {
        self.play.is_none()
    }

    fn there(&self) -> bool {
        self.path.exists()
    }
}

/// Two files as a card.
pub struct FileDevice {
    play: File,
    capture_path: std::path::PathBuf,
    capture: Option<File>,
    rcarry: Vec<u8>,
}

impl FileDevice {
    /// Appends everything played to `play` (created) and reads the microphone from
    /// `capture` (it may be created later: nothing is recorded until it exists).
    pub fn open(play: &Path, capture: &Path) -> io::Result<Self> {
        let play = OpenOptions::new().create(true).append(true).open(play)?;
        Ok(Self {
            play,
            capture_path: capture.to_path_buf(),
            capture: File::open(capture).ok(),
            rcarry: Vec::new(),
        })
    }
}

impl Device for FileDevice {
    fn write(&mut self, samples: &[i16]) -> io::Result<usize> {
        write_frames(&mut self.play, samples)
    }

    fn read(&mut self, out: &mut [i16]) -> io::Result<usize> {
        if self.capture.is_none() {
            // the microphone file may appear later
            self.capture = File::open(&self.capture_path).ok();
        }
        match self.capture.as_mut() {
            Some(f) => read_frames(f, &mut self.rcarry, out),
            None => Ok(0),
        }
    }
}

/// The ALSA streams of a Linux card (`/dev/snd/pcmC<N>D<M>p` and `...c`).
pub struct AlsaDevice {
    paths: (PathBuf, Option<PathBuf>),
    play: Option<Pcm>,
    capture: Option<Pcm>,
    /// Under- and overruns of streams that were closed since.
    before: (u64, u64),
}

impl AlsaDevice {
    /// Opens the playback stream; the capture stream (`capture`, if the card has one) is opened
    /// while somebody hears it (both 48 kHz, stereo, 16 bit).
    pub fn open(play: &Path, capture: Option<&Path>) -> io::Result<Self> {
        Ok(Self {
            paths: (play.to_path_buf(), capture.map(Path::to_path_buf)),
            play: Some(Pcm::open(play, Direction::Playback, CARD_RATE)?),
            capture: None,
            before: (0, 0),
        })
    }

    /// Under- and overruns recovered so far (playback, capture).
    pub fn xruns(&self) -> (u64, u64) {
        let of = |p: &Option<Pcm>| p.as_ref().map_or(0, Pcm::xruns);
        (
            self.before.0 + of(&self.play),
            self.before.1 + of(&self.capture),
        )
    }
}

impl Device for AlsaDevice {
    fn write(&mut self, samples: &[i16]) -> io::Result<usize> {
        let play = match &mut self.play {
            Some(p) => p,
            none => none.insert(Pcm::open(&self.paths.0, Direction::Playback, CARD_RATE)?),
        };
        play.write(samples)
    }

    fn read(&mut self, out: &mut [i16]) -> io::Result<usize> {
        match self.capture.as_mut() {
            Some(c) => c.read(out),
            None => Ok(0),
        }
    }

    fn listen(&mut self, who: Listen) -> io::Result<()> {
        let on = who.main || who.own;
        let Some(path) = self.paths.1.as_ref().filter(|_| on) else {
            self.before.1 = self.xruns().1;
            self.capture = None;
            return Ok(());
        };
        if self.capture.is_none() {
            self.capture = Some(Pcm::open(path, Direction::Capture, CARD_RATE)?);
        }
        Ok(())
    }

    fn rest(&mut self) {
        self.before.0 = self.xruns().0;
        self.play = None;
    }

    fn resting(&self) -> bool {
        self.play.is_none()
    }

    fn there(&self) -> bool {
        self.paths.0.exists()
    }
}

#[cfg(test)]
pub mod fake {
    //! A card in memory for the engine tests.
    use super::{Device, Listen};
    use std::collections::VecDeque;
    use std::io;
    use std::sync::{Arc, Mutex};

    /// What the card was given and what it records next.
    #[derive(Default)]
    pub struct Card {
        /// Everything played (interleaved stereo).
        pub played: Vec<i16>,
        /// What the microphone delivers (interleaved stereo).
        pub mic: VecDeque<i16>,
        /// Samples the card takes per write at most (`None`: all).
        pub room: Option<usize>,
        /// The card is gone.
        pub gone: bool,
        /// The microphones that run now.
        pub listens: Listen,
        /// How often one was switched on.
        pub listened: u32,
        /// The output is stopped.
        pub rests: bool,
        /// How often it was.
        pub rested: u32,
    }

    /// The device end of a [`Card`].
    pub struct Fake(pub Arc<Mutex<Card>>);

    impl Fake {
        /// A fake card and the handle a test keeps.
        pub fn new() -> (Fake, Arc<Mutex<Card>>) {
            let card = Arc::new(Mutex::new(Card::default()));
            (Fake(card.clone()), card)
        }
    }

    impl Device for Fake {
        fn write(&mut self, samples: &[i16]) -> io::Result<usize> {
            let mut c = self.0.lock().unwrap();
            if c.gone {
                return Err(io::Error::from(io::ErrorKind::BrokenPipe));
            }
            c.rests = false;
            let take = c.room.map_or(samples.len(), |r| r.min(samples.len())) / 2 * 2;
            c.played.extend_from_slice(&samples[..take]);
            Ok(take)
        }

        fn read(&mut self, out: &mut [i16]) -> io::Result<usize> {
            let mut c = self.0.lock().unwrap();
            if c.gone {
                return Err(io::Error::from(io::ErrorKind::BrokenPipe));
            }
            let n = (out.len() / 2 * 2).min(c.mic.len() / 2 * 2);
            assert!(c.listens != Listen::default(), "read while it is off");
            for o in out.iter_mut().take(n) {
                *o = c.mic.pop_front().unwrap_or(0);
            }
            Ok(n)
        }

        fn listen(&mut self, who: Listen) -> io::Result<()> {
            let mut c = self.0.lock().unwrap();
            c.listened += u32::from(c.listens == Listen::default() && who != c.listens);
            c.listens = who;
            Ok(())
        }

        fn rest(&mut self) {
            let mut c = self.0.lock().unwrap();
            c.rested += 1;
            c.rests = true;
        }

        fn resting(&self) -> bool {
            self.0.lock().unwrap().rests
        }

        fn there(&self) -> bool {
            !self.0.lock().unwrap().gone
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_stand_in_for_the_card() {
        let d = std::env::temp_dir().join(format!("audiod-dev-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let (play, cap) = (d.join("play.raw"), d.join("cap.raw"));
        let mut dev = FileDevice::open(&play, &cap).unwrap();
        assert_eq!(dev.write(&[1, -2, 3, -4]).unwrap(), 4);
        assert_eq!(
            std::fs::read(&play).unwrap(),
            vec![1, 0, 254, 255, 3, 0, 252, 255]
        );
        let mut buf = [0i16; 8];
        assert_eq!(dev.read(&mut buf).unwrap(), 0, "no microphone file yet");
        let mut f = std::fs::File::create(&cap).unwrap();
        // three samples: the second frame is cut and waits for its second half
        f.write_all(&bytes_of(&[10, 20, 30])).unwrap();
        assert_eq!(dev.read(&mut buf).unwrap(), 2);
        assert_eq!(&buf[..2], &[10, 20]);
        f.write_all(&bytes_of(&[40, 50, 60])).unwrap();
        assert_eq!(dev.read(&mut buf).unwrap(), 4);
        assert_eq!(&buf[..4], &[30, 40, 50, 60]);
        assert_eq!(dev.read(&mut buf).unwrap(), 0);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_card_that_rests_is_closed_a_monitor_goes_on() {
        let d = std::env::temp_dir().join(format!("audiod-rest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        for (node, goes_on) in [("pcm", false), ("pcm-usb0", false), ("pcm-bild", true)] {
            let path = d.join(node);
            std::fs::write(&path, b"").unwrap();
            let mut card = NodeDevice::open(&path).unwrap();
            assert!(card.resting(), "{node}: nothing played yet");
            assert_eq!(card.write(&[1, 1]).unwrap(), 2);
            card.rest();
            assert_eq!(card.resting(), !goes_on, "{node}");
            // the next sound goes through what is open: here a file nobody else sees any more
            std::fs::remove_file(&path).unwrap();
            std::fs::write(&path, b"").unwrap();
            assert_eq!(card.write(&[2, 2]).unwrap(), 2);
            assert_eq!(std::fs::read(&path).unwrap().is_empty(), goes_on, "{node}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_missing_node_is_an_error_not_a_panic() {
        assert!(NodeDevice::open(Path::new("/nonexistent/ultar/pcm")).is_err());
    }
}
