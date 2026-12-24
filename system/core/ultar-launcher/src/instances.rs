//! Running instances: start (one per app and role), stop, the end of a
//! run, restarts of background services and the shutdown.

use crate::appid::AppId;
use crate::error::LaunchError;
use crate::launcher::{app_id, lock, Core, Launcher};
use crate::manifest::Restart;
use crate::open::Opening;
use crate::plan::{self, Prepared};
use crate::policy::{History, Next};
use crate::spawn::{self, Events, Handshake, START_DEADLINE};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_bus::messages::foreign::AndroidLine;
use ultar_bus::messages::launcher::{
    Exit, InstanceState, InstanceStatus, Role, StartReply, StopReply,
};
use ultar_service::log::output::Stream;
use ultar_service::log::{Level, Record};
use ultar_sys::cell::{send_signal, StopSignal};

/// Key of an instance.
pub(crate) type Key = (AppId, Role);

/// How earlier runs of an instance ended.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Ends {
    /// How often it was started again.
    pub(crate) restarts: u32,
    pub(crate) last: Option<Exit>,
}

/// One instance (app and role).
#[derive(Debug)]
pub(crate) struct Instance {
    pub(crate) state: InstanceState,
    /// The app's process id as the launcher sees it (shown, never signalled).
    pub(crate) pid: u32,
    /// Stage 1, the launcher's own child: the only process signalled (0: none).
    pub(crate) helper: u32,
    /// The memory group of this instance's role, below the app's group
    /// (`apps/<app>/<role>`; the last resort of a stop).
    pub(crate) group: Option<std::path::PathBuf>,
    /// Steps of a stop taken: 0 `SIGTERM`, 1 end the cell, 2 hard end.
    pub(crate) escalated: u8,
    /// When the run began (the restart rules count short runs).
    pub(crate) started: Instant,
    pub(crate) generation: u64,
    pub(crate) ends: Ends,
    pub(crate) history: History,
    pub(crate) requested: bool,
    /// Stopped to start again at once: the app was updated while this run held the version
    /// before (a background service, OFFEN-PLAN 2.14).
    pub(crate) renew: bool,
    pub(crate) deadline: Option<Instant>,
    pub(crate) restart: Option<Restart>,
    /// Where further windows are asked for, while the cell takes them ([`crate::cell::more`]).
    pub(crate) more: Option<crate::open::Further>,
    /// The light sleep of this run (`crate::sleep`).
    pub(crate) nap: crate::sleep::Nap,
}

impl Instance {
    pub(crate) fn new(generation: u64, restart: Option<Restart>) -> Self {
        Self {
            state: InstanceState::Starting,
            pid: 0,
            helper: 0,
            group: None,
            escalated: 0,
            started: Instant::now(),
            generation,
            ends: Ends::default(),
            history: History::default(),
            requested: false,
            renew: false,
            deadline: None,
            restart,
            more: None,
            nap: crate::sleep::Nap::off(),
        }
    }

    pub(crate) fn status(&self, role: Role) -> InstanceStatus {
        InstanceStatus {
            role,
            state: self.state,
            pid: self.pid,
            restarts: self.ends.restarts,
            last_exit: self.ends.last,
        }
    }

    /// Asks the instance to end (`hard`: the whole cell at once). Only
    /// stage 1 is signalled; it passes the request on.
    pub(crate) fn stop(&mut self, hard: bool, grace: Duration, now: Instant) -> bool {
        match self.state {
            InstanceState::Starting | InstanceState::Running | InstanceState::Stopping => {
                // a held cell takes no signal: it goes on first
                self.nap.rouse(now);
                self.requested = true;
                if self.helper != 0 {
                    let signal = if hard {
                        StopSignal::KillRequest
                    } else {
                        StopSignal::Terminate
                    };
                    let _ = send_signal(self.helper, signal);
                }
                if hard {
                    self.escalated = self.escalated.max(1);
                }
                if self.state != InstanceState::Stopping || hard {
                    self.deadline = Some(now + grace);
                }
                self.state = InstanceState::Stopping;
                true
            }
            InstanceState::Backoff => {
                self.state = InstanceState::Stopped;
                self.deadline = None;
                false
            }
            _ => false,
        }
    }

