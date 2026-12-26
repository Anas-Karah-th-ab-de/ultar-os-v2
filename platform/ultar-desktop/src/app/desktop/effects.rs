//! Running the shell's effects and keeping the surfaces in step with its state.

use super::{screen, DesktopApp, PopupSurface, TOKEN_WAIT_MS};
use crate::app::AppError;
use crate::model::services::Call;
use crate::model::{Open, QuickPage};
use crate::ports::services::{Answer, ServicesPort};
use crate::ports::{DisplayPort, LauncherPort, LockPort, PortError, SettingsPort};

/// Sender of the shell's own notices.
const SHELL: &str = "org.ultar.shell";
use crate::shell::{build_bar, build_popup, Effect, Outcome};
use ultar_bus::messages::display_service::Projection;
use ultar_surface::client::WindowConfig;
use ultar_surface::proto::{Request, Role, SurfaceId, WindowAction};

/// A rebuilt join dialog keeps what was typed: the text moves from the old field (emptied,
/// its buffer wiped) into the new one.
fn carry_password(old: &mut crate::view::View, new: &mut crate::view::View) {
    let target = crate::view::Target::JoinPassword;
    let (Some(from), Some(to)) = (old.node(&target), new.node(&target)) else {
        return;
    };
    let text = old.ui.text(from).unwrap_or_default().to_owned();
    let secret = ultar_bus::messages::auth::Secret::new(text);
    let _ = old.ui.set_text(from, "");
    let _ = new.ui.set_text(to, secret.expose());
}

/// What a page built again keeps of the one it replaces: a typed password and, when only news
/// came into it, how far it was scrolled (a search that finds something else starts at its top).
fn carry_page(
    old: &mut crate::view::View,
    new: &mut crate::view::View,
    (before, now): (Open, Open),
) {
    carry_password(old, new);
    if before == now && !matches!(now, Open::Start(_) | Open::Apps(_)) {
        new.ui.carry_scroll(&old.ui);
    }
}

/// The answers of the sound page, the start surface and the saved networks, which never
/// become a notice: taken into the state; `false` for every other answer. A service that
/// does not offer the saved list, no account service, a level not watched: the surfaces
/// keep what they show (every saved network connects by itself; the session's name;
/// "measuring").
fn quiet_answer(
    d: &mut crate::model::Desktop,
    call: &Call,
    answer: &Result<Answer, PortError>,
) -> bool {
    if let (Call::Day(year, month, day), Ok(Answer::NotDone) | Err(_)) = (call, answer) {
        // the sheet that asked says it itself
        d.svc.more.day_unread = Some((*year, *month, *day));
        return true;
    }
    match answer {
        Ok(Answer::WifiSaved(saved)) => d.svc.wifi.set_saved(saved.clone()),
        Ok(Answer::Account(name)) => d.svc.more.account = name.clone(),
        Ok(Answer::NotDone) | Err(_)
            if matches!(call, Call::Saved | Call::Account | Call::WatchLevel(_)) => {}
        // asked again and again while a call is led here; only the sound page says it
        Ok(Answer::NotDone) | Err(_)
            if *call == Call::Outputs && d.open != Open::Quick(QuickPage::Sound) => {}
        _ => return false,
    }
    true
}

/// The same kind of popup (a display mode panel stays one surface while its mode steps).
fn same_surface(a: Open, b: Open) -> bool {
    a == b
        || matches!(
            (a, b),
            (Open::Projection(_), Open::Projection(_)) | (Open::Start(_), Open::Start(_))
        )
}

/// The request an effect is that only the compositor carries out.
fn asked_of_compositor(effect: &Effect) -> Option<Request> {
    Some(match *effect {
        Effect::Window(window, action) => Request::WindowAction { window, action },
        Effect::Workspace(index) => Request::SwitchWorkspace { index },
        Effect::ToWorkspace(window, index) => Request::MoveToWorkspace { window, index },
        Effect::ToDisplay(window, output) => Request::WindowToOutput { window, output },
        Effect::Beside(window, beside) => Request::WindowBeside { window, beside },
        Effect::Layout(index) => Request::SetKeyboardLayout { index },
        _ => return None,
    })
}

impl DesktopApp {
    /// Runs the effects, then rebuilds what changed.
    pub(super) fn apply(&mut self, outcome: Outcome) -> Result<(), AppError> {
        for effect in &outcome.effects {
            self.run_effect(effect)?;
        }
        self.rebuild(outcome)
    }

