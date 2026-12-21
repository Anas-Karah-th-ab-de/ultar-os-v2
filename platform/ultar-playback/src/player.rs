//! A player for one file: fetches it, then plays its sound and its pictures on two threads
//! that follow one clock. The page asks for the state and the newest picture; a byte on the
//! engine's wake pipe says that something changed.
//!
//! Moving in the file ([`Player::seek`]): the clock jumps, and each thread, when it next looks
//! up from its work, goes on from there (the sound at the packet, the pictures at the key
//! picture before it). The threads stay when the file has ended, so that it can be moved in
//! and played again.

use crate::audio::{AudioStream, Bytes};
use crate::clock::Clock;
use crate::sink::{pcm, Sink};
use crate::source::Source;
use crate::video::{VideoError, VideoStream};
use crate::{Picture, RATE};
use rustix::fd::OwnedFd;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// How far the sound is written ahead of the clock.
const AHEAD: Duration = Duration::from_millis(150);
/// A picture later than this is skipped (the decoder could not keep up).
const LATE: Duration = Duration::from_millis(250);
/// Longest nap while waiting.
const NAP: Duration = Duration::from_millis(10);

/// Where a player stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// Fetching the file: per mille done (`None`: size unknown).
    Loading(Option<u32>),
    /// Playing.
    Playing,
    /// Paused.
    Paused,
    /// Played to the end.
    Ended,
    /// The file did not come.
    FetchFailed(String),
    /// Nothing in it can be played (the format, named).
    Unsupported(String),
}

/// Fetches the file: gets the progress (per mille) to fill and the stop flag to honour;
/// gives the bytes and the media type.
pub type Fetch =
    Box<dyn FnOnce(&AtomicU32, &AtomicBool) -> Result<(Vec<u8>, String), String> + Send>;

/// What the threads have to know about moving in the file.
#[derive(Default)]
struct Ctl {
    /// Grows with every move; a thread that has seen an older one goes to `target`.
    seeks: u64,
    target: Duration,
    /// Threads that have not reached the end.
    running: usize,
    /// Threads in all (sound, pictures).
    streams: usize,
}

struct Shared {
    status: Mutex<Status>,
    picture: Mutex<Option<Arc<Picture>>>,
    serial: AtomicU64,
    progress: AtomicU32,
    clock: Clock,
    stop: AtomicBool,
    ctl: Mutex<Ctl>,
    length: Mutex<Option<Duration>>,
    source: Mutex<Option<(Source, String)>>,
    wake: Option<OwnedFd>,
    pcm: String,
    /// The volume of this stream in thousandths (1000: as the file is), on top of the system
    /// volume (`ultar-media` 9.7e, `media.volume`).
    gain: AtomicU32,
    /// Muted (`media.mute`): the stream goes on, silent.
    muted: AtomicBool,
}

/// The highest volume of a stream (thousandths): as the file is made.
pub const FULL: u32 = 1000;

/// `chunk` at `gain` thousandths (0: silence), without wrapping.
pub fn apply_gain(chunk: &[i16], gain: u32) -> Vec<i16> {
    if gain >= FULL {
        return chunk.to_vec();
    }
    chunk
        .iter()
        .map(|v| (i32::from(*v) * gain as i32 / FULL as i32) as i16)
        .collect()
}

/// What a thread finds when it looks up from its work.
enum Turn {
    Stop,
    Moved(Duration),
    On,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn frames(n: u64) -> Duration {
    Duration::from_secs_f64(n as f64 / f64::from(RATE))
}

impl Shared {
    fn set(&self, status: Status) {
        *lock(&self.status) = status;
        self.wake();
    }

    fn wake(&self) {
        if let Some(fd) = &self.wake {
            let _ = rustix::io::write(fd, &[1]);
        }
    }

    fn turn(&self, seen: &mut u64) -> Turn {
        if self.stop.load(Ordering::Relaxed) {
            return Turn::Stop;
        }
        let ctl = lock(&self.ctl);
        if ctl.seeks == *seen {
            return Turn::On;
        }
        *seen = ctl.seeks;
        Turn::Moved(ctl.target)
    }