    /// The next step of a stop whose deadline passed: end the cell, then
    /// end stage 1. At the hard end it returns the role's memory group,
    /// which the caller empties once it let go of the launcher's lock
    /// ([`crate::cleanup::end_group`] waits; review R2-3).
    pub(crate) fn escalate(&mut self, grace: Duration, now: Instant) -> Option<std::path::PathBuf> {
        self.nap.rouse(now);
        if self.escalated == 0 {
            self.escalated = 1;
            self.deadline = Some(now + grace);
            if self.helper != 0 {
                let _ = send_signal(self.helper, StopSignal::KillRequest);
            }
            return None;
        }
        self.escalated = 2;
        self.deadline = None;
        if self.helper != 0 {
            let _ = send_signal(self.helper, StopSignal::Kill);
        }
        self.group.clone()
    }
}

/// Reports of one watched instance.
struct Watcher {
    launcher: Arc<Launcher>,
    key: Key,
    generation: u64,
    log_name: String,
    /// A line of the app is with the service for apps from other systems right now.
    relaying: Arc<std::sync::atomic::AtomicBool>,
}

/// Longest wait for the answer to an Android app's line: the person may be asked in the
/// system dialog.
const RELAY_WAIT: Duration = Duration::from_secs(62);
/// Longest wait for telling the service that an Android app ended.
const ENDED_WAIT: Duration = Duration::from_secs(2);

/// Whether the lines of the app `key` are passed on: the UI of an Android app, which the
/// service for apps from other systems registered under `foreign.apk-…`.
pub(crate) fn relays(key: &Key) -> bool {
    key.1 == Role::Ui && key.0.as_str().starts_with("foreign.apk-")
}

fn relay_line_ok(line: &str) -> bool {
    line.len() <= ultar_bus::messages::foreign::MAX_ANDROID_LINE
        && line.bytes().all(|b| b.is_ascii_graphic() || b == b' ')
        // `ended` is the launcher's own word, never an app's
        && line != "ended"
}

impl Events for Watcher {
    fn relay(&self, line: &str, back: &spawn::Back) {
        use std::sync::atomic::Ordering;
        if !relay_line_ok(line) || self.relaying.swap(true, Ordering::SeqCst) {
            // one line at a time: an app cannot queue questions to the person
            return back.write("error");
        }
        let call = AndroidLine {
            id: self.key.0.as_str().to_owned(),
            line: line.to_owned(),
        };
        let (launcher, relaying) = (Arc::clone(&self.launcher), Arc::clone(&self.relaying));
        let answer_to = back.clone();
        let started = std::thread::Builder::new()
            .name("ultar-launcher-relay".into())
            .stack_size(128 * 1024)
            .spawn(move || {
                let client = lock(&launcher.bus).clone();
                let answer = client
                    .and_then(|c| c.call(&call, RELAY_WAIT).ok())
                    .map(|r| r.answer);
                relaying.store(false, Ordering::SeqCst);
                answer_to.write(answer.as_deref().unwrap_or("error"));
            });
        if started.is_err() {
            self.relaying.store(false, Ordering::SeqCst);
            back.write("error");
        }
    }

    fn line(&self, stream: Stream, text: &str) {
        let mut output = lock(&self.launcher.output);
        output.push(&self.log_name, stream, text);
        output.pump(Instant::now());
    }

    fn ended(&self, exit: Exit) {
        if relays(&self.key) {
            // "this time only" and the app's notifications end with the app
            let call = AndroidLine {
                id: self.key.0.as_str().to_owned(),
                line: "ended".to_owned(),
            };
            if let Some(client) = lock(&self.launcher.bus).clone() {
                let _ = client.call(&call, ENDED_WAIT);
            }
        }
        self.launcher.ended(&self.key, self.generation, exit);
    }
}

fn exit_record(key: &Key, exit: Exit) -> Record {
    let (word, value) = match exit {
        Exit::Code(code) => ("code", code),
        Exit::Signal(signal) => ("signal", signal),
        Exit::Setup(code) => ("setup", code),
    };
    Record::new(Level::Info, "launcher.ended")
        .id_or_invalid("app", key.0.as_str())
        .word("role", key.1.word())
        .word("how", word)
        .signed("value", i64::from(value))
}

