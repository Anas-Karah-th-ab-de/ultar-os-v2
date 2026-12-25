//! The system dialog program: answers `sysdialog.permission`, `authenticate`, `consent` and
//! `owner` after the user decided, and asks "keep these display settings?" for every pending
//! display change of the settings service – each in a `SystemDialog` surface, which the
//! compositor frames with its lock mark and the requester's name. Next to them, on a
//! surface of its own, the incoming-call band (`sysdialog_call`).

use super::sysdialog_call::CallSurface;
use super::{AppError, Options};
use crate::dialog::{view, Answer, DialogEffect, Dialogs, Question};
use crate::host::{Host, HostEvent};
use crate::model::time::{Clock, SystemClock};
use crate::ports::bus::BusPorts;
use crate::ports::{AuthPort, SettingsPort};
use crate::view::{Look, Target};
use std::collections::BTreeMap;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::agent_memory::{AskForget, ForgetReply};
use ultar_bus::messages::auth::{Outcome as AuthOutcome, Secret};
use ultar_bus::messages::bluetooth::{BluetoothState, PairConfirm, PairConfirmReply};
use ultar_bus::messages::docsign::{AskDocSign, DocSignReply};
use ultar_bus::messages::mesh_dialog::AskHandoff;
use ultar_bus::messages::print::{AskPrint, PrintAnswer};
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::settings::{Changed, PendingConfirmation, PendingResolved};
use ultar_bus::messages::sysdialog::{
    AskConsent, AskOwner, AskPermission, Authenticate, Decision, PermissionReply,
};
use ultar_bus::messages::volumes_crypt::{AskDrivePassword, DrivePassword};
use ultar_bus::{Client, ClientOptions, IncomingRequest, TypedSubscription};
use ultar_dialog_core::offer::{waiting_changes, Offer};
use ultar_dialog_core::ShareWindow;
use ultar_surface::client::WindowConfig;
use ultar_surface::proto::{Event, Request, Role, SurfaceId, WindowEntry};
use ultar_ui::event::{ActionKind, Key};
use ultar_ui::geom::Size;
use ultar_ui::tokens::ThemeKind;

/// Longest wait for the compositor's window list before a question that offers them shows.
const WINDOWS_WITHIN_MS: u64 = 300;

/// Application id of the dialog service.
pub const APP_ID: &str = "org.ultar.sysdialog";

/// The running dialog service.
pub struct DialogApp {
    host: Host,
    /// The questions (tests).
    pub dialogs: Dialogs,
    look: Look,
    shown: Option<(SurfaceId, u64)>,
    ports: Option<BusPorts>,
    /// The name on the bus; the program ends when nobody needs it ([`Offer::ends`]).
    offer: Option<Offer>,
    topics: Topics,
    /// The incoming-call band (its own surface, independent of the questions).
    call_band: CallSurface,
    calls: BTreeMap<u64, IncomingRequest>,
    next_id: u64,
    verify: Option<Receiver<Option<AuthOutcome>>>,
    clock: Arc<dyn Clock>,
    shown_as: Option<(u64, u64, bool, u64)>,
    /// The question which window another device may see waits for the window list until then.
    windows_until: Option<u64>,
}

/// What the dialog service follows on the bus.
struct Topics {
    pending: Option<TypedSubscription<PendingConfirmation>>,
    resolved: Option<TypedSubscription<PendingResolved>>,
    /// `bluetooth.state`: a pairing that ends closes its "type this number" dialog.
    bluetooth: Option<TypedSubscription<BluetoothState>>,
    /// `settings.changed`: the dialogs follow the language and the look of the settings.
    settings: Option<TypedSubscription<Changed>>,
    /// `session.state`: who is in front ("is it you?"); a question ends when they leave.
    session: Option<TypedSubscription<SessionState>>,
}

impl Topics {
    fn new(client: Option<&Client>) -> Topics {
        Topics {
            pending: client.and_then(|c| c.subscribe().ok()),
            resolved: client.and_then(|c| c.subscribe().ok()),
            bluetooth: client.and_then(|c| c.subscribe().ok()),
            settings: client.and_then(|c| c.subscribe().ok()),
            session: client.and_then(|c| c.subscribe().ok()),
        }
    }
}