    /// Asks for the clipboard's text for the helper's tab "Selection" (OFFEN-PLAN 5.2a).
    fn read_passage(&mut self) -> Result<(), AppError> {
        self.host.read_clipboard()?;
        Ok(())
    }

    fn run_effect(&mut self, effect: &Effect) -> Result<(), AppError> {
        match effect {
            Effect::Launch { app, open } => {
                // The click's activation token first; the launch follows its answer.
                let asked = self.host.request_activation()?;
                let deadline = self.now_ms() + if asked { TOKEN_WAIT_MS } else { 0 };
                self.starts.pending = Some((app.clone(), open.clone(), deadline));
                self.launch_due(None)?;
            }
            Effect::Setting(key, value) => {
                if let Some(link) = &self.link {
                    let _ = link.ports.set(key, value.clone());
                }
            }
            Effect::DisplayMode(mode) => self.choose_display_mode(*mode),
            Effect::Lock => {
                // A lock that did not happen is said, never silent (the lock screen
                // service may be missing or refuse).
                let locked = self.link.as_ref().is_some_and(|l| l.ports.lock().is_ok());
                if !locked {
                    self.say("desk.service.failed");
                }
            }
            Effect::Thumbnails(windows, (max_width, max_height)) => {
                for window in windows {
                    self.host.client.send(&Request::WindowThumbnail {
                        window: *window,
                        max_width: *max_width,
                        max_height: *max_height,
                    })?;
                }
            }
            Effect::ReadPassage => self.read_passage()?,
            Effect::Service(call) if call.ends_session() => self.leave(call)?,
            Effect::Service(call) => self.service(call),
            Effect::History => self.keep_history(),
            e @ (Effect::Shortcuts | Effect::StartPins | Effect::BarPins) => self.keep_places(e),
            Effect::OpenFile { uri, .. } => self.open_file(uri)?,
            Effect::PasteClip(id) => self.paste_clip(*id)?,
            Effect::KeepClips => self.keep_clips(),
            Effect::Window(..)
            | Effect::Workspace(_)
            | Effect::ToWorkspace(..)
            | Effect::ToDisplay(..)
            | Effect::Beside(..)
            | Effect::Layout(_) => {}
        }
        if let Some(request) = asked_of_compositor(effect) {
            self.host.client.send(&request)?;
        }
        Ok(())
    }

    /// The shell's own notice `key`. (Every notice carries the time of day: by it the banners go,
    /// and it stands beside them. Taken from the shell's own running time, a notice was gone
    /// before it was seen and said "00:26" in the list – test VM, 25.12.2026.)
    fn say(&mut self, key: &str) {
        let now = self.shell.clock.now_ms();
        self.shell.d.notes.post_notice(SHELL, key, now);
    }

    /// Keeps the search history beside the shell: save it when `search.history` is on,
    /// delete it when off (nothing is stored then).
    fn keep_history(&mut self) {
        let dir = self.history_dir.as_deref();
        let user = &self.shell.user;
        if self.shell.d.overview.sources.history {
            crate::model::history::save(&self.shell.d.overview.history, dir, user);
        } else {
            crate::model::history::delete(dir, user);
        }
    }

    /// A file of the desktop folder: its default app opens it (the launcher resolves the
    /// URI); no app installed for it, or no launcher, is said in a notice.
    fn open_file(&mut self, uri: &str) -> Result<(), AppError> {
        let app = self.link.as_ref().map(|l| l.ports.resolve(uri));
        let key = match app {
            Some(Ok(Some(app))) => {
                let open = crate::shell::Opening::uri(uri);
                return self.run_effect(&Effect::Launch { app, open });
            }
            Some(Ok(None)) => "desk.desk.no_app",
            _ => "desk.service.failed",
        };
        self.say(key);
        Ok(())
    }

    /// Writes the desktop's shortcuts down beside the shell (read again at the next start).
    /// Keeps the start surface's pins beside the shell.
    fn keep_start_pins(&mut self) {
        let dir = self.history_dir.as_deref();
        crate::model::start::save(&self.shell.d.places.start, dir, &self.shell.user);
    }

    /// Keeps what the person placed beside the shell: the desktop's shortcuts, the start
    /// surface's pins or the bar's pins (OFFEN-PLAN 1.9).
    fn keep_places(&mut self, effect: &Effect) {
        match effect {
            Effect::Shortcuts => self.keep_shortcuts(),
            Effect::StartPins => self.keep_start_pins(),
            _ => {
                let dir = self.history_dir.as_deref();
                let pins = &self.shell.d.places.pinned;
                crate::model::places::save_pins(pins, dir, &self.shell.user);
            }
        }
    }

