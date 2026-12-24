//! The bus side of the screenshot service.

use crate::grab::{encode_png, front_window, grab, grab_masked, jpeg_within, GrabError};
use crate::save::save;
use crate::sight::{look, windows, Where};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::account_local::LocalUsers;
use ultar_bus::messages::capture::{
    Focus, FocusReply, Look, LookOutcome, LookReply, Screenshot, ScreenshotReply, ShotOutcome,
    Text, TextOutcome, TextReply, MAX_LOOK, SERVICE,
};
use ultar_bus::messages::capture_sight::{At, Region, SeenOutcome, SeenReply, Tree};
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
}

/// Reads `picture` through the text recognition. That service runs only while somebody
/// needs it: this call wakes it (the broker keeps the call while the service manager starts
/// it), and it leaves by itself after a while of quiet – nothing to switch from here.
fn read_text(client: &ultar_bus::Client, read: &ocr::Read) -> Option<ReadOutcome> {
    client.call(read, READ_TIME).ok().map(|reply| reply.outcome)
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
            let outcome = match grab_masked(&socket, call.output) {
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
            let done: Done<Self> = Box::new(move |_: &mut Self, bus: &Bus<'_, Self>| {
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

impl CaptureService {
    /// `capture.look`: a picture for the helper's model, with what is not the helper's to see
    /// blacked out by the compositor. Nothing is saved.
    fn look(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        let Ok(call) = request.decode::<Look>() else {
            let _ = request.fail(ErrorCode::BadPayload);
            return;
        };
        let answer = |request: IncomingRequest, outcome: LookOutcome| {
            let _ = request.reply(&LookReply { outcome });
        };
        if self.busy.swap(true, Ordering::SeqCst) {
            return answer(request, LookOutcome::Busy);
        }
        let busy = self.busy.clone();
        let socket = self.compositor.clone();
        let started = bus.later(move |_| {
            let outcome = match grab_masked(&socket, call.output) {
                Err(GrabError::NoDisplay) => LookOutcome::NoDisplay,
                Err(GrabError::Failed) => LookOutcome::Failed,
                Ok(frame) => match jpeg_within(&frame, MAX_LOOK) {
                    Ok((jpeg, _)) => LookOutcome::Jpeg(jpeg),
                    Err(_) => LookOutcome::Failed,
                },
            };
            busy.store(false, Ordering::SeqCst);
            let taken = matches!(outcome, LookOutcome::Jpeg(_));
            answer(request, outcome);
            let done: Done<Self> = Box::new(move |_: &mut Self, bus: &Bus<'_, Self>| {
                // only that it happened: never what was on the screen
                bus.log(Record::new(Level::Info, "captured.look").flag("taken", taken));
            });
            done
        });
        if !started {
            self.busy.store(false, Ordering::SeqCst);
        }
    }
}

impl CaptureService {
    /// `capture.focus`: the app and title of the window in front, for the helper.
    fn focus(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        let socket = self.compositor.clone();
        let _ = bus.later(move |_| {
            let front = front_window(&socket).ok().flatten();
            let answer = front.map_or_else(FocusReply::default, |front| FocusReply {
                app: front.app_id,
                title: front.title,
            });
            let _ = request.reply(&answer);
            Box::new(|_: &mut Self, _: &Bus<'_, Self>| {})
        });
    }
}

impl CaptureService {
    /// `capture.tree`, `.at`, `.region`: what the windows there show as texts and controls. The
    /// compositor leaves out what is not the helper's to see; a window without an operating
    /// tree is read from its picture. Nothing is saved.
    fn sight(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        let place = match request.method() {
            Tree::METHOD => request.decode::<Tree>().map(|_| Where::Front),
            At::METHOD => request.decode::<At>().map(|at| Where::Point(at.point)),
            _ => request
                .decode::<Region>()
                .map(|r| Where::Part(r.output, r.part)),
        };
        let Ok(place) = place else {
            let _ = request.fail(ErrorCode::BadPayload);
            return;
        };
        if self.busy.swap(true, Ordering::SeqCst) {
            let outcome = SeenOutcome::Busy;
            let _ = request.reply(&SeenReply { outcome });
            return;
        }
        let busy = self.busy.clone();
        let socket = self.compositor.clone();
        let started = bus.later(move |client| {
            // what is at one point is told at once, or not at all
            let quick = matches!(place, Where::Point(_));
            let read = |read: ocr::Read| match (!quick).then(|| read_text(client, &read))? {
                Some(ReadOutcome::Lines(lines)) => Some(lines),
                _ => None,
            };
            let outcome = match look(&socket, place) {
                Ok(told) => SeenOutcome::Windows(windows(&socket, told, read)),
                Err(outcome) => outcome,
            };
            busy.store(false, Ordering::SeqCst);
            let seen = matches!(outcome, SeenOutcome::Windows(_));
            let _ = request.reply(&SeenReply { outcome });
            let done: Done<Self> = Box::new(move |_: &mut Self, bus: &Bus<'_, Self>| {
                // only that it happened: never what was on the screen
                bus.log(Record::new(Level::Info, "captured.sight").flag("seen", seen));
            });
            done
        });
        if !started {
            self.busy.store(false, Ordering::SeqCst);
        }
    }
}

/// How long the text recognition may take for one screen (being started and loading its
/// models included).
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

    fn request(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        if request.method() == Screenshot::METHOD {
            self.shoot(request, bus);
        } else if request.method() == Text::METHOD {
            self.text(request, bus);
        } else if request.method() == Look::METHOD {
            self.look(request, bus);
        } else if request.method() == Focus::METHOD {
            self.focus(request, bus);
        } else if [Tree::METHOD, At::METHOD, Region::METHOD].contains(&request.method()) {
            self.sight(request, bus);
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