impl std::fmt::Debug for DialogApp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DialogApp")
            .field("dialogs", &self.dialogs.queue.len())
            .finish_non_exhaustive()
    }
}

impl DialogApp {
    /// Connects to the compositor and the bus.
    pub fn start(options: &Options, clock: Arc<dyn Clock>) -> Result<DialogApp, AppError> {
        let host = Host::connect(&options.compositor, APP_ID)?;
        let client = options
            .bus
            .as_deref()
            .and_then(|p| Client::connect(p, ClientOptions::named(APP_ID)).ok());
        let theme = if options.light {
            ThemeKind::Light
        } else {
            ThemeKind::Dark
        };
        let mut look = Look::new(options.lang, theme);
        if let Some(c) = &client {
            super::look_follow::read(c, &mut look);
        }
        // the topics first, then the name (see `ultar_dialog_core::offer`)
        let topics = Topics::new(client.as_ref());
        let call_band = CallSurface::new(client.as_ref());
        let mut app = DialogApp {
            host,
            dialogs: Dialogs::default(),
            look,
            shown: None,
            topics,
            call_band,
            offer: client.as_ref().map(Offer::new),
            ports: client.map(BusPorts::new),
            calls: BTreeMap::new(),
            next_id: 1,
            verify: None,
            clock,
            shown_as: None,
            windows_until: None,
        };
        app.ask_waiting();
        Ok(app)
    }

    /// Asks "keep these display settings?" for the changes that wait already: the one that
    /// started this program was told before it listened.
    fn ask_waiting(&mut self) {
        let waiting = (self.ports.as_ref()).map(|p| waiting_changes(p.client()));
        for question in waiting.unwrap_or_default() {
            self.ask(question, None);
        }
    }

    /// Runs until `stop`, or until nobody needs it any more.
    pub fn run(&mut self, stop: &dyn Fn() -> bool) -> Result<(), AppError> {
        while !stop() {
            self.turn()?;
            if self.ends() {
                break;
            }
        }
        Ok(())
    }

    /// Nothing is asked, no password is being checked and no call rings, for the whole quiet.
    fn ends(&mut self) -> bool {
        let busy = !self.dialogs.queue.is_empty()
            || !self.calls.is_empty()
            || self.verify.is_some()
            || self.call_band.band.ring().is_some();
        self.offer.as_mut().is_some_and(|offer| offer.ends(busy))
    }

    /// One turn.
    pub fn turn(&mut self) -> Result<(), AppError> {
        for event in self.host.dispatch(Some(Duration::from_millis(250)))? {
            self.event(event)?;
        }
        self.bus();
        if let Some(rx) = &self.verify {
            if let Ok(outcome) = rx.try_recv() {
                self.verify = None;
                let effects = self.dialogs.verified(outcome, self.clock.now_ms());
                self.run_effects(effects);
            }
        }
        let late = self.dialogs.tick(self.clock.now_ms());
        self.run_effects(late);
        if let Some((id, d)) = self.dialogs.token_late(self.clock.now_ms()) {
            self.reply(id, Answer::Handoff(d));
        }
        self.show()?;
        self.call_band.show(&mut self.host, self.look)?;
        self.host.draw()?;
        Ok(())
    }

    /// The tree of the question on the screen (tests).
    pub fn shown_view(&self) -> Option<&crate::view::View> {
        self.host.view(self.shown?.0)
    }

    fn ask(&mut self, question: Question, call: Option<IncomingRequest>) {
        let id = self.next_id;
        self.next_id += 1;
        if let Some(call) = call {
            self.calls.insert(id, call);
        }
        let effects = self.dialogs.ask(id, question, self.clock.now_ms());
        self.run_effects(effects);
    }