    fn keep_shortcuts(&mut self) {
        let dir = self.history_dir.as_deref();
        crate::model::places::save(&self.shell.d.places.shortcuts, dir, &self.shell.user);
    }

    /// A call to a system service; its answer goes into the state (outputs, a day's events)
    /// or becomes the shell's notice (saved screenshot, a service that could not).
    fn service(&mut self, call: &Call) {
        let Some(link) = &self.link else {
            return;
        };
        let now = self.shell.clock.now_ms();
        if call.is_slow() {
            if !self.slow.start(&link.ports, call.clone()) && !self.slow.runs(call) {
                self.shell
                    .d
                    .notes
                    .post_notice(SHELL, "desk.service.failed", now);
            }
            return;
        }
        let answer = link.ports.call(call);
        self.take_answer(call, answer, now);
    }

    /// While a call is led here the outputs are known: its banner names the one in use and
    /// offers another.
    pub(super) fn follow_call_outputs(&mut self, now: u64) -> Result<(), AppError> {
        if !self.shell.d.calls.outputs_due(now) {
            return Ok(());
        }
        let before = self.shell.d.calls.clone();
        self.service(&Call::Outputs);
        if self.shell.d.calls == before {
            return Ok(());
        }
        self.rebuild(Outcome::surfaces())
    }

    /// Puts an answer into the state (or the shell's notice).
    fn take_answer(&mut self, call: &Call, answer: Result<Answer, PortError>, now: u64) {
        let d = &mut self.shell.d;
        if quiet_answer(d, call, &answer) {
            return;
        }
        match answer {
            // (the saved networks and the account were taken by `quiet_answer`)
            Ok(Answer::Done | Answer::WifiSaved(_) | Answer::Account(_)) => {}
            Ok(Answer::Outputs(outputs)) => {
                d.svc.outputs_said(outputs, &self.shell.tr);
                crate::model::calls::outputs_known(d, now);
            }
            Ok(Answer::BtDevices(devices)) => d.svc.set_bt_devices(devices),
            Ok(Answer::Networks(networks)) => d.svc.wifi.set_networks(networks),
            Ok(Answer::Known(ssids)) => d.svc.wifi.set_known(ssids),
            Ok(Answer::Joined(_)) => {}
            Ok(Answer::Sent(outcome)) => crate::model::mesh::sent(d, outcome),
            Ok(Answer::Helper(answer)) => {
                // asked in the helper's sheet: the answer goes there, and into a
                // notification only when the sheet was closed meanwhile
                let asked = call.asked().unwrap_or_default();
                let taken = d.overview.helper.answer(asked, answer.clone());
                if taken && d.open == Open::Helper {
                    return;
                }
                // an answer thought in the internet says so in its title
                let cloud = answer.brain == ultar_bus::messages::agent::Brain::Cloud;
                let title = if cloud {
                    "desk.helper.title.cloud"
                } else {
                    "desk.helper.title"
                };
                d.notes.post_said(SHELL, title, answer.text, now);
            }
            Ok(Answer::NotDone) | Err(_) if call.asked().is_some() => {
                let asked = call.asked().unwrap_or_default();
                if d.overview.helper.failed(asked) && d.open == Open::Helper {
                    return;
                }
                d.notes.post_notice(SHELL, "desk.helper.failed", now);
            }
            Ok(Answer::NotDone) | Err(_) if *call == Call::Networks => {
                d.svc.wifi.set_networks(Vec::new());
            }
            Ok(Answer::Day(events)) => {
                if let Call::Day(y, m, day) = call {
                    d.svc.set_day((*y, *m, *day), events);
                }
            }
            Ok(Answer::Saved(_)) => d.notes.post_notice(SHELL, "desk.service.shot_saved", now),
            Ok(Answer::NotDone) | Err(_) => {
                d.notes.post_notice(SHELL, "desk.service.failed", now);
            }
        }
    }

    /// Signing out, restarting or switching off: the windows are asked to close first
    /// (`model/leave.rs`), as with their close button.
    fn leave(&mut self, call: &Call) -> Result<(), AppError> {
        let now = self.now_ms();
        for window in self.shell.d.leave(call.clone(), now) {
            self.host.client.send(&Request::WindowAction {
                window,
                action: WindowAction::Close,
            })?;
        }
        Ok(())
    }

