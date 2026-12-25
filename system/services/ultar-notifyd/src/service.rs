//! The bus side of the notification service.

use crate::chime;
use crate::mirror;
use crate::notes::{Notes, PostError};
use crate::rules::{Rules, PANEL, ZONE};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use ultar_bus::messages::account_local::RemovedAccounts;
use ultar_bus::messages::lock::LockStatus;
use ultar_bus::messages::mesh_calls::NoteRemote;
use ultar_bus::messages::notify::{
    Dismiss, Dismissed, Invoke, InvokedHint, List, ListReply, NoteOutcome, NoteReply, Post,
    PostReply, TakeInvoked, TakeInvokedReply, SERVICE,
};
use ultar_bus::messages::notify_mirror::{PostEx, Privacy};
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::settings::{Changed, Get, ListRequest, PersonValues};
use ultar_bus::messages::voice::Play;
use ultar_bus::{Call, ErrorCode, IncomingRequest, RawEvent, Topic};
use ultar_service::log::{Level, Record};
use ultar_svckit::{person, Access, Bus, Service};

/// The notification service.
pub struct NotifyService {
    notes: Notes,
    access: Access,
    clock: fn() -> u64,
    /// Who is signed in (`session.state`); until it is known the device counts as locked.
    session: Option<SessionState>,
    /// The lock screen's word (`lock.state`): the signed-in person's screen is locked.
    /// Unknown until the lock screen first says it (it says it on every lock).
    screen_locked: Option<bool>,
    /// The settings about notifications of the person in front.
    rules: Rules,
    /// They are being read; `true`: one of them changed meanwhile.
    reading: Option<bool>,
    /// When the last one was heard (ms).
    heard: u64,
}

/// How long the settings service may take to answer.
const SETTINGS_WAIT: Duration = Duration::from_secs(2);
/// How often it is asked while it does not answer (it may be starting).
const TRIES: usize = 30;
/// How long the sound server may take to take the sound.
const SOUND_WAIT: Duration = Duration::from_secs(2);
/// How long the mesh service may take to take one mirrored notification.
const MIRROR_WAIT: Duration = Duration::from_millis(300);

fn wall_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

impl NotifyService {
    /// A service with `access` deciding who is the shell (`notify.system`).
    pub fn new(access: Access) -> Self {
        Self {
            notes: Notes::default(),
            access,
            clock: wall_ms,
            session: None,
            screen_locked: None,
            rules: Rules::default(),
            reading: None,
            heard: 0,
        }
    }