    fn bus(&mut self) {
        while let Some(Ok(Some(c))) = self.topics.settings.as_ref().map(|s| s.try_recv()) {
            if super::look_follow::apply(&mut self.look, &c.key, &c.value) {
                // the open dialog is built again in the new language and look
                self.shown_as = None;
                self.call_band.restyle();
            }
        }
        self.call_band.read();
        while let Some(Ok(Some(state))) = self.topics.session.as_ref().map(|s| s.try_recv()) {
            let effects = self.dialogs.person(state.user);
            self.run_effects(effects);
        }
        // before the questions: a pairing that ended closes the question about it, not the
        // next one
        while let Some(Ok(Some(b))) = self.topics.bluetooth.as_ref().map(|s| s.try_recv()) {
            let running = b
                .pairing
                .is_some_and(|p| p.phase == ultar_bus::messages::bluetooth::PairPhase::Running);
            if !running {
                let effects = self.dialogs.pairing_over();
                self.run_effects(effects);
            }
        }
        self.questions();
        while let Some(Ok(Some(p))) = self.topics.pending.as_ref().map(|s| s.try_recv()) {
            if p.key.starts_with("display.") {
                self.ask(
                    Question::Keep {
                        key: p.key,
                        value: p.value,
                    },
                    None,
                );
            }
        }
        while let Some(Ok(Some(r))) = self.topics.resolved.as_ref().map(|s| s.try_recv()) {
            self.dialogs.resolved(&r.key);
        }
    }

    /// The questions of the services and the apps.
    fn questions(&mut self) {
        while let Some(request) = self.offer.as_mut().and_then(Offer::next) {
            let caller = request.caller().to_owned();
            if let Ok(p) = request.decode::<AskPermission>() {
                let p = ultar_dialog_core::permission_from(p, &caller);
                self.ask(Question::Permission(p), Some(request));
            } else if let Ok(p) = request.decode::<PairConfirm>() {
                self.ask(Question::BtPair(p), Some(request));
            } else if let Ok(p) = request.decode::<AskHandoff>() {
                self.ask(Question::Handoff(p), Some(request));
                self.ask_windows();
            } else if let Ok(p) = request.decode::<AskDocSign>() {
                self.ask(Question::DocSign(p), Some(request));
            } else if let Ok(p) = request.decode::<AskPrint>() {
                self.ask(Question::Print(p), Some(request));
            } else if let Ok(p) = request.decode::<AskForget>() {
                self.ask_forget(p, request, &caller);
            } else if let Ok(a) = request.decode::<AskConsent>() {
                self.ask_consent(a, request, &caller);
            } else if let Ok(a) = request.decode::<AskOwner>() {
                self.ask_owner(a, request, &caller);
            } else if let Ok(p) = request.decode::<AskDrivePassword>() {
                let own = caller == ultar_dialog_core::DRIVE_SERVICE;
                self.ask_if(own, Question::DrivePassword(p), request);
            } else if let Ok(a) = request.decode::<Authenticate>() {
                self.refresh_admin();
                let a = ultar_dialog_core::authenticate_from(a, &caller);
                self.ask(Question::Authenticate(a), Some(request));
            } else {
                let _ = request.fail(ultar_bus::ErrorCode::UnknownMethod);
            }
        }
    }

    /// The question whether another device may see this one offers the windows, too.
    fn ask_windows(&mut self) {
        if self.dialogs.asks_to_view() && self.host.client.send(&Request::ListWindows).is_ok() {
            self.windows_until = Some(self.clock.now_ms() + WINDOWS_WITHIN_MS);
        }
    }

    /// The compositor's window list, the front one last.
    fn windows(&mut self, list: Vec<WindowEntry>) {
        let shown = list.into_iter().rev().filter(|w| w.mapped);
        self.dialogs.share.offer(shown.map(|w| ShareWindow {
            id: w.id,
            app: w.app_id,
            title: w.title,
        }));
        self.windows_until = None;
        self.shown_as = None;
    }

    /// `sysdialog.memory_forget`: only Settings asks this (bus policy); anyone else is refused
    /// here as well.
    fn ask_forget(&mut self, p: AskForget, request: IncomingRequest, caller: &str) {
        let may = ultar_dialog_core::may_ask_forget(caller);
        self.ask_if(may, Question::Forget(p), request);
    }

