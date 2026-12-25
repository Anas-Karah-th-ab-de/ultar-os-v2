//! The lock screen program: connected all session (the compositor locks only while a lock
//! screen client is there, COMPOSITOR.md §8a); shows itself when the session locks, locks on
//! `lock.lock`, checks the password with `auth.verify` on a worker thread, asks the session
//! service to let the person in (`lock_session.rs`) and only then sends `Unlock`.

use super::{AppError, Options};
use crate::host::{Host, HostEvent};
use crate::lock::{view, LockEffect, LockState, Stage};
use crate::model::notes::Notes;
use crate::model::time::{Clock, LocalTime, SystemClock};
use crate::ports::bus::BusPorts;
use crate::ports::AuthPort;
use crate::ports::LockCall;
use crate::view::{Look, Target};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::auth::{Outcome as AuthOutcome, Secret};
use ultar_bus::messages::call::CallState;
use ultar_bus::messages::lock::{Lock, LockReply, SERVICE};
use ultar_bus::messages::media::MediaState;
use ultar_bus::messages::net::NetState;
use ultar_bus::messages::notify::Posted;
use ultar_bus::messages::power::PowerActions;
use ultar_bus::messages::session::{SessionOutcome, SessionState};
use ultar_bus::messages::settings::Changed;
use ultar_bus::messages::shell::ShellPerson;
use ultar_bus::{Client, ClientOptions, IncomingRequest, ServiceEndpoint, TypedSubscription};
use ultar_surface::client::WindowConfig;
use ultar_surface::proto::{Event, Request, Role, SurfaceId};
use ultar_ui::event::{ActionKind, Key};
use ultar_ui::geom::Size;
use ultar_ui::tokens::ThemeKind;

/// Application id of the lock screen.
pub const APP_ID: &str = "org.ultar.lock";

/// The running lock screen.
pub struct LockApp {
    pub(super) host: Host,
    /// The state (tests).
    pub state: LockState,
    pub(super) look: Look,
    pub(super) surface: Option<SurfaceId>,
    pub(super) ports: Option<BusPorts>,
    endpoint: Option<ServiceEndpoint>,
    posted: Option<TypedSubscription<Posted>>,
    pub(super) notes: Notes,
    /// Open checks and questions.
    pub(super) pending: Pending,
    pub(super) clock: Arc<dyn Clock>,
    pub(super) user: Option<String>,
    /// The last frame showed a wait after a wrong password (one more frame when it ends).
    wait_shown: bool,
    /// The minute since midnight the last frame showed (tests).
    pub clock_shown: u16,
    /// The topics the lock screen follows.
    pub(super) feeds: Feeds,
    /// Which layout announcements are the user's switches (stored in the settings).
    layouts: super::keyboard::LayoutSync,
}

/// Open checks and questions of the lock screen.
pub(super) struct Pending {
    /// `lock.lock` questions waiting for the first frame.
    pub(super) waiting: Vec<IncomingRequest>,
    /// The running password check.
    pub(super) verify: Option<Receiver<Option<AuthOutcome>>>,
    /// The session service lets the person in.
    pub(super) session: Option<Receiver<Option<SessionOutcome>>>,
    /// The person is let in; the lock lifts at this time at the latest (ms).
    pub(super) lift: Option<u64>,
    /// Whose desktop the shell shows.
    pub(super) shown: Option<String>,
    /// Automatic sign-in waits for the first frame it can unlock.
    pub(super) auto: bool,
    /// Automatic sign-in was decided (the account service and the settings answered).
    pub(super) auto_decided: bool,
    /// When automatic sign-in is asked about again (ms).
    pub(super) auto_next_ms: u64,
    /// "Nobody marked" answers so far: at a fresh start the account service takes over the
    /// installer's choice a moment after it first answers, so "nobody" is believed only a few
    /// times in a row (G1 16.12.2026: marked 2 s after the screen had decided "no").
    pub(super) auto_unmarked: u8,
}

