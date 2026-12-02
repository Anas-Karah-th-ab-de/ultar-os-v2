//! The bus side of the screenshot service.

use crate::grab::{encode_png, grab, jpeg_within, GrabError};
use crate::save::save;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_bus::messages::account_local::LocalUsers;
use ultar_bus::messages::capture::{
    Screenshot, ScreenshotReply, ShotOutcome, Text, TextOutcome, TextReply, SERVICE,
};
use ultar_bus::messages::init::Switch;
use ultar_bus::messages::ocr::{self, Coding, ReadOutcome};
use ultar_bus::messages::session::SessionState;
use ultar_bus::{Call, ErrorCode, IncomingRequest, RawEvent, Topic};
use ultar_service::log::{Level, Record};
use ultar_svckit::serve::Done;
use ultar_svckit::{Bus, Service};

/// The screenshot service.
pub struct CaptureService {
    compositor: PathBuf,
    homes: PathBuf,
    user: Option<String>,
    uids: BTreeMap<String, u32>,
    /// Hand files to the person (`false` in tests that run as one user).
    chown: bool,
    busy: Arc<AtomicBool>,
    /// When the text recognition was last used; `Some` while this service keeps it running.
    reader_used: Option<Instant>,
}

/// The text recognition service as the service manager names it. It runs only while it is
/// needed: this service switches it on for a reading and off again after [`READER_IDLE`].
pub const READER: &str = "ocrd";
/// How long the text recognition stays loaded after its last use (a second reading soon
/// after the first does not wait for the models again).
pub const READER_IDLE: Duration = Duration::from_secs(120);
/// How long a reading waits for the text recognition to come up.
const READER_START: Duration = Duration::from_secs(20);

/// Reads `picture` through the text recognition, starting it first when it does not run.
fn read_text(client: &ultar_bus::Client, read: &ocr::Read) -> Option<ReadOutcome> {
    let begun = Instant::now();
    let mut asked = None::<Instant>;
    loop {
        match client.call(read, READ_TIME) {
            Ok(reply) => return Some(reply.outcome),
            Err(_) if begun.elapsed() >= READER_START => return None,
            Err(_) => {
                // not there (yet): ask the service manager, at most every few seconds (it
                // switches one service only so often)
                if asked.is_none_or(|at| at.elapsed() >= Duration::from_secs(3)) {
                    let on = Switch {
                        service: READER.to_owned(),
                        on: true,
                    };
                    let _ = client.call(&on, Duration::from_secs(2));
                    asked = Some(Instant::now());
                }
                std::thread::sleep(Duration::from_millis(300));
            }
        }
    }
}

fn reply(request: IncomingRequest, outcome: ShotOutcome) {
    let _ = request.reply(&ScreenshotReply { outcome });
}

impl CaptureService {
    /// Reads from the compositor at `compositor`, saves below `homes/<name>`.
    pub fn new(compositor: PathBuf, homes: PathBuf, chown: bool) -> Self {
        Self {
            compositor,
            homes,
            user: None,
            uids: BTreeMap::new(),
            chown,
            busy: Arc::new(AtomicBool::new(false)),
            reader_used: None,
        }
    }