    /// Asks when the caller `may`; refuses it otherwise (the bus policy does so before).
    fn ask_if(&mut self, may: bool, question: Question, request: IncomingRequest) {
        if may {
            self.ask(question, Some(request));
        } else {
            let _ = request.fail(ultar_bus::ErrorCode::PermissionDenied);
        }
    }

    /// `sysdialog.consent`: only the helper asks this (bus policy); anyone else is refused here as
    /// well – their actions need an administrator.
    fn ask_consent(&mut self, a: AskConsent, request: IncomingRequest, caller: &str) {
        if ultar_dialog_core::may_ask_consent(caller) {
            self.ask(Question::Consent(a), Some(request));
        } else {
            let _ = request.fail(ultar_bus::ErrorCode::PermissionDenied);
        }
    }

    /// `sysdialog.owner`: only voice control asks this (bus policy); anyone else is refused here
    /// as well.
    fn ask_owner(&mut self, a: AskOwner, request: IncomingRequest, caller: &str) {
        if !ultar_dialog_core::may_ask_owner(caller) {
            let _ = request.fail(ultar_bus::ErrorCode::PermissionDenied);
            return;
        }
        let users = self.ports.as_ref().and_then(|p| p.users().ok());
        let users = users.unwrap_or_default();
        self.dialogs.owner = ultar_dialog_core::owner_of(users, self.dialogs.in_front.as_deref());
        self.ask(Question::Owner(a), Some(request));
    }

    fn refresh_admin(&mut self) {
        if let Some(users) = self.ports.as_ref().and_then(|p| p.users().ok()) {
            self.dialogs.admin = users.into_iter().find(|u| u.admin);
        }
    }

    fn run_effects(&mut self, effects: Vec<DialogEffect>) {
        for effect in effects {
            self.run_one(effect);
        }
    }

    fn run_one(&mut self, effect: DialogEffect) {
        let ports = self.ports.clone();
        match effect {
            // what opens after a yes takes the keyboard with the token for this press
            DialogEffect::Reply(id, Answer::Handoff(d))
                if d.accept && self.host.request_activation().is_ok_and(|asked| asked) =>
            {
                self.dialogs.hold(id, d, self.clock.now_ms());
            }
            DialogEffect::Reply(id, answer) => self.reply(id, answer),
            DialogEffect::Verify {
                user,
                method,
                secret,
            } => {
                let (tx, rx) = channel();
                std::thread::spawn(move || {
                    let outcome = ports.and_then(|p| p.verify(&user, method, secret).ok());
                    let _ = tx.send(outcome);
                });
                self.verify = Some(rx);
            }
            DialogEffect::Confirm(key) => {
                let _ = ports.map(|p| p.confirm(&key));
            }
            DialogEffect::Revert(key) => {
                let _ = ports.map(|p| p.revert(&key));
            }
            DialogEffect::Again(key, value) => {
                let _ = ports.map(|p| p.set(&key, value));
            }
        }
    }

    fn reply(&mut self, id: u64, answer: Answer) {
        let Some(call) = self.calls.remove(&id) else {
            return;
        };
        let _ = match answer {
            Answer::Permission(decision) => call.reply(&PermissionReply { decision }),
            Answer::Authenticate(reply) => call.reply(&reply),
            Answer::Keep(_) | Answer::Consent(_) => call.reply(&PermissionReply {
                decision: Decision::Deny,
            }),
            Answer::BtPair(accept) => call.reply(&PairConfirmReply {
                accept,
                passkey: None,
            }),
            Answer::BtPasskey(n) => call.reply(&PairConfirmReply {
                accept: true,
                passkey: Some(n),
            }),
            Answer::Handoff(decision) => call.reply(&decision),
            Answer::DocSign(accept) => call.reply(&DocSignReply { accept }),
            Answer::Print(accept) => call.reply(&PrintAnswer { accept }),
            Answer::Forget(forget) => call.reply(&ForgetReply { forget }),
            Answer::DrivePassword(password) => call.reply(&DrivePassword { password }),
        };
    }