impl Core {
    /// Whether a process of the app `id` exists (any role).
    pub(crate) fn live(&self, id: &AppId) -> bool {
        self.instances
            .iter()
            .any(|((app, _), i)| app == id && i.state.is_active())
    }

    pub(crate) fn active(&self) -> usize {
        self.instances
            .values()
            .filter(|i| i.state.is_active())
            .count()
    }

    /// An app whose signer was revoked does not start (nor start again, [`crate::revoked`]).
    fn signer_may_start(&self, id: &AppId) -> Result<(), LaunchError> {
        match self.store.state.get(id).filter(|e| e.installed) {
            Some(entry) if entry.profile != crate::profile::ProfileName::Foreign => {
                crate::revoked::may_start(&self.config, &entry.signer).map_err(LaunchError::Package)
            }
            _ => Ok(()),
        }
    }

    /// Reserves the instance `key` for a start; `Err(Some(reply))`: it runs.
    fn reserve(
        &mut self,
        key: &Key,
        opening: &Opening,
        again: bool,
    ) -> Result<(Prepared, u64), Result<StartReply, LaunchError>> {
        if self.stopping {
            return Err(Err(LaunchError::ShuttingDown));
        }
        if self.removing.contains(&key.0) {
            return Err(Err(LaunchError::Busy));
        }
        let to_open = self.check_opening(key, opening).map_err(Err)?;
        let may_sleep = self.may_sleep(key);
        if let Some(i) = self.instances.get_mut(key).filter(|i| i.state.is_active()) {
            // the app is asked for: it goes on before anything is answered
            i.nap.rouse(Instant::now());
            // a URI or a second window: another process of the app in its running cell, where
            // the app is made for that (`[open] extra_process`)
            let more = opening.uri.is_some() || (opening.new_window && to_open);
            if more && !i.open_more(opening) {
                return Err(Err(LaunchError::NoOpen));
            }
            return Err(Ok(StartReply {
                state: i.state,
                pid: i.pid,
                already: true,
                opened: more,
            }));
        }
        if self.active() >= self.config.max_running as usize {
            return Err(Err(LaunchError::Limit));
        }
        self.signer_may_start(&key.0).map_err(Err)?;
        let prepared = plan::prepare(self, &key.0, key.1, opening).map_err(Err)?;
        self.generation += 1;
        let generation = self.generation;
        let instance = self
            .instances
            .entry(key.clone())
            .or_insert_with(|| Instance::new(generation, prepared.restart));
        if again {
            instance.ends.restarts = instance.ends.restarts.saturating_add(1);
        } else {
            instance.history.reset();
        }
        instance.generation = generation;
        instance.restart = prepared.restart;
        instance.state = InstanceState::Starting;
        instance.requested = false;
        instance.deadline = None;
        instance.pid = 0;
        instance.helper = 0;
        instance.escalated = 0;
        instance.group = prepared.plan.group_dir.clone();
        instance.started = Instant::now();
        instance.nap =
            crate::sleep::Nap::for_cell(instance.group.as_deref(), may_sleep, instance.started);
        Ok((prepared, generation))
    }
}

/// What the cell of `key` gets as its standard input, and where in it the files channel is.
fn input_of(key: &Key, more_windows: bool) -> (spawn::Input, Option<&'static str>) {
    if relays(key) {
        (spawn::Input::Relay, Some(ultar_bus::cellfiles::ARRIVES))
    } else if crate::cellfiles::has_channel(key) {
        (spawn::Input::Files, Some("0"))
    } else if more_windows {
        (spawn::Input::More, None)
    } else {
        (spawn::Input::Null, None)
    }
}

