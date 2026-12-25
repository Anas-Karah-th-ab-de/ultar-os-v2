//! The Android side of the service: the person's decisions about an app's permissions,
//! the lines of running apps (`foreign.android_line`) and their notifications.

use super::ForeignService;
use crate::android::{self, Line, Verdict};
use crate::devices;
use crate::state::AppRecord;
use ultar_bus::messages::camera::Prepare;
use ultar_bus::messages::foreign::{
    android_word, AndroidLine, AndroidLineReply, Outcome, OutcomeReply, SetAndroid, Source,
    ANDROID_AVAILABLE, ANDROID_DENIED, ANDROID_ERROR, ANDROID_GRANTED, ANDROID_OK,
    ANDROID_UNAVAILABLE, ANDROID_WORDS,
};
use ultar_bus::messages::notify::{Action, Body, Category, Dismiss, Post, Urgency, OPEN_APP};
use ultar_bus::messages::sysdialog::{AskPermission, Decision, CALL_TIMEOUT_MS, MAX_APP_NAME};
use ultar_bus::{Call, Client, ErrorCode, IncomingRequest, Text, TextArg};
use ultar_service::log::{Level, Record};
use ultar_svckit::Bus;

/// Longest wait for the notification service.
const NOTE_WAIT: std::time::Duration = std::time::Duration::from_secs(3);
/// Longest wait for the camera service (it may have to be started first).
const CAMERA_WAIT: std::time::Duration = std::time::Duration::from_secs(4);
/// Most notifications of Android apps remembered for withdrawing.
const MAX_NOTES: usize = 256;
/// The Android permission for notifications.
const NOTES: &str = "android.permission.POST_NOTIFICATIONS";

impl ForeignService {
    /// `foreign.set_android`: the person's decision about one Android permission.
    fn set_android(&mut self, set: SetAndroid, bus: &Bus<'_, Self>) -> Outcome {
        if !ANDROID_WORDS.contains(&set.word.as_str()) {
            return Outcome::Invalid;
        }
        let Some(mut record) = self.state.get(&set.id).cloned() else {
            return Outcome::Unknown;
        };
        if !record.apk.android.set(&set.word, set.allow) {
            return Outcome::Invalid;
        }
        self.once
            .retain(|(id, word)| !(id == &set.id && word == &set.word));
        if !set.allow && set.word == "notifications" {
            self.withdraw_notes(&set.id, bus);
        }
        self.state.put(record);
        if self.save(bus) {
            Outcome::Done
        } else {
            Outcome::Failed
        }
    }

    /// Withdraws every notification of the app `id`.
    pub(super) fn withdraw_notes(&mut self, id: &str, bus: &Bus<'_, Self>) {
        for (_, _, note) in self.notes.iter().filter(|(app, _, _)| app == id) {
            let _ = bus.call(&Dismiss { id: *note }, NOTE_WAIT);
        }
        self.notes.retain(|(app, _, _)| app != id);
    }

    /// The Android requests (`None`: answered here).
    pub(super) fn android_request(
        &mut self,
        request: IncomingRequest,
        bus: &Bus<'_, Self>,
    ) -> Option<IncomingRequest> {
        match request.method() {
            m if m == SetAndroid::METHOD => {
                let _ = match request.decode::<SetAndroid>() {
                    Ok(set) => request.reply(&OutcomeReply {
                        outcome: self.set_android(set, bus),
                    }),
                    Err(_) => request.fail(ErrorCode::BadPayload),
                };
                None
            }
            m if m == AndroidLine::METHOD => {
                self.android_line(request, bus);
                None
            }
            _ => Some(request),
        }
    }

    /// The apps whose running instance has `word` "this time only".
    pub(super) fn once_for(&self, word: &str) -> Vec<&str> {
        let named = self.once.iter().filter(|(_, w)| w == word);
        named.map(|(app, _)| app.as_str()).collect()
    }