    /// Reads the settings of the person in front, beside the loop.
    fn learn(&mut self, bus: &Bus<'_, Self>) {
        if self.reading.is_some() {
            // what is on its way may be the values of before
            self.reading = Some(true);
            return;
        }
        self.reading = Some(false);
        bus.later(|client| {
            let ask = ListRequest {
                panel: Some(PANEL.to_owned()),
            };
            let mut panels = client.call(&ask, SETTINGS_WAIT);
            for _ in 0..TRIES {
                if panels.is_ok() {
                    break;
                }
                std::thread::sleep(SETTINGS_WAIT);
                panels = client.call(&ask, SETTINGS_WAIT);
            }
            let get = Get {
                key: ZONE.to_owned(),
            };
            let zone = client.call(&get, SETTINGS_WAIT).ok().and_then(|r| r.value);
            Box::new(move |s: &mut Self, bus: &Bus<'_, Self>| {
                if s.reading.take() == Some(true) {
                    return s.learn(bus);
                }
                let Ok(reply) = panels else {
                    return;
                };
                s.rules = Rules::default();
                for item in reply.panels.iter().flat_map(|p| &p.items) {
                    s.rules.apply(&item.key, &item.value);
                }
                if let Some(zone) = zone {
                    s.rules.apply(ZONE, &zone);
                }
            })
        });
    }

    /// The sound of a new notification; a burst of them is heard once.
    fn sound(&mut self, now: u64, bus: &Bus<'_, Self>) {
        if now.saturating_sub(self.heard) < chime::APART_MS {
            return;
        }
        self.heard = now;
        bus.later(|client| {
            let play = Play {
                rate: chime::RATE,
                samples: chime::samples(),
            };
            // without a sound card it is only seen
            let _ = client.call(&play, SOUND_WAIT);
            Box::new(|_: &mut Self, _: &Bus<'_, Self>| {})
        });
    }

    /// Who is in front changed: nothing of the person before stays, neither what came for them
    /// nor how they want it shown (the next one's settings come with `settings.person`).
    fn person(&mut self, state: SessionState, bus: &Bus<'_, Self>) {
        let before = self.session.replace(state).and_then(|s| s.user);
        let front = self.session.as_ref().and_then(|s| s.user.clone());
        if before == front {
            return;
        }
        for id in self.notes.person(front.as_deref()) {
            bus.publish(&Dismissed { id });
        }
        self.rules = Rules::default();
        self.learn(bus);
    }

    /// Nobody is signed in (the sign-in screen), or not known yet: a device that does not
    /// know is treated as locked, so that nothing private is shown by mistake. A person
    /// signed in whose screen the lock screen locked counts as locked too
    /// (`docs/OFFEN-PLAN.md` 6.9).
    fn locked(&self) -> bool {
        let nobody = self.session.as_ref().is_none_or(|s| s.user.is_none());
        nobody || self.screen_locked == Some(true)
    }

    /// Takes a post and publishes it; its number and whether the person wants it, or the error
    /// to answer with.
    fn accept(
        &mut self,
        sender: &str,
        post: Post,
        bus: &Bus<'_, Self>,
    ) -> Result<(u64, bool), ErrorCode> {
        let now = (self.clock)();
        let taken = match self.rules.verdict(sender, &post, now) {
            Some(v) => self
                .notes
                .post(sender, post, v.show, now)
                .map(|(posted, gone)| {
                    bus.publish(&posted);
                    for id in gone {
                        bus.publish(&Dismissed { id });
                    }
                    if v.sound {
                        self.sound(now, bus);
                    }
                    (posted.id, true)
                }),
            None => self
                .notes
                .unwanted(sender, &post, now)
                .map(|id| (id, false)),
        };
        taken.map_err(|e| {
            let (word, code) = match e {
                PostError::Invalid => ("notifyd.invalid", ErrorCode::BadPayload),
                PostError::TooMany => ("notifyd.too_many", ErrorCode::LimitExceeded),
            };
            bus.log(Record::new(Level::Warn, word));
            code
        })
    }

    fn post(&mut self, request: IncomingRequest, extended: bool, bus: &Bus<'_, Self>) {
        let sender = request.caller().to_owned();
        let (post, privacy) = if extended {
            match request.decode::<PostEx>() {
                Ok(c) => (c.post, c.privacy),
                Err(_) => {
                    let _ = request.fail(ErrorCode::BadPayload);
                    return;
                }
            }
        } else {
            match request.decode::<Post>() {
                Ok(post) => (post, Privacy::Normal),
                Err(_) => {
                    let _ = request.fail(ErrorCode::BadPayload);
                    return;
                }
            }
        };
        let mirror = mirror::outgoing(&post, privacy);
        match self.accept(&sender, post, bus) {
            Ok((id, wanted)) => {
                // The person's other devices get what may leave this device; a missing or
                // switched-off mesh service is no error of the sender.
                if let Some(note) = mirror.filter(|_| wanted) {
                    let _ = bus.later(move |client| {
                        let _ = client.call(&note, MIRROR_WAIT);
                        Box::new(|_: &mut Self, _: &Bus<'_, Self>| {})
                    });
                }
                let _ = request.reply(&PostReply { id });
            }
            Err(code) => {
                let _ = request.fail(code);
            }
        }
    }

    /// A notification of another device (`mesh.note`), shown with that device named.
    fn remote(&mut self, note: &NoteRemote, bus: &Bus<'_, Self>) {
        if let Some(post) = mirror::incoming(note, self.locked()) {
            let _ = self.accept(mirror::SENDER, post, bus);
        }
    }

    fn invoke(&mut self, request: IncomingRequest, system: bool, bus: &Bus<'_, Self>) {
        let Ok(call) = request.decode::<Invoke>() else {
            let _ = request.fail(ErrorCode::BadPayload);
            return;
        };
        let outcome = if !system {
            NoteOutcome::Refused
        } else {
            match self.notes.invoke(call.id, &call.action) {
                Ok(sender) => {
                    bus.publish(&Dismissed { id: call.id });
                    bus.publish(&InvokedHint { sender });
                    NoteOutcome::Done
                }
                Err(outcome) => outcome,
            }
        };
        let _ = request.reply(&NoteReply { outcome });
    }

    fn dismiss(&mut self, request: IncomingRequest, system: bool, bus: &Bus<'_, Self>) {
        let Ok(call) = request.decode::<Dismiss>() else {
            let _ = request.fail(ErrorCode::BadPayload);
            return;
        };
        let outcome = self.notes.dismiss(call.id, request.caller(), system);
        if outcome == NoteOutcome::Done {
            bus.publish(&Dismissed { id: call.id });
        }
        let _ = request.reply(&NoteReply { outcome });
    }
}

impl Service for NotifyService {
    fn name(&self) -> &'static str {
        SERVICE
    }

    fn subscriptions(&self) -> Vec<&'static str> {
        let of_person = [SessionState::TOPIC, Changed::TOPIC, PersonValues::TOPIC];
        let more = [NoteRemote::TOPIC, LockStatus::TOPIC, RemovedAccounts::TOPIC];
        [&of_person[..], &more].concat()
    }

    fn start(&mut self, bus: &Bus<'_, Self>) {
        self.learn(bus);
    }

    fn event(&mut self, event: RawEvent, bus: &Bus<'_, Self>) {
        if event.topic == NoteRemote::TOPIC {
            if let Ok(note) = event.decode::<NoteRemote>() {
                self.remote(&note, bus);
            }
        } else if event.topic == LockStatus::TOPIC {
            if let Ok(status) = event.decode::<LockStatus>() {
                self.screen_locked = Some(status.locked);
            }
        } else if event.topic == Changed::TOPIC {
            if let Ok(c) = event.decode::<Changed>() {
                if self.rules.apply(&c.key, &c.value) && self.reading.is_some() {
                    self.reading = Some(true);
                }
            }
        } else if event.topic == PersonValues::TOPIC {
            // (now they are the values of the person in front)
            self.learn(bus);
        } else if let Some(names) = person::removed(&event) {
            self.notes.removed(&names);
        } else if let Ok(state) = event.decode::<SessionState>() {
            self.person(state, bus);
        }
    }

    fn request(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        let caller = request.caller().to_owned();
        let system = self.access.is_system(&caller);
        match request.method() {
            m if m == Post::METHOD => self.post(request, false, bus),
            m if m == PostEx::METHOD => self.post(request, true, bus),
            m if m == Invoke::METHOD => self.invoke(request, system, bus),
            m if m == Dismiss::METHOD => self.dismiss(request, system, bus),
            m if m == List::METHOD => {
                if system {
                    let notes = self.notes.list();
                    let _ = request.respond::<List>(|_| Ok(ListReply { notes }));
                } else {
                    let _ = request.fail(ErrorCode::PermissionDenied);
                }
            }
            m if m == TakeInvoked::METHOD => {
                let invoked = self.notes.take(&caller);
                let _ = request.respond::<TakeInvoked>(|_| Ok(TakeInvokedReply { invoked }));
            }
            _ => {
                let _ = request.fail(ErrorCode::UnknownMethod);
            }
        }
    }
}