    fn event(&mut self, event: HostEvent) -> Result<(), AppError> {
        if self
            .call_band
            .event(&self.host, self.ports.as_ref(), &event)
        {
            return Ok(());
        }
        let effects = match event {
            HostEvent::Action(id, action) => self.action(id, action.node, &action.kind),
            HostEvent::Key(_, Key::Escape, _) => self.dialogs.dismiss(),
            HostEvent::Compositor(Event::WindowList { windows }) => {
                self.windows(windows);
                Vec::new()
            }
            HostEvent::Compositor(Event::ActivationToken { token }) => {
                if let Some((id, d)) = self.dialogs.token(token) {
                    self.reply(id, Answer::Handoff(d));
                }
                Vec::new()
            }
            _ => Vec::new(),
        };
        self.run_effects(effects);
        Ok(())
    }

    fn action(
        &mut self,
        id: SurfaceId,
        node: ultar_ui::ui::NodeId,
        kind: &ActionKind,
    ) -> Vec<DialogEffect> {
        let target = self.host.view(id).and_then(|v| v.target(node)).cloned();
        let q = self.dialogs.current().map(|e| &e.question);
        let keep = matches!(q, Some(Question::Keep { .. }));
        let now = self.clock.now_ms();
        let yes = match q {
            Some(Question::Handoff(_)) => self.dialogs.accept_offer(),
            other => accept(other),
        };
        let typing = self.dialogs.passkey_wanted();
        let drive = self.dialogs.drive_password_wanted().is_some();
        match (target, kind) {
            (Some(Target::Confirm), ActionKind::Activated)
            | (Some(Target::Password), ActionKind::Submitted)
                if typing =>
            {
                self.submit_passkey(id)
            }
            (Some(Target::Confirm), ActionKind::Activated)
            | (Some(Target::Password | Target::PasswordAgain), ActionKind::Submitted)
                if drive =>
            {
                self.submit_drive_password(id)
            }
            (Some(Target::AllowOnce), ActionKind::Activated) => self.dialogs.answer(yes),
            (Some(Target::AllowAlways), ActionKind::Activated) => self
                .dialogs
                .answer(Answer::Permission(Decision::AllowAlways)),
            (Some(Target::Deny), ActionKind::Activated) => self.dialogs.dismiss(),
            (Some(Target::ShareWhat), ActionKind::Selected(i)) => {
                self.dialogs.share.choose(*i);
                Vec::new()
            }
            (Some(Target::MoreTime), ActionKind::Activated) => self.dialogs.more_time(now),
            (Some(Target::Confirm), ActionKind::Activated) if keep => {
                self.dialogs.answer(Answer::Keep(true))
            }
            (Some(Target::Confirm), ActionKind::Activated)
            | (Some(Target::Password), ActionKind::Submitted) => self.submit(id, now),
            _ => Vec::new(),
        }
    }

    /// The number typed for a Bluetooth device: six digits answer; anything else empties the
    /// field and the question stays.
    fn submit_passkey(&mut self, id: SurfaceId) -> Vec<DialogEffect> {
        let Some(view) = self.host.view_mut(id) else {
            return Vec::new();
        };
        let Some(field) = view.node(&Target::Password) else {
            return Vec::new();
        };
        let text = view.ui.text(field).unwrap_or_default().to_owned();
        let _ = view.ui.set_text(field, "");
        self.dialogs.submit_passkey(&text).unwrap_or_default()
    }

    /// Takes what was typed for a drive out of the fields (wiped).
    fn submit_drive_password(&mut self, id: SurfaceId) -> Vec<DialogEffect> {
        let Some(view) = self.host.view_mut(id) else {
            return Vec::new();
        };
        let mut take = |target: Target| {
            let Some(field) = view.node(&target) else {
                return Secret::default();
            };
            let text = view.ui.text(field).unwrap_or_default().to_owned();
            let _ = view.ui.set_text(field, "");
            Secret::new(text)
        };
        let (first, second) = (take(Target::Password), take(Target::PasswordAgain));
        self.dialogs.submit_drive_password(first, &second)
    }