    /// The answer to `camera`: whether the camera service expects this app
    /// ([`crate::devices::camera_answer`]). Only for an app the person allowed is the
    /// camera service called (and so started, where it sleeps).
    fn camera(&self, record: &AppRecord, bus: &Bus<'_, Self>) -> &'static str {
        let once = self.once(&record.id, devices::CAMERA);
        devices::camera_answer(record, once, &ANDROID_AVAILABLE, || {
            bus.call(&Prepare {}, CAMERA_WAIT).ok().map(|r| r.present)
        })
    }

    /// Whether the running instance of `id` has `permission` "this time only".
    fn once(&self, id: &str, permission: &str) -> bool {
        android_word(permission)
            .is_some_and(|w| self.once.iter().any(|(app, word)| app == id && word == w))
    }

    /// `foreign.android_line`: a line of a running Android app (see [`crate::android`]).
    fn android_line(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        let answer = |request: IncomingRequest, word: &str| {
            let _ = request.reply(&AndroidLineReply {
                answer: word.to_owned(),
            });
        };
        let Ok(call) = request.decode::<AndroidLine>() else {
            let _ = request.fail(ErrorCode::BadPayload);
            return;
        };
        let record = self
            .state
            .get(&call.id)
            .filter(|a| a.source == Source::Apk.word())
            .cloned();
        let (Some(record), Some(line)) = (record, android::parse(&call.line)) else {
            return answer(request, ANDROID_ERROR);
        };
        match line {
            Line::Ended { memory } => {
                self.once.retain(|(id, _)| id != &record.id);
                self.withdraw_notes(&record.id, bus);
                answer(request, ANDROID_OK);
                if memory {
                    let small = crate::memory::small_heap(&self.ctx.room);
                    let post = crate::memory::used_up(&record.id, &record.name, small);
                    let _ = bus.call(&post, NOTE_WAIT);
                }
            }
            Line::Query(permission) => self.permission(request, &record, &permission, false, bus),
            Line::Ask(permission) => self.permission(request, &record, &permission, true, bus),
            Line::Notify {
                number,
                title,
                text,
            } => {
                let word = self.note(&record, number, title, text, bus);
                answer(request, word);
            }
            Line::Cancel(number) => {
                self.withdraw_note(&record.id, number, bus);
                answer(request, ANDROID_OK);
            }
            Line::Location => answer(request, &self.location(&record)),
            Line::Contacts(offset) => answer(request, &self.contacts(&record, offset)),
            Line::Camera => answer(request, self.camera(&record, bus)),
            Line::Cameras => {
                let node = self.devices.camera_node.as_deref();
                let present = node.is_some_and(std::path::Path::exists);
                let count = devices::cameras_answer(&record, &ANDROID_AVAILABLE, present);
                answer(request, &count);
            }
        }
    }

    /// The answer to `location`: the system's position, only for the app the person
    /// allowed ([`crate::devices::location_answer`]).
    fn location(&self, record: &AppRecord) -> String {
        let once = self.once(&record.id, "android.permission.ACCESS_FINE_LOCATION");
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
        let source = self.devices.location.as_deref().map(|s| s as _);
        devices::location_answer(record, once, &ANDROID_AVAILABLE, source, now_ms)
    }

    /// The answer to `contacts <offset>`: a page of the person's contacts, only for the
    /// app the person allowed ([`crate::devices::contacts_answer`]).
    fn contacts(&self, record: &AppRecord, offset: u32) -> String {
        let once = self.once(&record.id, "android.permission.READ_CONTACTS");
        let source = self.devices.contacts.as_deref().map(|s| s as _);
        devices::contacts_answer(record, once, &ANDROID_AVAILABLE, source, offset)
    }

    /// Answers a permission line; only `may_ask` (an `ask`) ever reaches the person.
    fn permission(
        &mut self,
        request: IncomingRequest,
        record: &AppRecord,
        permission: &str,
        may_ask: bool,
        bus: &Bus<'_, Self>,
    ) {
        let once = self.once(&record.id, permission);
        let word = match android::verdict(record, once, permission, may_ask) {
            Verdict::Granted => ANDROID_GRANTED,
            Verdict::Denied => ANDROID_DENIED,
            Verdict::Unavailable => ANDROID_UNAVAILABLE,
            Verdict::AskPerson(word) => return self.ask_person(request, record, word, bus),
        };
        let _ = request.reply(&AndroidLineReply {
            answer: word.to_owned(),
        });
    }

    /// Shows (or replaces) the notification `number` of the app; the answer word.
    fn note(
        &mut self,
        record: &AppRecord,
        number: u32,
        title: String,
        text: String,
        bus: &Bus<'_, Self>,
    ) -> &'static str {
        let allowed = android::verdict(record, self.once(&record.id, NOTES), NOTES, false)
            == Verdict::Granted;
        if !allowed {
            return ANDROID_DENIED;
        }
        self.withdraw_note(&record.id, number, bus);
        let title = if title.is_empty() {
            record.name.clone()
        } else {
            title
        };
        let post = Post {
            urgency: Urgency::Normal,
            category: Category::App,
            app_id: record.id.clone(),
            title: Text::key("foreign.android.note").with(TextArg::Verbatim(title)),
            body: if text.is_empty() {
                Body::Empty
            } else {
                Body::Verbatim(text)
            },
            // the shell opens the app with it, and with that wakes it where it sleeps
            actions: vec![Action {
                id: OPEN_APP.to_owned(),
                label: Text::key("foreign.android.open"),
            }],
        };
        let Ok(reply) = bus.call(&post, NOTE_WAIT) else {
            return ANDROID_ERROR;
        };
        if self.notes.len() >= MAX_NOTES {
            self.notes.remove(0);
        }
        self.notes.push((record.id.clone(), number, reply.id));
        ANDROID_OK
    }