    /// Waits until `at` is due on the clock (less `ahead`); `false` when stopped or moved.
    fn wait_for(&self, at: Duration, ahead: Duration, seen: u64) -> bool {
        loop {
            if self.stop.load(Ordering::Relaxed) || lock(&self.ctl).seeks != seen {
                return false;
            }
            let now = self.clock.now();
            if self.clock.running() && at <= now + ahead {
                return true;
            }
            let rest = if self.clock.running() {
                at.saturating_sub(now + ahead)
            } else {
                NAP
            };
            std::thread::sleep(rest.min(NAP));
        }
    }

    /// A thread reached the end; `false` when the file was moved in meanwhile (it goes on).
    fn finished(&self, seen: u64) -> bool {
        let mut ctl = lock(&self.ctl);
        if ctl.seeks != seen || self.stop.load(Ordering::Relaxed) {
            return false;
        }
        ctl.running = ctl.running.saturating_sub(1);
        if ctl.running == 0 {
            self.clock.pause();
            self.set(Status::Ended);
        }
        true
    }

    fn show(&self, picture: Picture) {
        *lock(&self.picture) = Some(Arc::new(picture));
        self.serial.fetch_add(1, Ordering::AcqRel);
        self.wake();
    }
}

/// Where the file comes from.
enum Origin {
    Fetch(Fetch),
    Ready(Source, String),
}

/// A playing (or loading) file.
pub struct Player {
    shared: Arc<Shared>,
}

impl Player {
    /// Fetches with `fetch` and plays; `wake` gets a byte on every change.
    pub fn start(fetch: Fetch, wake: Option<OwnedFd>) -> Player {
        Player::start_with(fetch, wake, &pcm().to_string_lossy())
    }

    /// As [`Player::start`] with another sound card node (tests).
    pub fn start_with(fetch: Fetch, wake: Option<OwnedFd>, pcm: &str) -> Player {
        Player::begin(Origin::Fetch(fetch), wake, pcm)
    }

    /// Plays `source` (an open file is read as it plays); `mime` helps to find the format.
    pub fn open(source: Source, mime: &str, wake: Option<OwnedFd>) -> Player {
        Player::open_with(source, mime, wake, &pcm().to_string_lossy())
    }

    /// As [`Player::open`] with another sound card node (tests).
    pub fn open_with(source: Source, mime: &str, wake: Option<OwnedFd>, pcm: &str) -> Player {
        Player::begin(Origin::Ready(source, mime.to_owned()), wake, pcm)
    }

    fn begin(origin: Origin, wake: Option<OwnedFd>, pcm: &str) -> Player {
        let shared = Arc::new(Shared {
            status: Mutex::new(Status::Loading(None)),
            picture: Mutex::new(None),
            serial: AtomicU64::new(0),
            progress: AtomicU32::new(u32::MAX),
            clock: Clock::default(),
            stop: AtomicBool::new(false),
            ctl: Mutex::new(Ctl::default()),
            length: Mutex::new(None),
            source: Mutex::new(None),
            wake,
            pcm: pcm.to_owned(),
            gain: AtomicU32::new(FULL),
            muted: AtomicBool::new(false),
        });
        let s = shared.clone();
        std::thread::spawn(move || load(&s, origin));
        Player { shared }
    }

    /// The same file again from the start, when it was fetched.
    pub fn replay(&self) -> Option<Player> {
        let (source, mime) = lock(&self.shared.source).clone()?;
        let wake = self.shared.wake.as_ref().and_then(|w| w.try_clone().ok());
        Some(Player::open_with(source, &mime, wake, &self.shared.pcm))
    }

    /// The volume of this stream, 0.0–1.0 of the file's own level (on top of the system
    /// volume); it applies to the sound written from now on.
    pub fn set_volume(&self, volume: f32) {
        let gain = (volume.clamp(0.0, 1.0) * FULL as f32).round() as u32;
        self.shared.gain.store(gain, Ordering::Relaxed);
    }

    /// The volume of this stream, 0.0–1.0.
    pub fn volume(&self) -> f32 {
        self.shared.gain.load(Ordering::Relaxed) as f32 / FULL as f32
    }

    /// Mutes or unmutes this stream (the volume is kept).
    pub fn set_muted(&self, muted: bool) {
        self.shared.muted.store(muted, Ordering::Relaxed);
    }

    /// `true` while this stream is muted.
    pub fn muted(&self) -> bool {
        self.shared.muted.load(Ordering::Relaxed)
    }