    /// Takes the password out of the field (wiped) for `auth.verify`.
    fn submit(&mut self, id: SurfaceId, now: u64) -> Vec<DialogEffect> {
        let Some(view) = self.host.view_mut(id) else {
            return Vec::new();
        };
        let Some(field) = view.node(&Target::Password) else {
            return Vec::new();
        };
        let secret = Secret::new(view.ui.text(field).unwrap_or_default().to_owned());
        let _ = view.ui.set_text(field, "");
        self.dialogs.submit_password(secret, now)
    }

    /// Shows the current question (a new surface for a new question: its frame title
    /// names the requester).
    fn show(&mut self) -> Result<(), AppError> {
        let now = self.clock.now_ms();
        if self.dialogs.asks_to_view() && self.windows_until.is_some_and(|t| now < t) {
            return Ok(()); // one look, with the windows in it
        }
        let signature = self.dialogs.current().map(|e| {
            let remaining = e.deadline_ms.saturating_sub(now).div_ceil(1000);
            let remaining = if matches!(e.question, Question::Keep { .. }) {
                remaining
            } else {
                0
            };
            let wrong = self
                .dialogs
                .wrong_until
                .map_or(0, |t| t.saturating_sub(now).div_ceil(1000) + 1);
            let wrong = wrong + u64::from(self.dialogs.drive_problem.map_or(0, |p| p.1));
            (e.id, remaining, self.dialogs.checking, wrong)
        });
        if signature.is_some() && signature == self.shown_as {
            return Ok(());
        }
        self.shown_as = signature;
        let current = self.dialogs.current().map(|e| e.id);
        let tr = crate::i18n::translator_or_keys(self.look.lang);
        let built = view::build(&self.dialogs, self.clock.now_ms(), self.look, &tr)?;
        match (built, self.shown) {
            (Some(v), Some((surface, shown))) if Some(shown) == current => {
                let size = v.ui.size();
                let focus = self.host.view(surface).and_then(|old| old.ui.focused());
                self.host.replace(surface, v, Some(size));
                restore_focus(&mut self.host, surface, focus);
            }
            (Some(v), shown) => {
                if let Some((surface, _)) = shown {
                    self.host.close(surface)?;
                }
                let size: Size = v.ui.size();
                let title = view::frame_title(&self.dialogs, &tr);
                let config = WindowConfig::with_role(Role::SystemDialog, &title, false);
                let surface = self.host.open(&config, v, Some(size))?;
                self.shown = current.map(|c| (surface, c));
            }
            (None, Some((surface, _))) => {
                self.host.close(surface)?;
                self.shown = None;
            }
            (None, None) => {}
        }
        Ok(())
    }
}

/// Keeps the keyboard where it was when a dialog's tree is rebuilt (the countdown).
fn restore_focus(host: &mut Host, surface: SurfaceId, focus: Option<ultar_ui::ui::NodeId>) {
    if let (Some(view), Some(node)) = (host.view_mut(surface), focus) {
        let _ = view.ui.focus(node);
    }
}

/// Runs the dialog service on the system clock.
pub fn run(options: &Options, stop: &dyn Fn() -> bool) -> Result<(), AppError> {
    let mut app = DialogApp::start(options, Arc::new(SystemClock::default()))?;
    app.run(stop)
}

/// The answer "Allow" / "Pair" / "Sign" / "Print" / "Forget" gives for `question` (an offer
/// of another device: `Dialogs::accept_offer`).
fn accept(question: Option<&Question>) -> Answer {
    match question {
        Some(Question::BtPair(_)) => Answer::BtPair(true),
        Some(Question::DocSign(_)) => Answer::DocSign(true),
        Some(Question::Print(_)) => Answer::Print(true),
        Some(Question::Forget(_)) => Answer::Forget(true),
        Some(Question::Consent(_)) => Answer::Consent(true),
        _ => Answer::Permission(Decision::AllowOnce),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn auth_results_are_distinct() {
        use ultar_bus::messages::sysdialog::AuthResult;
        assert_ne!(AuthResult::Authorized, AuthResult::Cancelled);
    }
}