/// The topics the lock screen follows: the services' state and the settings changes.
pub(super) struct Feeds {
    /// `power.actions`.
    pub(super) power: Option<TypedSubscription<PowerActions>>,
    /// `media.state`.
    pub(super) media: Option<TypedSubscription<MediaState>>,
    /// `settings.changed` (users.*, emergency.*).
    pub(super) settings: Option<TypedSubscription<Changed>>,
    /// `call.state` (to see the emergency call end).
    pub(super) call: Option<TypedSubscription<CallState>>,
    /// The settings service answered at least once.
    pub(super) settings_known: bool,
    /// Next try to read the settings (ms since the epoch).
    pub(super) next_settings_ms: u64,
    /// `session.state`: whose session this is.
    pub(super) session: Option<TypedSubscription<SessionState>>,
    /// `shell.person`: whose desktop the shell shows.
    pub(super) shell: Option<TypedSubscription<ShellPerson>>,
    /// `net.state` (the status icon).
    pub(super) net: Option<TypedSubscription<NetState>>,
    /// `security.state` (the line "Encrypted · start chain checked").
    pub(super) security: Option<TypedSubscription<ultar_bus::messages::security::SecurityFacts>>,
    /// The emergency call's answer (worker thread).
    pub(super) emergency: Option<Receiver<Option<u32>>>,
}

impl LockApp {
    /// Connects; `user` is the session's user (the first account when `None`).
    pub fn start(
        options: &Options,
        user: Option<String>,
        clock: Arc<dyn Clock>,
    ) -> Result<LockApp, AppError> {
        // The bus first: once the compositor knows a lock provider, `lock.lock` is served.
        let client = options
            .bus
            .as_deref()
            .and_then(|p| Client::connect(p, ClientOptions::named(APP_ID)).ok());
        let endpoint = client.as_ref().and_then(|c| c.register(SERVICE).ok());
        let host = Host::connect(&options.compositor, APP_ID)?;
        let posted = client.as_ref().and_then(|c| c.subscribe::<Posted>().ok());
        let feeds = Feeds::new(client.as_ref());
        let theme = if options.light {
            ThemeKind::Light
        } else {
            ThemeKind::Dark
        };
        let mut app = LockApp {
            host,
            state: LockState {
                owner: user.clone(),
                ..LockState::default()
            },
            look: Look::new(options.lang, theme),
            surface: None,
            ports: client.map(BusPorts::new),
            endpoint,
            posted,
            notes: Notes::default(),
            pending: Pending {
                waiting: Vec::new(),
                verify: None,
                session: None,
                lift: None,
                shown: None,
                auto: false,
                auto_decided: false,
                auto_next_ms: 0,
                auto_unmarked: 0,
            },
            clock,
            user,
            wait_shown: false,
            clock_shown: 0,
            feeds,
            layouts: super::keyboard::LayoutSync::default(),
        };
        app.keyboard_from_settings()?;
        app.read_settings();
        Ok(app)
    }

    /// The input languages of the settings service to the compositor: after a restart the
    /// lock screen is the first client with the right, so the last layout is active at the
    /// sign-in already (the shell does the same when it starts).
    fn keyboard_from_settings(&mut self) -> Result<(), AppError> {
        let wanted = self
            .ports
            .as_ref()
            .and_then(|p| p.login_keyboard().ok().flatten());
        let Some((names, active)) = wanted else {
            return Ok(());
        };
        let (known, index) = &self.state.layouts;
        self.layouts.applied(&names, active, (known, *index));
        self.host
            .client
            .send(&Request::SetKeyboardLayouts { names })?;
        self.host
            .client
            .send(&Request::SetKeyboardLayout { index: active })?;
        Ok(())
    }

    /// Runs until `stop`.
    pub fn run(&mut self, stop: &dyn Fn() -> bool) -> Result<(), AppError> {
        while !stop() {
            self.turn()?;
        }
        Ok(())
    }

    /// One turn.
    pub fn turn(&mut self) -> Result<(), AppError> {
        // The SOS light needs a finer clock than the usual frame pace.
        let tick = if self.state.emergency.sos_active() || self.state.stage == Stage::Opening {
            100
        } else if self.state.stage == Stage::Hidden {
            500
        } else {
            250
        };
        for event in self.host.dispatch(Some(Duration::from_millis(tick)))? {
            self.event(event)?;
        }
        self.bus()?;
        self.follow_settings();
        self.follow_answers()?;
        self.follow_emergency();
        // The countdown after a wrong password, and once more when it ends: the field and the
        // button are usable again (found on the Ultar kernel: they stayed disabled).
        let now = self.clock.now_ms();
        let waiting = self.state.stage == Stage::SignIn && self.state.wait_ms(now) > 0;
        // The clock (G1 24.12.2026: it stood at the minute of the last input).
        let minute = self.state.stage != Stage::Hidden && self.local_min(now) != self.clock_shown;
        if waiting || self.wait_shown || minute || self.state.emergency.sos_active() {
            self.show()?;
        }
        self.wait_shown = waiting;
        self.host.draw()?;
        self.answer_waiting();
        self.finish_auto_login()?;
        Ok(())
    }

