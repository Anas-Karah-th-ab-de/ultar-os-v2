//! What the camera window does: look at the camera, take photos, record, scan, read codes
//! (`app_input.rs` answers the buttons, the pointer, fingers and keys).

use crate::app::{CameraApp, Mode, Notice, Recording, MAX_PAGES};
use crate::frame::Frame;
use crate::pdf::Page;
use crate::scan::{self, Tone};
use crate::source::Fault;
use crate::timer::{self, Figures, Timer};
use crate::video::Recorder;
use crate::zoom::Zoom;
use crate::{code, store};
use std::path::Path;
use std::time::Instant;
use ultar_ui::ui::UiError;

/// Quality of the JPEG of a scanned page.
const PAGE_QUALITY: u8 = 85;
/// The sheet and codes are searched in every n-th picture.
const SEARCH_EVERY: u64 = 4;

/// A picture of the camera on its way to the window and into the film.
struct Taken {
    jpeg: Vec<u8>,
    /// The part that is shown, when it had to be made already.
    frame: Option<Frame>,
}

impl CameraApp {
    /// Looks at the camera: the newest picture is shown, a running recording gets every
    /// picture, the sheet or a code is searched. What builds the window anew waits for the
    /// person's hand, the pictures and the film do not.
    pub fn poll(&mut self, now: Instant) -> Result<(), UiError> {
        self.hear();
        self.still_rests(now)?;
        if !self.ui.is_busy() {
            self.show_news()?;
            self.mic_answered(now)?;
            self.text_came()?;
            self.count_cameras()?;
        }
        if self.source.is_none() {
            return Ok(());
        }
        let Ok(newest) = self.pictures() else {
            return self.stop_recording(now);
        };
        if self.rec.as_ref().is_some_and(|r| r.recorder.full()) {
            return self.stop_recording(now);
        }
        self.tick(now)?;
        self.count_down(now)?;
        let Some(Taken { jpeg, frame }) = newest else {
            return self.ended(now);
        };
        let zoom = self.set.zoom;
        let frame = frame.or_else(|| Frame::from_jpeg(&jpeg).map(|f| zoom.of(f)));
        let Some(frame) = frame else {
            return Ok(());
        };
        self.live.seen += 1;
        if self.live.seen % SEARCH_EVERY == 1 {
            self.search(&frame)?;
        }
        self.live.frame = Some(frame);
        self.live.jpeg = jpeg;
        self.redraw()
    }

    /// The pictures that waited: a running recording gets every one, the newest is shown.
    /// `Err`: the film cannot be written.
    fn pictures(&mut self) -> std::io::Result<Option<Taken>> {
        let mut newest = None;
        // pictures that queued up are not shown: only the newest is worth it
        for _ in 0..8 {
            let Some(jpeg) = self.source.as_mut().and_then(|s| s.take()) else {
                break;
            };
            let mut taken = Taken { jpeg, frame: None };
            if let Some(rec) = self.rec.as_mut() {
                match self.set.zoom {
                    Zoom::One => rec.recorder.frame(&taken.jpeg)?,
                    zoom => {
                        let frame = Frame::from_jpeg(&taken.jpeg).map(|f| zoom.of(f));
                        let kept = frame.as_ref().and_then(|f| zoom.kept(&taken.jpeg, f));
                        // a damaged picture is left out of the film
                        if let Some(part) = kept {
                            rec.recorder.frame(&part)?;
                        }
                        taken.frame = frame;
                    }
                }
            }
            newest = Some(taken);
        }
        Ok(newest)
    }

    /// A camera was plugged in or unplugged: the button to the next one comes or goes.
    fn count_cameras(&mut self) -> Result<(), UiError> {
        let count = self.source.as_ref().map_or(0, |s| s.cameras());
        let before = std::mem::replace(&mut self.set.cameras, count);
        if (before > 1) != (count > 1) && !self.shots.open {
            return self.rebuild();
        }
        Ok(())
    }

    /// What belongs to the picture shown so far is forgotten: another camera, another part of the
    /// picture or another tab follows.
    pub(crate) fn forget(&mut self) {
        self.live.quad = None;
        self.live.manual = false;
        self.live.grab = None;
        self.live.code = None;
        self.live.ask = false;
        self.live.seen = 0;
    }