    /// The call that waited for the windows, once none is left (or the person said "anyway").
    pub(super) fn leave_due(&mut self) -> Result<(), AppError> {
        let (now, at) = (self.now_ms(), self.shell.clock.now_ms());
        let (call, told) = self.shell.d.leave_due(now, at);
        if let Some(call) = &call {
            self.service(call);
        }
        if call.is_some() || told {
            self.rebuild(Outcome::surfaces())?;
        }
        Ok(())
    }

    /// The slow calls that finished: their answers into the state, then a rebuild.
    pub(super) fn finish_slow(&mut self) -> Result<(), AppError> {
        for (call, answer) in self.slow.finished() {
            let now = self.shell.clock.now_ms();
            let outcome = match (&call, answer) {
                (Call::Join(ssid, ..) | Call::JoinHidden(ssid, ..), answer) => {
                    let outcome = match answer {
                        Ok(Answer::Joined(o)) => Some(o),
                        _ => None,
                    };
                    let (out, say) = self.shell.joined(ssid, outcome);
                    if say {
                        self.shell
                            .d
                            .notes
                            .post_notice(SHELL, "desk.wifi.join.failed_notice", now);
                    }
                    out
                }
                (_, answer) => {
                    self.take_answer(&call, answer, now);
                    Outcome::surfaces()
                }
            };
            self.apply(outcome)?;
        }
        Ok(())
    }

    /// Takes the typed password out of the join dialog's field (the field is emptied; its
    /// buffer is wiped by the toolkit).
    pub(super) fn take_password(&mut self, id: SurfaceId) -> ultar_bus::messages::auth::Secret {
        let Some(view) = self.host.view_mut(id) else {
            return ultar_bus::messages::auth::Secret::default();
        };
        let Some(field) = view.node(&crate::view::Target::JoinPassword) else {
            return ultar_bus::messages::auth::Secret::default();
        };
        let secret = view.ui.text(field).unwrap_or_default().to_owned();
        let _ = view.ui.set_text(field, "");
        ultar_bus::messages::auth::Secret::new(secret)
    }

    /// Starts the waiting app when its token came or its wait is over.
    pub(super) fn launch_due(&mut self, token: Option<u64>) -> Result<(), AppError> {
        let due = self
            .starts
            .pending
            .as_ref()
            .is_some_and(|(_, _, deadline)| token.is_some() || self.now_ms() >= *deadline);
        if !due {
            return Ok(());
        }
        let now = self.shell.clock.now_ms();
        if let (Some((app, mut open, _)), Some(link)) = (self.starts.pending.take(), &self.link) {
            open.token = token.filter(|t| *t != 0).or(open.token);
            match link.ports.start(&app, &open) {
                Ok(already) => self.started(&app, &open, already),
                // The app cannot take that place: say so (the launcher stays usable).
                Err(PortError::Refused) => {
                    eprintln!("ultar-desktop: launch {app}: refused by the launcher");
                    self.shell.d.notes.post_local(&app, now);
                    self.rebuild(Outcome::surfaces())?;
                }
                Err(PortError::NotStarted) => {
                    eprintln!("ultar-desktop: launch {app}: not started by the launcher");
                }
                // No answer in time: the launcher is there and may still start it (its
                // window comes); the bar stays usable.
                Err(PortError::Slow) => {
                    eprintln!("ultar-desktop: launch {app}: no answer from the launcher in time");
                }
                Err(PortError::Unavailable) => {
                    eprintln!("ultar-desktop: launch {app}: launcher unavailable");
                    self.shell.d.presence.launcher = false;
                    self.rebuild(Outcome::surfaces())?;
                }
            }
        }
        Ok(())
    }

    /// Super+P chose a mode: the display service takes it ("keep?" follows from there) and
    /// gives the compositor the arrangement – the shell itself never does.
    fn choose_display_mode(&mut self, mode: usize) {
        let how = match mode {
            0 => Projection::ThisDeviceOnly,
            1 => Projection::Mirror,
            3 => Projection::SecondOnly,
            _ => Projection::Extend,
        };
        if let Some(link) = &self.link {
            if let Err(e) = link.ports.project(how) {
                eprintln!("ultar-desktop: display mode not changed: {e:?}");
            }
        }
    }