    fn bus(&mut self) -> Result<(), AppError> {
        while let Some(Ok(Some(p))) = self.posted.as_ref().map(|s| s.try_recv()) {
            self.notes.add(p);
        }
        let mut changed = false;
        while let Some(Ok(Some(p))) = self.feeds.power.as_ref().map(|s| s.try_recv()) {
            self.state.svc.power_off = p.power_off && !p.needs_admin;
            self.state.svc.restart = p.restart && !p.needs_admin;
            changed = true;
        }
        while let Some(Ok(Some(m))) = self.feeds.media.as_ref().map(|s| s.try_recv()) {
            self.state.svc.media = m
                .now
                .map(|n| (n.title, n.artist, n.playing, n.can_previous, n.can_next));
            changed = true;
        }
        changed |= self.read_net();
        if changed && self.state.stage != Stage::Hidden {
            self.show()?;
        }
        while let Some(Ok(Some(request))) = self.endpoint.as_ref().map(|e| e.try_recv()) {
            if request.decode::<Lock>().is_ok() {
                self.state.locked();
                self.show()?;
                self.pending.waiting.push(request);
            } else {
                let _ = request.fail(ultar_bus::ErrorCode::UnknownMethod);
            }
        }
        Ok(())
    }

    /// `lock.lock` is answered once the lock surface has its first frame (that frame
    /// locks the compositor).
    fn answer_waiting(&mut self) {
        let drawn = self.drawn();
        if drawn || self.state.stage == Stage::Hidden {
            for r in self.pending.waiting.drain(..) {
                let _ = r.reply(&LockReply { locked: drawn });
            }
        }
    }

    /// Whether the lock surface has its first frame (it locks the compositor).
    pub(super) fn drawn(&self) -> bool {
        self.surface
            .and_then(|id| self.host.surface(id))
            .is_some_and(|s| s.window.configure().is_some())
    }

    fn event(&mut self, event: HostEvent) -> Result<(), AppError> {
        match event {
            HostEvent::Compositor(Event::SessionLocked { locked }) => {
                // the helper and voice control follow it (`lock.state`)
                self.tell_locked(locked);
                if locked {
                    self.state.locked();
                } else if self.pending.waiting.is_empty() {
                    self.state.unlocked();
                }
                // (else the echo of the last unlock: somebody asked for the lock since then)
                self.show()
            }
            HostEvent::Compositor(Event::KeyboardLayouts { names, active }) => {
                if let Some(name) = self.layouts.announced(&names, active) {
                    let stored = self
                        .ports
                        .as_ref()
                        .is_some_and(|p| p.lock_call(&LockCall::Layout(name.clone())) == Ok(true));
                    if stored {
                        self.layouts.stored(name);
                    }
                }
                self.state.layouts = (names, active);
                self.show()
            }
            HostEvent::Action(_, action) => self.action(action.node, &action.kind),
            HostEvent::Key(_, key, _) => self.key(&key),
            HostEvent::Resized(..) => self.show(),
            // lock.unlock: a swipe up on the cover shows the sign-in.
            HostEvent::Swipe(_, delta) if -delta.y >= delta.x.abs() => {
                self.state.show_sign_in();
                self.refresh_user();
                self.show()
            }
            _ => Ok(()),
        }
    }

    fn key(&mut self, key: &Key) -> Result<(), AppError> {
        match (self.state.stage, key) {
            (Stage::Cover, _) => self.state.show_sign_in(),
            (Stage::SignIn, Key::Escape) => self.state.back(),
            _ => return Ok(()),
        }
        self.refresh_user();
        self.show()
    }

    fn action(&mut self, node: ultar_ui::ui::NodeId, kind: &ActionKind) -> Result<(), AppError> {
        let Some(id) = self.surface else {
            return Ok(());
        };
        let target = self.host.view(id).and_then(|v| v.target(node)).cloned();
        // another method or user, or back to the cover: what was typed is not carried over
        if matches!(
            target,
            Some(Target::Method | Target::Back | Target::User(_))
        ) {
            self.wipe_secret();
        }
        self.act(target, kind)
    }