    /// The next camera. It is opened while the one in use still runs: a permission for "only this
    /// time" lasts as long as the app looks, and when the other gives no picture this one goes on.
    pub(crate) fn next_camera(&mut self) -> Result<(), UiError> {
        if self.rec.is_some() || self.set.due.is_some() || self.set.cameras < 2 {
            return Ok(());
        }
        let next = (self.set.camera + 1) % self.set.cameras;
        match (self.opener)(next) {
            Ok(source) => {
                self.source = Some(source);
                self.set.camera = next;
                self.live.frame = None;
                self.live.jpeg.clear();
                self.forget();
                self.say(Notice::Ready)
            }
            Err(_) => self.say(Notice::NoSwitch),
        }
    }

    /// Opens the camera in use again; when it is one of several and gone, the first.
    fn open_again(&mut self) -> Result<(), Fault> {
        let mut opened = (self.opener)(self.set.camera);
        if self.set.camera > 0 && matches!(opened, Err(Fault::Missing)) {
            self.set.camera = 0;
            opened = (self.opener)(0);
        }
        self.source = Some(opened?);
        Ok(())
    }

    /// No picture came: when the stream ended (camera unplugged, permission taken back, service
    /// gone) a running recording is completed and the window says why, with "Try again" – the
    /// last picture does not stay on the screen as if it were live. When one of several cameras
    /// was unplugged, the first goes on.
    fn ended(&mut self, now: Instant) -> Result<(), UiError> {
        let Some(mut fault) = self.source.as_mut().and_then(|s| s.ended()) else {
            return Ok(());
        };
        self.set.due = None;
        // a recording that ran is completed and named on the notice line
        let notice = if self.rec.is_some() {
            self.stop_recording(now)?;
            self.notice.clone()
        } else {
            Notice::Ready
        };
        self.source = None;
        self.live.frame = None;
        self.live.jpeg.clear();
        self.live.quad = None;
        self.live.code = None;
        if self.set.camera > 0 && fault == Fault::Missing {
            match self.open_again() {
                Ok(()) => return self.say(notice),
                Err(other) => fault = other,
            }
        }
        self.fault = Some(fault);
        self.say(notice)
    }