impl Launcher {
    pub(crate) fn start_key(
        self: &Arc<Self>,
        key: Key,
        opening: &Opening,
        again: bool,
    ) -> Result<StartReply, LaunchError> {
        let (mut prepared, generation) = match lock(&self.core).reserve(&key, opening, again) {
            Ok(reserved) => reserved,
            Err(answer) => return answer,
        };
        let (input, files) = input_of(&key, prepared.plan.limits.more_windows);
        if let Some(place) = files {
            let name = ultar_bus::cellfiles::CHANNEL_ENV.to_owned();
            prepared.env.push((name, place.to_owned()));
        }
        let spawned = spawn::spawn(&self.helper, &prepared.plan, &prepared.env, input);
        let Ok(mut spawned) = spawned else {
            self.ended(
                &key,
                generation,
                Exit::Setup(crate::cell::CellFailure::Spawn as i32),
            );
            return Err(LaunchError::StartFailed);
        };
        self.spawned(&key, generation, &spawned);
        let handshake = spawned.handshake(Instant::now() + START_DEADLINE);
        self.serve_cell(&key, spawned.take_files());
        if let Some(cell) = spawned.take_more() {
            self.takes_more(&key, generation, cell, prepared.room);
        }
        let running = match handshake {
            Handshake::Running(pid) => Some(pid).filter(|pid| self.running(&key, generation, *pid)),
            Handshake::Failed(_) | Handshake::Lost => None,
        };
        if running.is_none() {
            // the cell is ended (or ends); the watcher reaps stage 1 and
            // reports the end
            spawned.abort();
        }
        if spawned.watch(self.watcher(&key, generation)).is_err() {
            self.ended(
                &key,
                generation,
                Exit::Setup(crate::cell::CellFailure::Spawn as i32),
            );
            return Err(LaunchError::StartFailed);
        }
        let pid = running.ok_or(LaunchError::StartFailed)?;
        self.logger.emit(
            Record::new(Level::Info, "launcher.started")
                .id_or_invalid("app", key.0.as_str())
                .word("role", key.1.word())
                .count("pid", u64::from(pid)),
        );
        Ok(StartReply {
            state: InstanceState::Running,
            pid,
            already: false,
            opened: opening.uri.is_some(),
        })
    }

    /// Stage 1 of `key` exists: a stop from now on reaches it.
    fn spawned(&self, key: &Key, generation: u64, spawned: &spawn::Spawned) {
        let mut core = lock(&self.core);
        let grace = core.config.stop_grace;
        if let Some(i) = core
            .instances
            .get_mut(key)
            .filter(|i| i.generation == generation)
        {
            i.helper = spawned.helper();
            i.deadline = Some(Instant::now() + START_DEADLINE + grace);
        }
    }

    /// The cell of `key` runs with `pid`; `false` when a stop was asked for
    /// meanwhile (the caller ends the cell).
    fn running(&self, key: &Key, generation: u64, pid: u32) -> bool {
        let mut core = lock(&self.core);
        let stopping = core.stopping;
        let grace = core.config.stop_grace;
        let Some(i) = core
            .instances
            .get_mut(key)
            .filter(|i| i.generation == generation)
        else {
            return false;
        };
        i.pid = pid;
        if i.requested || stopping {
            // the caller ends the cell (stage 1 is asked to)
            i.state = InstanceState::Stopping;
            i.escalated = 1;
            i.deadline = Some(Instant::now() + grace);
            return false;
        }
        i.state = InstanceState::Running;
        i.deadline = None;
        true
    }

    fn watcher(self: &Arc<Self>, key: &Key, generation: u64) -> Arc<dyn Events> {
        Arc::new(Watcher {
            launcher: Arc::clone(self),
            key: key.clone(),
            generation,
            log_name: key.0.log_name(),
            relaying: Arc::default(),
        })
    }

    /// Stops `role` of `app` (a service stays stopped).
    pub fn stop(&self, app: &str, role: Role) -> Result<StopReply, LaunchError> {
        let id = app_id(app)?;
        let mut core = lock(&self.core);
        core.installed(&id)?;
        let grace = core.config.stop_grace;
        let state = match core.instances.get_mut(&(id, role)) {
            Some(i) => {
                i.stop(false, grace, Instant::now());
                i.state
            }
            None => InstanceState::Stopped,
        };
        self.wake.notify_all();
        Ok(StopReply { state })
    }

    /// The background service of `id` runs a version before the installed one (the app was
    /// just updated): it is asked to end and started again as soon as it ended – with the
    /// installed version. `false`: no service of the app runs.
    pub fn renew_service(&self, id: &AppId) -> bool {
        let mut core = lock(&self.core);
        let grace = core.config.stop_grace;
        let Some(i) = core.instances.get_mut(&(id.clone(), Role::Service)) else {
            return false;
        };
        if !matches!(i.state, InstanceState::Starting | InstanceState::Running) {
            return false;
        }
        i.renew = i.stop(false, grace, Instant::now());
        let renewed = i.renew;
        drop(core);
        self.wake.notify_all();
        renewed
    }