    fn act(&mut self, target: Option<Target>, kind: &ActionKind) -> Result<(), AppError> {
        match (target, kind) {
            (Some(Target::Unlock), ActionKind::Activated) => {
                self.state.show_sign_in();
                self.refresh_user();
            }
            (Some(Target::Submit), ActionKind::Activated)
            | (Some(Target::Password), ActionKind::Submitted) => self.submit()?,
            (Some(Target::Method), ActionKind::Activated) => self.state.switch_method(),
            (Some(Target::Back), ActionKind::Activated) => self.state.back(),
            // login.user: another person signs in (the session service learns it after the
            // password check).
            (Some(Target::User(i)), ActionKind::Activated) => {
                self.state.choose_user(i);
            }
            // emergency.on_lock_screen: the panel with what the person chose to show.
            (Some(Target::Emergency), ActionKind::Activated) => {
                self.state.emergency.flip(self.state.prefs.emergency_on);
            }
            (Some(Target::EmergencyCall), ActionKind::Activated) => {
                self.start_emergency_call();
            }
            (Some(Target::EmergencyBack), ActionKind::Activated) => {
                self.state.emergency.open = false;
            }
            (Some(Target::EmergencyOff), ActionKind::Activated) if self.state.svc.power_off => {
                self.service(LockCall::PowerOff);
            }
            (
                Some(t @ (Target::PowerMenu | Target::PowerCancel | Target::PowerRestart)),
                ActionKind::Activated,
            ) => self.power(t),
            (Some(Target::Media(button)), ActionKind::Activated) => {
                self.service(LockCall::Media(button));
            }
            // login.access: the menu, and each switch at once through the narrow right.
            (Some(Target::Access), ActionKind::Activated) => {
                self.refresh_access();
                self.state.access.flip();
            }
            (Some(Target::AccessSwitch(i)), ActionKind::Toggled(on)) => {
                if let Some((key, on)) = self.state.access.toggle(usize::from(i), *on) {
                    self.service(LockCall::Accessibility(key.to_owned(), on));
                    // The lock screen shows the change at once (and keeps it: the settings
                    // service stores it, every start reads it again).
                    self.apply_access();
                }
            }
            (Some(Target::Keyboard), ActionKind::Activated) => {
                let (names, active) = &self.state.layouts;
                let next = (usize::from(*active) + 1) % names.len().max(1);
                self.run_effect(Some(LockEffect::Layout(next as u8)))?;
                return Ok(());
            }
            _ => return Ok(()),
        }
        self.show()
    }

    /// Empties the password field (its buffer is wiped).
    fn wipe_secret(&mut self) {
        let view = self.surface.and_then(|id| self.host.view_mut(id));
        if let Some(view) = view {
            if let Some(field) = view.node(&Target::Password) {
                let _ = view.ui.set_text(field, "");
            }
        }
    }

    /// Takes the typed secret out of the field (the field is wiped) and checks it.
    fn submit(&mut self) -> Result<(), AppError> {
        let Some(id) = self.surface else {
            return Ok(());
        };
        let Some(view) = self.host.view_mut(id) else {
            return Ok(());
        };
        let Some(field) = view.node(&Target::Password) else {
            return Ok(());
        };
        let secret = Secret::new(view.ui.text(field).unwrap_or_default().to_owned());
        let _ = view.ui.set_text(field, "");
        let now = self.clock.now_ms();
        let effect = self.state.submit(secret, now, self.local_min(now));
        self.run_effect(effect)
    }

    pub(super) fn run_effect(&mut self, effect: Option<LockEffect>) -> Result<(), AppError> {
        match effect {
            Some(LockEffect::Verify {
                user,
                method,
                secret,
            }) => {
                let (tx, rx) = channel();
                let ports = self.ports.clone();
                std::thread::spawn(move || {
                    let outcome = ports.and_then(|p| p.verify(&user, method, secret).ok());
                    let _ = tx.send(outcome);
                });
                self.pending.verify = Some(rx);
            }
            Some(LockEffect::Unlock) => {
                if let Some(surface) = self.surface {
                    self.host.client.send(&Request::Unlock { surface })?;
                }
                // Hidden at once: the next show() removes the surface instead of drawing the
                // sign-in once more. Every frame of a lock surface locks (COMPOSITOR.md §8a), so
                // a frame committed after the Unlock locked the session again (found in VMware:
                // the first right password often ended on the cover).
                self.state.unlocked();
            }
            Some(LockEffect::SignIn { user }) => self.ask_session(user),
            Some(LockEffect::Layout(index)) => {
                self.host
                    .client
                    .send(&Request::SetKeyboardLayout { index })?;
            }
            None => {}
        }
        Ok(())
    }