    fn withdraw_note(&mut self, id: &str, number: u32, bus: &Bus<'_, Self>) {
        let same = |(app, n, _): &(String, u32, u64)| app == id && *n == number;
        if let Some((_, _, note)) = self.notes.iter().find(|n| same(n)) {
            let _ = bus.call(&Dismiss { id: *note }, NOTE_WAIT);
        }
        self.notes.retain(|n| !same(n));
    }

    /// Asks the person in the system dialog (on a worker; the loop stays free) and
    /// answers the app with the decision. One question per app at a time; with no dialog
    /// or no answer in time the app is refused and nothing is recorded.
    fn ask_person(
        &mut self,
        request: IncomingRequest,
        record: &AppRecord,
        word: &'static str,
        bus: &Bus<'_, Self>,
    ) {
        let refuse = |request: IncomingRequest| {
            let _ = request.reply(&AndroidLineReply {
                answer: ANDROID_DENIED.to_owned(),
            });
        };
        let Some(permission) = android::dialog_permission(word) else {
            return refuse(request);
        };
        if self.asking.contains(&record.id) {
            return refuse(request);
        }
        let ask = AskPermission {
            app_id: record.id.clone(),
            app_name: record.name.chars().take(MAX_APP_NAME).collect(),
            permission,
            reason: None,
        };
        let id = record.id.clone();
        self.asking.push(id.clone());
        let asked = self.front.clone();
        // the request moves to the worker; a refused start drops it and the launcher's
        // call fails, which the app's runtime reads as a refusal
        let started = bus.later(move |client: &Client| {
            let decision = client
                .call(&ask, std::time::Duration::from_millis(CALL_TIMEOUT_MS))
                .ok()
                .map(|r| r.decision);
            Box::new(
                move |s: &mut ForeignService, bus: &Bus<'_, ForeignService>| {
                    s.asking.retain(|a| a != &id);
                    // (whoever is in front now may not be the one who was asked)
                    let decision = decision.filter(|_| s.front == asked);
                    let granted = s.decided(&id, word, decision, bus);
                    let _ = request.reply(&AndroidLineReply {
                        answer: if granted {
                            ANDROID_GRANTED
                        } else {
                            ANDROID_DENIED
                        }
                        .to_owned(),
                    });
                },
            )
        });
        if !started {
            self.asking.retain(|a| a != &record.id);
            bus.log(Record::new(Level::Warn, "foreign.android_ask_refused_busy"));
        }
    }

    /// Records the person's decision; `true`: the app may use it now.
    fn decided(
        &mut self,
        id: &str,
        word: &'static str,
        decision: Option<Decision>,
        bus: &Bus<'_, Self>,
    ) -> bool {
        let Some(mut record) = self.state.get(id).cloned() else {
            return false;
        };
        match decision {
            Some(Decision::AllowOnce) => {
                self.once.push((id.to_owned(), word.to_owned()));
                true
            }
            Some(Decision::AllowAlways) => {
                let stored = record.apk.android.set(word, true);
                self.state.put(record);
                stored && self.save(bus)
            }
            Some(Decision::Deny) => {
                // a refusal is remembered: the app does not ask again until the person
                // changes it in the settings
                record.apk.android.set(word, false);
                self.state.put(record);
                self.save(bus);
                false
            }
            // no dialog, no answer in time: refused for now, nothing recorded
            None => false,
        }
    }
}