    /// Asks every instance of `id` to end; returns how many were running.
    pub(crate) fn stop_all_locked(&self, core: &mut Core, id: &AppId, hard: bool) -> u32 {
        let grace = core.config.stop_grace;
        let now = Instant::now();
        let stopped = core
            .instances
            .iter_mut()
            .filter(|(key, _)| &key.0 == id)
            .map(|(_, i)| u32::from(i.stop(hard, grace, now)))
            .sum();
        self.wake.notify_all();
        stopped
    }

    /// An instance ended (from its watcher).
    pub(crate) fn ended(&self, key: &Key, generation: u64, exit: Exit) {
        let mut core = lock(&self.core);
        let stopping = core.stopping;
        let Some(i) = core
            .instances
            .get_mut(key)
            .filter(|i| i.generation == generation)
        else {
            return;
        };
        let now = Instant::now();
        let ran = now.saturating_duration_since(i.started);
        let next = i
            .history
            .after_end(key.1, i.restart, exit, i.requested || stopping, ran, now);
        i.ends.last = Some(exit);
        i.nap.ended();
        i.more = None;
        i.pid = 0;
        // reported before stage 1 is reaped: no signal goes to its number later
        i.helper = 0;
        i.escalated = 0;
        (i.state, i.deadline) = match next {
            _ if std::mem::take(&mut i.renew) && !stopping => (InstanceState::Backoff, Some(now)),
            Next::Stay(state) => (state, None),
            Next::RestartAt(at) => (InstanceState::Backoff, Some(at)),
        };
        // the version before, kept for an app that was updated while it ran
        let gone = !core.live(&key.0);
        if gone {
            core.sizes.forget(&key.0);
            if let Some(root) = &core.config.paths.apps.programs_root {
                crate::programs::drop_old(root, &key.0);
            }
        }
        drop(core);
        if gone {
            // empty "save as" files and unfinished save copies it left (OFFEN 9.15)
            let app = ultar_bus::messages::launcher::launcher_id(key.0.as_str());
            self.handover
                .app_ended(&crate::rightsfile::bus_identity(app));
        }
        self.logger.emit(exit_record(key, exit));
        self.wake.notify_all();
    }
}

#[cfg(test)]
mod relay_tests {
    use super::*;

    #[test]
    fn only_the_ui_of_an_android_app_is_passed_on() {
        let key = |id: &str, role| (AppId::new(id).unwrap(), role);
        assert!(relays(&key("foreign.apk-chat", Role::Ui)));
        assert!(!relays(&key("foreign.apk-chat", Role::Service)));
        assert!(!relays(&key("foreign.deb-mousepad", Role::Ui)));
        assert!(!relays(&key("foreign.exe-apk-tool", Role::Ui)));
        assert!(!relays(&key("files", Role::Ui)));
    }

    #[test]
    fn every_app_of_another_system_has_a_way_to_the_persons_files() {
        let input = |id: &str, role, more| input_of(&(AppId::new(id).unwrap(), role), more);
        let arrives = ultar_bus::cellfiles::ARRIVES;
        let of_android = input("foreign.apk-chat", Role::Ui, false);
        assert_eq!(of_android, (spawn::Input::Relay, Some(arrives)));
        for id in ["foreign.deb-mousepad", "foreign.exe-notepad"] {
            let way = input(id, Role::Ui, false);
            assert_eq!(way, (spawn::Input::Files, Some("0")), "{id}");
        }
        assert_eq!(input("editor", Role::Ui, true), (spawn::Input::More, None));
        assert_eq!(input("editor", Role::Ui, false), (spawn::Input::Null, None));
    }

    #[test]
    fn a_passed_on_line_is_short_printable_and_never_the_launchers_own_word() {
        assert!(relay_line_ok("ask android.permission.CAMERA"));
        assert!(relay_line_ok("notify 3 61 -"));
        assert!(!relay_line_ok("ended"));
        assert!(!relay_line_ok("ask android.permission.CAMERA\u{1b}[2J"));
        assert!(!relay_line_ok("ask \u{0645}"));
        assert!(!relay_line_ok(
            &"a".repeat(ultar_bus::messages::foreign::MAX_ANDROID_LINE + 1)
        ));
    }
}