    /// The displays changed (`display.outputs`, or an output of the compositor): the quick
    /// settings show the brightness of the main display when it has one that can be set.
    pub(super) fn follow_displays(&mut self) {
        let main = super::primary(&self.shell.d.outputs).map(|o| o.name.clone());
        let svc = &mut self.shell.d.svc;
        let id = main.and_then(|name| svc.brightness_of(&name));
        if svc.main_display == id {
            return;
        }
        svc.main_display = id;
        self.shell.d.values.brightness = None;
        let key = super::link::brightness_key(&self.shell.d);
        if let (Some(link), Some(key)) = (&self.link, key) {
            if let Ok(value) = link.ports.get(&key) {
                super::link::apply_setting(&mut self.shell.d, &key, &value);
            }
        }
    }

    /// Builds the bar and the popup again as the outcome says.
    pub(super) fn rebuild(&mut self, outcome: Outcome) -> Result<(), AppError> {
        self.look.theme = self.shell.d.theme;
        let v = self.shell.d.values;
        self.look = self
            .look
            .with_access(v.high_contrast, v.large_text)
            .with_prefs(&self.shell.d.prefs);
        if self.look.lang != self.shell.d.lang {
            // region.language changed: every text, the reading direction and the menus.
            self.shell.set_lang(self.shell.d.lang);
            self.look.lang = self.shell.d.lang;
            self.dress_apps();
        }
        self.look.reduce_motion = v.reduce_motion;
        if let Some(ms) = v.double_click_ms {
            self.look.double_click_ms = ms;
        }
        if outcome.bar {
            let screen = screen(&self.host);
            let view = build_bar(&self.shell, self.look, screen.w)?;
            self.host.replace(self.bar, view, None);
            self.rebuild_side_panels(screen)?;
            self.sync_background()?;
            self.sync_others(true)?;
        }
        // a hidden bar is shown before its popups are opened (`autohide.rs`)
        self.sync_autohide()?;
        if outcome.popup {
            self.sync_popup()?;
        }
        self.sync_banners()?;
        self.sync_figure()?;
        self.sync_watched()?;
        self.sync_mesh_toasts()
    }

    fn sync_popup(&mut self) -> Result<(), AppError> {
        let (bar, screen) = self.here();
        let open = self.shell.d.open;
        let opening = !self.popup.is_some_and(|p| same_surface(p.open, open));
        if opening && matches!(open, Open::Apps(_) | Open::Start(_) | Open::Overview) {
            self.refresh_apps();
        }
        let built = if open == Open::None {
            None
        } else {
            build_popup(&self.shell, self.look, screen)?
        };
        let Some(popup) = built else {
            if let Some(old) = self.popup.take() {
                self.host.close(old.id)?;
                self.host.client.send(&Request::ShellFocus {
                    surface: SurfaceId(0),
                })?;
            }
            self.shell.d.open = Open::None;
            self.side.at = None;
            return Ok(());
        };
        let place = (bar, popup.offset);
        match self.popup {
            Some(p) if same_surface(p.open, open) && (p.bar, p.offset) == place => {
                let mut view = popup.view;
                if let Some(old) = self.host.view_mut(p.id) {
                    carry_page(old, &mut view, (p.open, open));
                }
                self.host.replace(p.id, view, Some(popup.size));
            }
            _ => {
                if let Some(old) = self.popup.take() {
                    self.host.close(old.id)?;
                }
                let role = Role::Popup {
                    parent: bar,
                    x: popup.offset.0,
                    y: popup.offset.1,
                };
                let config = WindowConfig::with_role(role, "", popup.translucent);
                let id = self.host.open(&config, popup.view, Some(popup.size))?;
                self.popup = Some(PopupSurface {
                    id,
                    open,
                    offset: popup.offset,
                    bar,
                });
            }
        }
        if let Some(p) = self.popup {
            self.host
                .client
                .send(&Request::ShellFocus { surface: p.id })?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_nobody_could_read_is_said_in_the_sheet_and_in_no_notice() {
        let mut d = crate::model::Desktop::new(ultar_i18n::Lang::En);
        let (day, date) = (Call::Day(2026, 12, 25), (2026, 12, 25));
        for nothing in [Ok(Answer::NotDone), Err(PortError::Unavailable)] {
            assert!(quiet_answer(&mut d, &day, &nothing));
            assert_eq!(d.svc.more.day_unread, Some(date));
            d.svc.set_day(date, Vec::new());
            assert_eq!(d.svc.more.day_unread, None, "read now");
        }
        assert!(!quiet_answer(&mut d, &day, &Ok(Answer::Day(Vec::new()))));
    }
}