    fn shoot(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        let Ok(call) = request.decode::<Screenshot>() else {
            let _ = request.fail(ErrorCode::BadPayload);
            return;
        };
        let Some(user) = self.user.clone() else {
            return reply(request, ShotOutcome::NoUser);
        };
        let uid = self.uids.get(&user).copied();
        if self.chown && uid.is_none() {
            return reply(request, ShotOutcome::NoUser);
        }
        if self.busy.swap(true, Ordering::SeqCst) {
            return reply(request, ShotOutcome::Busy);
        }
        let busy = self.busy.clone();
        let socket = self.compositor.clone();
        let home = self.homes.join(&user);
        let owner = if self.chown { uid } else { None };
        let started = bus.later(move |_| {
            let outcome = match grab(&socket, call.output) {
                Err(GrabError::NoDisplay) => ShotOutcome::NoDisplay,
                Err(GrabError::Failed) => ShotOutcome::Failed,
                Ok(frame) => match encode_png(&frame).ok().map(|png| save(&home, owner, &png)) {
                    Some(Ok(path)) => ShotOutcome::Saved(path.display().to_string()),
                    _ => ShotOutcome::Failed,
                },
            };
            let saved = matches!(outcome, ShotOutcome::Saved(_));
            // Free again before the answer: a second press right after it is not
            // "busy".
            busy.store(false, Ordering::SeqCst);
            reply(request, outcome);
            let done: Done<Self> = Box::new(move |_: &mut Self, bus: &Bus<'_, Self>| {
                bus.log(Record::new(Level::Info, "captured.shot").flag("saved", saved));
            });
            done
        });
        if !started {
            self.busy.store(false, Ordering::SeqCst);
        }
    }

    /// `capture.text`: the screen's pixels go to the text recognition service, its lines come
    /// back in the screen's pixels. Nothing is saved.
    fn text(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        let Ok(call) = request.decode::<Text>() else {
            let _ = request.fail(ErrorCode::BadPayload);
            return;
        };
        let answer = |request: IncomingRequest, outcome: TextOutcome| {
            let _ = request.reply(&TextReply { outcome });
        };
        if self.busy.swap(true, Ordering::SeqCst) {
            return answer(request, TextOutcome::Busy);
        }
        let busy = self.busy.clone();
        let socket = self.compositor.clone();
        let started = bus.later(move |client| {
            let outcome = match grab(&socket, call.output) {
                Err(GrabError::NoDisplay) => TextOutcome::NoDisplay,
                Err(GrabError::Failed) => TextOutcome::Failed,
                Ok(frame) => match jpeg_within(&frame, ocr::MAX_PICTURE) {
                    Err(_) => TextOutcome::Failed,
                    Ok((data, shrink)) => {
                        let read = ocr::Read {
                            coding: Coding::Jpeg,
                            data,
                        };
                        match read_text(client, &read) {
                            Some(ReadOutcome::Lines(lines)) => {
                                TextOutcome::Lines(on_screen(lines, shrink))
                            }
                            Some(ReadOutcome::Busy) => TextOutcome::Busy,
                            Some(ReadOutcome::BadPicture | ReadOutcome::TooLarge) => {
                                TextOutcome::Failed
                            }
                            Some(ReadOutcome::NoModels) | None => TextOutcome::NoReader,
                        }
                    }
                },
            };
            busy.store(false, Ordering::SeqCst);
            let read = matches!(outcome, TextOutcome::Lines(_));
            answer(request, outcome);
            let done: Done<Self> = Box::new(move |s: &mut Self, bus: &Bus<'_, Self>| {
                // the text recognition may be running now: it is switched off when idle
                s.reader_used = Some(Instant::now());
                // only that it happened: never what was on the screen
                bus.log(Record::new(Level::Info, "captured.text").flag("read", read));
            });
            done
        });
        if !started {
            self.busy.store(false, Ordering::SeqCst);
        }
    }
}

/// How long the text recognition may take for one screen.
const READ_TIME: Duration = Duration::from_secs(30);

/// Lines of a picture that was shrunk by `shrink`, in the screen's pixels.
fn on_screen(mut lines: Vec<ocr::TextLine>, shrink: u32) -> Vec<ocr::TextLine> {
    for l in &mut lines {
        l.x *= shrink;
        l.y *= shrink;
        l.w *= shrink;
        l.h *= shrink;
    }
    lines
}

/// Only plain account names become folder names.
fn plain(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 32
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

impl Service for CaptureService {
    fn name(&self) -> &'static str {
        SERVICE
    }

    fn subscriptions(&self) -> Vec<&'static str> {
        vec![SessionState::TOPIC, LocalUsers::TOPIC]
    }

    fn start(&mut self, _bus: &Bus<'_, Self>) {}

    fn tick_every(&self) -> Option<Duration> {
        Some(Duration::from_secs(15))
    }

    /// The text recognition is switched off again when nobody used it for a while.
    fn tick(&mut self, bus: &Bus<'_, Self>) {
        let idle = self
            .reader_used
            .is_some_and(|at| at.elapsed() >= READER_IDLE);
        if idle && !self.busy.load(Ordering::SeqCst) {
            let off = Switch {
                service: READER.to_owned(),
                on: false,
            };
            if bus.call(&off, Duration::from_secs(2)).is_ok() {
                self.reader_used = None;
                bus.log(Record::new(Level::Info, "captured.reader_off"));
            }
        }
    }

    fn request(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        if request.method() == Screenshot::METHOD {
            self.shoot(request, bus);
        } else if request.method() == Text::METHOD {
            self.text(request, bus);
        } else {
            let _ = request.fail(ErrorCode::UnknownMethod);
        }
    }

    fn event(&mut self, event: RawEvent, _bus: &Bus<'_, Self>) {
        if let Ok(state) = event.decode::<SessionState>() {
            self.user = state.user.filter(|u| plain(u));
        } else if let Ok(users) = event.decode::<LocalUsers>() {
            self.uids = users.users.into_iter().map(|u| (u.name, u.uid)).collect();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::plain;

    #[test]
    fn folder_names_are_plain() {
        assert!(plain("amal"));
        for bad in ["", "..", "a/b", "-x", "Amal"] {
            assert!(!plain(bad), "{bad}");
        }
    }
}