    /// One call to a system service (best effort: a missing service changes nothing).
    pub(super) fn service(&self, call: LockCall) {
        if let Some(ports) = &self.ports {
            let _ = ports.lock_call(&call);
        }
    }

    /// Large text and high contrast of the settings service on every surface of the lock screen.
    fn apply_access(&mut self) {
        if let Some(v) = self.state.access.values {
            self.look = self.look.with_access(v[1], v[0]);
        }
        self.apply_look();
    }

    /// Language, theme, accent and text size of the settings (the lock screen shows the
    /// person's choices from the first frame, and follows a change at once).
    pub(super) fn apply_look(&mut self) {
        let p = &self.state.prefs.look;
        if let Some(lang) = p.lang {
            self.look.lang = lang;
        }
        if let Some(light) = p.light {
            self.look.theme = if light {
                ThemeKind::Light
            } else {
                ThemeKind::Dark
            };
        }
        self.look.accent = ultar_ui::tokens::Accent::parse(&p.accent).unwrap_or_default();
        let large = self.state.access.values.is_some_and(|v| v[0]);
        self.look.text_scale =
            if large { crate::view::LARGE_TEXT } else { 1.0 } * f32::from(p.font_percent) / 100.0;
    }

    /// Offset of the local time: the time zone of the settings, the clock's own until then.
    pub(super) fn offset_s(&self, now_ms: u64) -> i32 {
        self.state.prefs.offset_s(now_ms, self.clock.offset_s())
    }

    /// The accessibility values (the button is disabled without the settings service), at once on the
    /// screen: a settings service that answers only after the first frame, or a switch changed in the
    /// session, showed high contrast on the lock screen only after the next start (OFFEN-PLAN 1.1b).
    fn refresh_access(&mut self) {
        match self.ports.as_ref().map(BusPorts::accessibility) {
            Some(Ok(values)) => self.state.access.reported(&values),
            _ => self.state.access.values = None,
        }
        self.apply_access();
    }

    pub(super) fn refresh_user(&mut self) {
        self.refresh_access();
        let Some(ports) = &self.ports else {
            return;
        };
        if let Ok(users) = ports.users() {
            let wanted = self.user.clone();
            self.state.user = users
                .iter()
                .find(|u| Some(&u.name) == wanted.as_ref())
                .or_else(|| users.first())
                .cloned();
            self.state.users = users;
            // "No user on this device" was shown before the list came; now there is one.
            if self.state.user.is_some()
                && self.state.error == Some(crate::lock::SignInError::NoUser)
            {
                self.state.error = None;
            }
        }
    }

    fn screen(&self) -> Size {
        super::primary(self.host.client.outputs()).map_or(Size::new(1280.0, 800.0), |o| {
            let s = o.scale_milli.max(1) as f32 / 1000.0;
            Size::new(o.width as f32 / s, o.height as f32 / s)
        })
    }

    /// Shows the current stage (or removes the surface when hidden).
    pub(super) fn show(&mut self) -> Result<(), AppError> {
        self.state.caps_lock = self.host.caps_lock();
        self.state.notes = self.notes.counts_by_app();
        let now = self.clock.now_ms();
        self.clock_shown = self.local_min(now);
        let time = LocalTime::at(now, self.offset_s(now));
        let size = self
            .surface
            .and_then(|id| self.host.view(id))
            .map_or_else(|| self.screen(), |v| v.ui.size());
        let built = view::build(
            &self.state,
            (now, time),
            self.look,
            size,
            &crate::i18n::translator_or_keys(self.look.lang),
        )?;
        match (built, self.surface) {
            (Some(mut v), Some(id)) => {
                if let Some(old) = self.host.view_mut(id) {
                    super::lock_carry::carry_secret(old, &mut v);
                }
                self.host.replace(id, v, None);
            }
            (Some(v), None) => {
                let config = WindowConfig::with_role(Role::Lock, "", false);
                self.surface = Some(self.host.open(&config, v, None)?);
            }
            (None, Some(id)) => {
                self.host.close(id)?;
                self.surface = None;
            }
            (None, None) => {}
        }
        Ok(())
    }
}

/// Runs the lock screen on the system clock.
pub fn run(
    options: &Options,
    user: Option<String>,
    stop: &dyn Fn() -> bool,
) -> Result<(), AppError> {
    let mut app = LockApp::start(options, user, Arc::new(SystemClock::default()))?;
    // What the accessibility switches say from the first frame on (they survive a restart).
    app.refresh_access();
    // The user the account service marks signs in at a fresh start without a password.
    app.try_auto_login();
    app.run(stop)
}