    /// Where it stands.
    pub fn status(&self) -> Status {
        let status = lock(&self.shared.status).clone();
        if let Status::Loading(_) = status {
            let p = self.shared.progress.load(Ordering::Relaxed);
            return Status::Loading((p <= 1000).then_some(p));
        }
        status
    }

    /// Pauses or plays on; an ended file plays again from the start.
    pub fn toggle(&self) {
        let status = self.status();
        match status {
            Status::Playing => {
                self.shared.clock.pause();
                self.shared.set(Status::Paused);
            }
            Status::Paused => {
                self.shared.clock.start();
                self.shared.set(Status::Playing);
            }
            Status::Ended => self.seek(Duration::ZERO),
            _ => {}
        }
    }

    /// Goes on at `to` (at most the length). A paused file stays paused and shows the picture
    /// there; an ended one plays again from there. Nothing happens while it loads or failed.
    pub fn seek(&self, to: Duration) {
        let s = &self.shared;
        let to = lock(&s.length).map_or(to, |length| to.min(length));
        let mut ctl = lock(&s.ctl);
        let status = lock(&s.status).clone();
        if !matches!(status, Status::Playing | Status::Paused | Status::Ended) {
            return;
        }
        ctl.seeks += 1;
        ctl.target = to;
        ctl.running = ctl.streams;
        s.clock.set(to);
        if status == Status::Ended {
            s.clock.start();
            s.set(Status::Playing);
        } else {
            s.wake();
        }
    }

    /// Time played and the length (when known).
    pub fn position(&self) -> (Duration, Option<Duration>) {
        (self.shared.clock.now(), *lock(&self.shared.length))
    }