    /// The sheet (unless its outline was set by hand) or a code in the picture.
    fn search(&mut self, frame: &Frame) -> Result<(), UiError> {
        match self.mode {
            Mode::Document if !self.live.manual => self.live.quad = scan::detect(frame),
            // not while the person is asked about the one before, or presses one of its buttons
            Mode::Code if !self.live.ask && !self.ui.is_busy() => {
                let found = code::read(frame);
                // a code stays shown after it left the picture, until another is read
                if found.is_some() && found != self.live.code {
                    self.live.code = found;
                    return self.say(Notice::Ready);
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// The seconds of a running recording on the notice line.
    fn tick(&mut self, now: Instant) -> Result<(), UiError> {
        let Some(rec) = self.rec.as_ref() else {
            return Ok(());
        };
        let secs = now.saturating_duration_since(rec.since).as_secs();
        self.count(Notice::Recording(secs))
    }

    /// A number on the notice line that changes while something runs: only the line is written
    /// again.
    fn count(&mut self, notice: Notice) -> Result<(), UiError> {
        if self.notice != notice {
            self.notice = notice;
            if let Some(note) = self.nodes.note {
                let label = self.notice_label();
                self.ui.set_label(note, label)?;
            }
        }
        Ok(())
    }

    /// The self-timer runs: the seconds left, and the photo when there are none.
    fn count_down(&mut self, now: Instant) -> Result<(), UiError> {
        let Some((due, wall)) = self.set.due else {
            return Ok(());
        };
        match timer::seconds_to(due, now) {
            // (it may be the button that stops the timer)
            0 if self.ui.is_held() => Ok(()),
            0 => {
                self.set.due = None;
                self.take_photo(wall + self.set.timer.seconds())
            }
            rest => self.count(Notice::Counting(rest)),
        }
    }

    /// The self-timer is stopped before the photo.
    pub(crate) fn stop_timer(&mut self) -> Result<(), UiError> {
        match self.set.due.take() {
            Some(_) => self.say(Notice::Ready),
            None => Ok(()),
        }
    }

    pub(crate) fn say(&mut self, notice: Notice) -> Result<(), UiError> {
        self.shots.kept |= matches!(notice, Notice::Saved(_));
        self.notice = notice;
        self.shots.late.want();
        self.show_news()
    }

    /// Builds the window anew once it is out of date and nothing is held.
    fn show_news(&mut self) -> Result<(), UiError> {
        if !self.shots.late.take(&self.ui) {
            return Ok(());
        }
        if std::mem::take(&mut self.shots.kept) {
            // the new shot is the newest in the bar
            self.shots.refresh(&self.places, false);
        }
        self.rebuild()
    }

    /// Saves and names the outcome for the notice line.
    pub(crate) fn keep(dir: Option<&Path>, stem: &str, ext: &str, data: &[u8]) -> Notice {
        let Some(dir) = dir else {
            return Notice::NoPlace;
        };
        match store::save(dir, stem, ext, data) {
            Ok(path) => Notice::Saved(name_of(&path)),
            Err(_) => Notice::Failed,
        }
    }

    /// "Record": with a way to ask for the microphone that has not been refused, the question
    /// goes first (on its own thread) and the recording starts with its answer; otherwise at once,
    /// without sound.
    fn begin_recording(&mut self, wall: u64, now: Instant) -> Result<(), UiError> {
        if self.mic.asking.is_some() {
            return Ok(());
        }
        match self.mic.ask.as_ref().filter(|_| !self.mic.refused) {
            Some(ask) => {
                self.mic.asking = Some(crate::mic::Asking::start(ask, wall));
                self.say(Notice::AskingMic)
            }
            None => self.start_recording(wall, now, None),
        }
    }

    /// The answer about the microphone came: the recording starts (unless the person left the
    /// video tab meanwhile).
    fn mic_answered(&mut self, now: Instant) -> Result<(), UiError> {
        let Some(answer) = self
            .mic
            .asking
            .as_ref()
            .and_then(crate::mic::Asking::answer)
        else {
            return Ok(());
        };
        let wall = self.mic.asking.take().map_or(0, |a| a.wall);
        self.mic.refused |= answer.is_none();
        if self.mode != Mode::Video || self.rec.is_some() {
            return self.say(Notice::Ready);
        }
        self.start_recording(wall, now, answer)
    }

    /// Takes the microphone's sound of a running recording; a stream that ends leaves the
    /// video silent from there on.
    fn hear(&mut self) {
        let Some(rec) = self.rec.as_mut() else {
            return;
        };
        let Some(mic) = rec.mic.as_mut() else {
            return;
        };
        let mut samples = Vec::new();
        let alive = mic.pull(&mut samples);
        if rec.recorder.sound(&samples).is_err() || !alive {
            rec.mic = None;
        }
    }

    /// Starts a recording into the videos folder, with the sound of `mic` if there is one.
    fn start_recording(
        &mut self,
        wall: u64,
        now: Instant,
        mic: Option<Box<dyn crate::mic::Mic>>,
    ) -> Result<(), UiError> {
        let Some(frame) = self.live.frame.as_ref() else {
            return self.say(Notice::Ready);
        };
        let Some(dir) = self.places.videos.clone() else {
            return self.say(Notice::NoPlace);
        };
        let stem = format!("Video_{}", store::stamp(store::local(wall)));
        let opened = store::fresh(&dir, &stem, "avi").and_then(|(part, path)| {
            let file = std::fs::File::create(&part)?;
            let recorder = match mic {
                Some(_) => Recorder::with_sound(file, frame.w, frame.h, crate::mic::SOUND)?,
                None => Recorder::new(file, frame.w, frame.h)?,
            };
            Ok(Recording {
                recorder,
                part,
                path,
                since: now,
                mic,
            })
        });
        match opened {
            Ok(rec) => {
                self.rec = Some(rec);
                self.say(Notice::Recording(0))
            }
            Err(_) => self.say(Notice::Failed),
        }
    }

    /// Ends a running recording: the file gets its index and its name.
    pub fn stop_recording(&mut self, now: Instant) -> Result<(), UiError> {
        // the last of the sound before the file is closed
        self.hear();
        let Some(rec) = self.rec.take() else {
            return Ok(());
        };
        let micros = now.saturating_duration_since(rec.since).as_micros();
        let empty = rec.recorder.frames() == 0;
        let done = (rec.recorder.finish(micros as u64))
            .and_then(|file| file.sync_all())
            .and_then(|()| std::fs::rename(&rec.part, &rec.path));
        let notice = match done {
            Ok(()) if empty => {
                // nothing was recorded: no empty file is left behind
                let _ = std::fs::remove_file(&rec.path);
                Notice::Ready
            }
            Ok(()) => Notice::Saved(name_of(&rec.path)),
            Err(_) => {
                let _ = std::fs::remove_file(&rec.part);
                Notice::Failed
            }
        };
        self.say(notice)
    }

    /// One more page of the document from the newest picture.
    fn scan_page(&mut self) -> Notice {
        let Some(frame) = self.live.frame.as_ref() else {
            return Notice::Ready;
        };
        if self.doc.pages.len() >= MAX_PAGES {
            return Notice::Full;
        }
        let page = scan::page(frame, self.live.quad, self.set.tone);
        let gray = self.set.tone != Tone::Color;
        let Some(jpeg) = page.to_jpeg(PAGE_QUALITY, gray) else {
            return Notice::Failed;
        };
        self.doc.pages.push(Page {
            w: page.w,
            h: page.h,
            jpeg,
            gray,
            text: None,
        });
        Notice::Page(self.doc.pages.len())
    }

    /// Stores what the camera shows now: its own picture, or the part of it that is shown.
    fn take_photo(&mut self, wall: u64) -> Result<(), UiError> {
        let Some(frame) = self.live.frame.as_ref() else {
            return self.say(Notice::Ready);
        };
        let stem = format!("Foto_{}", store::stamp(store::local(wall)));
        let notice = match self.set.zoom.kept(&self.live.jpeg, frame) {
            Some(jpeg) => Self::keep(self.places.photos.as_deref(), &stem, "jpg", &jpeg),
            None => Notice::Failed,
        };
        self.say(notice)
    }

    /// The round button: a photo (or the self-timer before it, and pressed again its end), start
    /// or stop of a recording, or one more page. `wall`: seconds since 1970 (for the file's
    /// name).
    pub fn shoot(&mut self, wall: u64, now: Instant) -> Result<(), UiError> {
        if self.live.frame.is_none() || self.waits() {
            return Ok(());
        }
        let notice = match self.mode {
            Mode::Photo if self.set.due.is_some() => return self.stop_timer(),
            Mode::Photo if self.set.timer == Timer::Off => return self.take_photo(wall),
            Mode::Photo => {
                self.set.due = Some((timer::due(self.set.timer, now), wall));
                if self.set.figures.is_none() {
                    self.set.figures = Figures::load();
                }
                Notice::Counting(self.set.timer.seconds())
            }
            Mode::Video if self.rec.is_some() => return self.stop_recording(now),
            Mode::Video => return self.begin_recording(wall, now),
            Mode::Document => self.scan_page(),
            Mode::Code => return Ok(()),
        };
        self.say(notice)
    }

    /// Tries the camera again.
    pub fn retry(&mut self) -> Result<(), UiError> {
        self.fault = self.open_again().err();
        self.rebuild()
    }

    pub(crate) fn set_mode(&mut self, mode: Mode, now: Instant) -> Result<(), UiError> {
        if mode == self.mode {
            return Ok(());
        }
        // leaving the video tab ends the recording, leaving the photos the self-timer
        self.stop_recording(now)?;
        self.set.due = None;
        self.mode = mode;
        self.forget();
        self.say(Notice::Ready)
    }

    /// Another part of the picture is shown (a film keeps the one it began with).
    pub(crate) fn set_zoom(&mut self, zoom: Zoom) -> Result<(), UiError> {
        if zoom == self.set.zoom || self.rec.is_some() || self.shots.open || self.asks() {
            return Ok(());
        }
        self.set.zoom = zoom;
        self.forget();
        self.rebuild()
    }
}

/// The file name of a path, for the notice line.
fn name_of(path: &Path) -> String {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    name.unwrap_or_default()
}
