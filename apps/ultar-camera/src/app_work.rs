//! What the camera window does: look at the camera, take photos, record, scan, read codes,
//! and answer the pointer, the keys and the buttons.

use crate::app::{CameraApp, Mode, Notice, Recording, Wish, MAX_PAGES};
use crate::frame::{self, Frame};
use crate::pdf::{self, Page};
use crate::scan::{self, Tone};
use crate::video::Recorder;
use crate::{code, corners, store};
use std::path::Path;
use std::time::Instant;
use ultar_ui::event::{Action, ActionKind, Event, Key, PointerButton};
use ultar_ui::ui::UiError;
use ultar_ui::Point;

/// Quality of the JPEG of a scanned page.
const PAGE_QUALITY: u8 = 85;
/// The sheet and codes are searched in every n-th picture.
const SEARCH_EVERY: u64 = 4;
/// How near (pixels of the window) the pointer must be to grab a corner.
const REACH: f32 = 28.0;

impl CameraApp {
    /// Looks at the camera: the newest picture is shown, a running recording gets every
    /// picture, the sheet or a code is searched.
    pub fn poll(&mut self, now: Instant) -> Result<(), UiError> {
        self.mic_answered(now)?;
        self.hear();
        let Some(source) = self.source.as_mut() else {
            return Ok(());
        };
        let mut newest = None;
        let mut broken = false;
        // pictures that queued up are not shown: only the newest is worth it
        for _ in 0..8 {
            let Some(jpeg) = source.take() else { break };
            if let Some(rec) = self.rec.as_mut() {
                broken |= rec.recorder.frame(&jpeg).is_err();
            }
            newest = Some(jpeg);
        }
        if broken || self.rec.as_ref().is_some_and(|r| r.recorder.full()) {
            return self.stop_recording(now);
        }
        self.tick(now)?;
        let Some(jpeg) = newest else {
            return self.ended(now);
        };
        let Some(frame) = Frame::from_jpeg(&jpeg) else {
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

    /// No picture came: when the stream ended (camera unplugged, permission taken back, service
    /// gone) a running recording is completed and the window says why, with "Try again" – the
    /// last picture does not stay on the screen as if it were live.
    fn ended(&mut self, now: Instant) -> Result<(), UiError> {
        let Some(fault) = self.source.as_mut().and_then(|s| s.ended()) else {
            return Ok(());
        };
        // a recording that ran is completed and named on the notice line
        let notice = if self.rec.is_some() {
            self.stop_recording(now)?;
            self.notice.clone()
        } else {
            Notice::Ready
        };
        self.source = None;
        self.fault = Some(fault);
        self.live.frame = None;
        self.live.jpeg.clear();
        self.live.quad = None;
        self.live.code = None;
        self.say(notice)
    }

    /// The sheet (unless its outline was set by hand) or a code in the picture.
    fn search(&mut self, frame: &Frame) -> Result<(), UiError> {
        match self.mode {
            Mode::Document if !self.live.manual => self.live.quad = scan::detect(frame),
            Mode::Code => {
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
        if self.notice != Notice::Recording(secs) {
            self.notice = Notice::Recording(secs);
            if let Some(note) = self.nodes.note {
                let label = self.notice_label();
                self.ui.set_label(note, label)?;
            }
        }
        Ok(())
    }

    pub(crate) fn say(&mut self, notice: Notice) -> Result<(), UiError> {
        if matches!(notice, Notice::Saved(_)) {
            // the new shot is the newest in the bar
            self.shots.refresh(&self.places, false);
        }
        self.notice = notice;
        self.rebuild()
    }

    /// Saves and names the outcome for the notice line.
    fn keep(dir: Option<&Path>, stem: &str, ext: &str, data: &[u8]) -> Notice {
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
        let stem = format!("Video_{}", store::stamp(wall));
        let opened = store::fresh(&dir, &stem, "avi").and_then(|(part, path)| {
            let file = std::fs::File::create(&part)?;
            let recorder = match mic {
                Some(_) => {
                    let (rate, channels) = (crate::mic::RATE, crate::mic::CHANNELS);
                    Recorder::with_sound(file, frame.w, frame.h, rate, channels)?
                }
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
        if self.pages.len() >= MAX_PAGES {
            return Notice::Full;
        }
        let page = scan::page(frame, self.live.quad, self.tone);
        let gray = self.tone != Tone::Color;
        let Some(jpeg) = page.to_jpeg(PAGE_QUALITY, gray) else {
            return Notice::Failed;
        };
        self.pages.push(Page {
            w: page.w,
            h: page.h,
            jpeg,
            gray,
        });
        Notice::Page(self.pages.len())
    }

    /// The main button: a photo, start or stop of a recording, or one more page. `wall`:
    /// seconds since 1970 (for the file's name).
    pub fn shoot(&mut self, wall: u64, now: Instant) -> Result<(), UiError> {
        if self.live.frame.is_none() {
            return Ok(());
        }
        let notice = match self.mode {
            Mode::Photo => {
                let stem = format!("Foto_{}", store::stamp(wall));
                Self::keep(self.places.photos.as_deref(), &stem, "jpg", &self.live.jpeg)
            }
            Mode::Video if self.rec.is_some() => return self.stop_recording(now),
            Mode::Video => return self.begin_recording(wall, now),
            Mode::Document => self.scan_page(),
            Mode::Code => return Ok(()),
        };
        self.say(notice)
    }

    /// Writes the scanned pages into one PDF; the document starts empty again when it is saved.
    pub fn finish(&mut self, wall: u64) -> Result<(), UiError> {
        let Some(file) = pdf::write(&self.pages) else {
            return Ok(());
        };
        let stem = format!("Scan_{}", store::stamp(wall));
        let notice = Self::keep(self.places.scans.as_deref(), &stem, "pdf", &file);
        if matches!(notice, Notice::Saved(_)) {
            self.pages.clear();
        }
        self.say(notice)
    }

    /// Tries the camera again.
    pub fn retry(&mut self) -> Result<(), UiError> {
        match (self.opener)() {
            Ok(source) => {
                self.source = Some(source);
                self.fault = None;
            }
            Err(fault) => self.fault = Some(fault),
        }
        self.rebuild()
    }

    fn set_mode(&mut self, mode: Mode, now: Instant) -> Result<(), UiError> {
        if mode == self.mode {
            return Ok(());
        }
        // leaving the video tab ends the recording
        self.stop_recording(now)?;
        self.mode = mode;
        self.live.quad = None;
        self.live.manual = false;
        self.live.grab = None;
        self.live.code = None;
        self.live.seen = 0;
        self.say(Notice::Ready)
    }

    /// The window's actions.
    pub fn actions(
        &mut self,
        actions: Vec<Action>,
        wall: u64,
        now: Instant,
    ) -> Result<(), UiError> {
        for a in actions {
            if self.gallery_action(&a)? {
                continue;
            }
            let at = Some(a.node);
            match a.kind {
                ActionKind::Selected(i) if at == self.nodes.mode => {
                    let mode = Mode::ALL.get(i).copied().unwrap_or_default();
                    self.set_mode(mode, now)?;
                }
                ActionKind::Selected(i) if at == self.nodes.tone => {
                    self.tone = Tone::ALL.get(i).copied().unwrap_or_default();
                }
                ActionKind::Activated if at == self.nodes.shoot => self.shoot(wall, now)?,
                ActionKind::Activated if at == self.nodes.finish => self.finish(wall)?,
                ActionKind::Activated if at == self.nodes.discard => {
                    self.pages.clear();
                    self.say(Notice::Ready)?;
                }
                ActionKind::Activated if at == self.nodes.auto => {
                    self.live.manual = false;
                    self.live.quad = None;
                    // the next picture is searched at once
                    self.live.seen = 0;
                    self.say(Notice::Ready)?;
                }
                ActionKind::Activated if at == self.nodes.copy => {
                    if let Some(code) = self.live.code.as_ref() {
                        self.wish = Some(Wish::Copy(code.text.clone()));
                        self.say(Notice::Copied)?;
                    }
                }
                ActionKind::Activated if at == self.nodes.pair => {
                    let join = self.live.code.as_ref().and_then(|c| c.pairing());
                    if let Some(join) = join {
                        // Settings ask the person before anything is paired
                        self.wish = Some(Wish::Open {
                            app: crate::app::SETTINGS,
                            uri: join.link(),
                        });
                        self.say(Notice::Pairing(crate::app::spaced(&join.code)))?;
                    }
                }
                ActionKind::Activated if at == self.nodes.retry => self.retry()?,
                _ => {}
            }
        }
        Ok(())
    }

    /// Keys the tree did not take: Space and Enter are the main button.
    pub fn key(&mut self, event: Event, wall: u64, now: Instant) -> Result<(), UiError> {
        if self.shots.open {
            // Escape returns to the camera; nothing is taken while the gallery shows
            if let Event::Key {
                key: Key::Escape, ..
            } = event
            {
                self.show_gallery(false)?;
            }
            return Ok(());
        }
        if let Event::Key {
            key: Key::Space | Key::Enter,
            ..
        } = event
        {
            self.shoot(wall, now)?;
        }
        Ok(())
    }

    /// The place in the camera's picture under a point of the window, and how many pixels of
    /// the picture one pixel of the window covers.
    fn in_picture(&mut self, pos: Point) -> Option<((f32, f32), f32)> {
        let (x, y, w, h) = self.place()?;
        let scale = self.ui.env().scale;
        let frame = self.live.frame.as_ref()?;
        let fit = frame::fit((frame.w, frame.h), (w, h));
        let per = frame.w as f32 / fit.w.max(1) as f32;
        let px = ((pos.x - x) * scale - fit.x as f32) * per;
        let py = ((pos.y - y) * scale - fit.y as f32) * per;
        Some(((px, py), per))
    }

    /// The pointer over the picture: in the document tab a corner of the outline is grabbed
    /// and dragged.
    pub fn pointer(&mut self, event: Event) -> Result<(), UiError> {
        if let Event::PointerUp {
            pos,
            button: PointerButton::Primary,
        } = event
        {
            if self.click_last(pos)? {
                return Ok(());
            }
        }
        if self.mode != Mode::Document {
            return Ok(());
        }
        match event {
            Event::PointerDown {
                pos,
                button: PointerButton::Primary,
            } => {
                let Some((p, per)) = self.in_picture(pos) else {
                    return Ok(());
                };
                let Some(size) = self.live.frame.as_ref().map(|f| (f.w, f.h)) else {
                    return Ok(());
                };
                let quad = (self.live.quad).unwrap_or_else(|| corners::start(size.0, size.1));
                if let Some(at) = corners::nearest(&quad, p, REACH * per) {
                    self.live.grab = Some(at);
                    self.live.quad = Some(quad);
                    if !self.live.manual {
                        self.live.manual = true;
                        // the button back to the search appears
                        return self.rebuild();
                    }
                }
            }
            Event::PointerMove { pos } => {
                let (Some(at), Some(quad)) = (self.live.grab, self.live.quad) else {
                    return Ok(());
                };
                let Some((p, _)) = self.in_picture(pos) else {
                    return Ok(());
                };
                let Some(size) = self.live.frame.as_ref().map(|f| (f.w, f.h)) else {
                    return Ok(());
                };
                self.live.quad = Some(corners::moved(&quad, at, p, size));
                return self.redraw();
            }
            Event::PointerUp { .. } => self.live.grab = None,
            _ => {}
        }
        Ok(())
    }
}

/// The file name of a path, for the notice line.
fn name_of(path: &Path) -> String {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    name.unwrap_or_default()
}