    /// The newest picture and its number (it grows with every new picture).
    pub fn picture(&self) -> (u64, Option<Arc<Picture>>) {
        (
            self.shared.serial.load(Ordering::Acquire),
            lock(&self.shared.picture).clone(),
        )
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}

fn load(s: &Arc<Shared>, origin: Origin) {
    let (source, mime) = match origin {
        Origin::Ready(source, mime) => (source, mime),
        Origin::Fetch(fetch) => match fetch(&s.progress, &s.stop) {
            Ok((bytes, mime)) => (Source::Memory(Bytes(Arc::new(bytes))), mime),
            Err(e) => return s.set(Status::FetchFailed(e)),
        },
    };
    *lock(&s.source) = Some((source.clone(), mime.clone()));
    // the sound of an AVI file is not played (the camera records none): its pictures are
    // never mistaken for sound
    let audio = if crate::avi::is_avi(&source) {
        None
    } else {
        AudioStream::open(source.clone(), &mime).ok()
    };
    let video = match VideoStream::open(source) {
        Ok(v) => Some(v),
        Err(VideoError::Codec(name)) if audio.is_none() => return s.set(Status::Unsupported(name)),
        Err(_) => None,
    };
    if audio.is_none() && video.is_none() {
        let what = if mime.is_empty() {
            "?".to_owned()
        } else {
            mime
        };
        return s.set(Status::Unsupported(what));
    }
    let sound = audio.as_ref().and_then(AudioStream::duration);
    let pictures = video.as_ref().and_then(VideoStream::duration);
    *lock(&s.length) = sound.max(pictures);
    {
        let mut ctl = lock(&s.ctl);
        ctl.streams = usize::from(audio.is_some()) + usize::from(video.is_some());
        ctl.running = ctl.streams;
    }
    if let Some(a) = audio {
        let s = s.clone();
        std::thread::spawn(move || play_sound(&s, a));
    }
    if let Some(v) = video {
        let s = s.clone();
        std::thread::spawn(move || show_pictures(&s, v));
    }
    s.clock.start();
    s.set(Status::Playing);
}

/// Writes `chunk` to the card; `false` when stopped or moved meanwhile.
fn write(s: &Shared, sink: &mut Sink, chunk: &[i16], seen: u64) -> bool {
    let gain = if s.muted.load(Ordering::Relaxed) {
        0
    } else {
        s.gain.load(Ordering::Relaxed)
    };
    let bytes: Vec<u8> = apply_gain(chunk, gain)
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    let mut rest = &bytes[..];
    while !rest.is_empty() {
        if s.stop.load(Ordering::Relaxed) || lock(&s.ctl).seeks != seen {
            return false;
        }
        let took = sink.offer(rest);
        rest = &rest[took..];
        if took == 0 {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    true
}

fn play_sound(s: &Shared, mut audio: AudioStream) {
    let mut sink = Sink::open(Path::new(&s.pcm));
    // `base`: where the sound read since the last move starts; `written`: frames since then;
    // `skip`: frames of the first packet that lie before the place moved to
    let (mut seen, mut base, mut written, mut skip) = (0u64, Duration::ZERO, 0u64, 0u64);
    let mut ended = false;
    loop {
        match s.turn(&mut seen) {
            Turn::Stop => return,
            Turn::Moved(to) => {
                base = audio.seek(to).unwrap_or(to).min(to);
                skip = ((to - base).as_secs_f64() * f64::from(RATE)) as u64;
                (written, ended) = (0, false);
            }
            Turn::On => {}
        }
        if ended {
            std::thread::sleep(NAP);
            continue;
        }
        let Some(chunk) = audio.next_chunk() else {
            // the last sound written is still playing: it ends when the clock gets there
            if s.wait_for(base + frames(written), Duration::ZERO, seen) {
                ended = s.finished(seen);
            }
            continue;
        };
        let drop = skip.min(chunk.len() as u64 / 2);
        skip -= drop;
        written += drop;
        let chunk = &chunk[drop as usize * 2..];
        if !s.wait_for(base + frames(written), AHEAD, seen) || !write(s, &mut sink, chunk, seen) {
            continue;
        }
        written += chunk.len() as u64 / 2;
    }
}

fn show_pictures(s: &Shared, mut video: VideoStream) {
    // `still`: after a move the first picture at the new place is shown at once, also paused
    let (mut seen, mut ended, mut still) = (0u64, false, false);
    loop {
        match s.turn(&mut seen) {
            Turn::Stop => return,
            Turn::Moved(to) => {
                video.seek(to);
                (ended, still) = (false, true);
            }
            Turn::On => {}
        }
        if ended {
            std::thread::sleep(NAP);
            continue;
        }
        let Some((at, picture)) = video.next_picture() else {
            ended = s.finished(seen);
            continue;
        };
        let now = s.clock.now();
        if now > at + LATE || (still && now > at) {
            continue; // before the place moved to, or the decoder could not keep up
        }
        if still {
            still = false;
            s.show(picture.clone());
        }
        if s.wait_for(at, Duration::ZERO, seen) {
            s.show(picture);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use std::time::Instant;

    fn until(p: &Player, done: impl Fn(&Status) -> bool) -> Status {
        let start = Instant::now();
        loop {
            let st = p.status();
            if done(&st) || start.elapsed() > Duration::from_secs(20) {
                return st;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn given(bytes: Vec<u8>, mime: &str) -> Fetch {
        let mime = mime.to_owned();
        Box::new(move |_, _| Ok((bytes, mime)))
    }

    #[test]
    fn a_sound_file_plays_pauses_and_ends() {
        let wav = crate::fixtures::wav(22_050, 0.3);
        let p = Player::start_with(given(wav, "audio/wav"), None, "/nonexistent");
        assert_eq!(until(&p, |s| *s == Status::Playing), Status::Playing);
        p.toggle();
        assert_eq!(p.status(), Status::Paused);
        let t = p.position().0;
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(p.position().0, t, "the clock stands");
        p.toggle();
        assert_eq!(until(&p, |s| *s == Status::Ended), Status::Ended);
        assert!(p.position().0 >= Duration::from_millis(290));
        let again = p.replay().unwrap();
        assert_eq!(
            until(&again, |s| *s == Status::Playing || *s == Status::Ended),
            Status::Playing
        );
    }

    #[test]
    fn a_video_shows_its_pictures() {
        let mp4 = crate::fixtures::mp4_file(8);
        let p = Player::start_with(given(mp4, "video/mp4"), None, "/nonexistent");
        assert_eq!(until(&p, |s| *s == Status::Ended), Status::Ended);
        let (serial, picture) = p.picture();
        assert!(serial >= 6, "{serial}");
        assert_eq!(picture.unwrap().width, 64);
    }

    #[test]
    fn failures_are_named() {
        let p = Player::start_with(given(b"<html>".to_vec(), "text/html"), None, "/x");
        assert_eq!(
            until(&p, |s| matches!(s, Status::Unsupported(_))),
            Status::Unsupported("text/html".into())
        );
        let f: Fetch = Box::new(|_, _| Err("offline".into()));
        let p = Player::start_with(f, None, "/x");
        assert_eq!(
            until(&p, |s| matches!(s, Status::FetchFailed(_))),
            Status::FetchFailed("offline".into())
        );
    }

    #[test]
    fn a_file_is_moved_in_while_paused_and_after_its_end() {
        let source = Source::Memory(Bytes(Arc::new(crate::fixtures::mp4_file(25))));
        let p = Player::open_with(source, "video/mp4", None, "/nonexistent");
        assert_eq!(until(&p, |s| *s == Status::Playing), Status::Playing);
        assert_eq!(p.position().1, Some(Duration::from_secs(1)));
        p.toggle();
        let before = p.picture().0;
        p.seek(Duration::from_millis(600));
        assert_eq!(p.status(), Status::Paused);
        assert_eq!(p.position().0, Duration::from_millis(600));
        // the picture there is shown although the clock stands
        let start = Instant::now();
        while p.picture().0 == before && start.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(p.picture().0 > before);
        p.toggle();
        assert_eq!(until(&p, |s| *s == Status::Ended), Status::Ended);
        // behind the end is the end; an ended file plays again from where it is moved to
        p.seek(Duration::from_secs(60));
        assert_eq!(p.status(), Status::Playing);
        assert_eq!(until(&p, |s| *s == Status::Ended), Status::Ended);
        p.toggle();
        assert_eq!(p.status(), Status::Playing);
        assert!(p.position().0 < Duration::from_millis(500));
    }

    #[test]
    fn a_sound_file_on_the_disk_is_played_from_the_file() {
        let path = std::env::temp_dir().join(format!("ultar-player-{}.wav", std::process::id()));
        std::fs::write(&path, crate::fixtures::wav(48_000, 1.0)).unwrap();
        let source = Source::file(std::fs::File::open(&path).unwrap()).unwrap();
        std::fs::remove_file(&path).unwrap();
        let p = Player::open_with(source, "", None, "/nonexistent");
        assert_eq!(until(&p, |s| *s == Status::Playing), Status::Playing);
        p.seek(Duration::from_millis(800));
        assert_eq!(until(&p, |s| *s == Status::Ended), Status::Ended);
        let at = p.position().0;
        assert!(
            at >= Duration::from_millis(990) && at < Duration::from_millis(1300),
            "{at:?}"
        );
    }

    #[test]
    fn the_volume_of_a_stream_scales_its_sound() {
        assert_eq!(
            apply_gain(&[1000, -1000, i16::MAX], FULL),
            [1000, -1000, i16::MAX]
        );
        assert_eq!(
            apply_gain(&[1000, -1000, i16::MIN], 500),
            [500, -500, i16::MIN / 2]
        );
        assert_eq!(apply_gain(&[1000, -1000], 0), [0, 0]);
        // the sound that reaches the server is the scaled one
        let dir = std::env::temp_dir().join(format!("ultar-gain-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("app.sock");
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            use std::io::{Read, Write};
            let (mut s, _) = listener.accept().unwrap();
            let mut hello = [0u8; ultar_audio_stream::HELLO_LEN];
            s.read_exact(&mut hello).unwrap();
            s.write_all(&ultar_audio_stream::Status::Ok.encode())
                .unwrap();
            let mut pcm = Vec::new();
            let _ = s.read_to_end(&mut pcm);
            pcm
        });
        let wav = crate::fixtures::wav(48_000, 1.0);
        let p = Player::start_with(
            given(wav.clone(), "audio/wav"),
            None,
            &path.to_string_lossy(),
        );
        p.set_volume(0.25);
        assert_eq!(p.volume(), 0.25);
        p.set_muted(true);
        assert!(p.muted());
        assert_eq!(until(&p, |s| *s == Status::Ended), Status::Ended);
        drop(p);
        let pcm = server.join().unwrap();
        // what the server took after the first 200 ms ahead of the clock is silence
        let after = 48_000 * 2 * 2 * 6 / 10;
        assert!(pcm.len() > after, "{}", pcm.len());
        assert!(
            pcm[after..].iter().all(|b| *b == 0),
            "muted: only silence reached the server"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
