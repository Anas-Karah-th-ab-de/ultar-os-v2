//! The bus service `launcher` (`ultar_bus::messages::launcher`).
//!
//! The broker's policy decides who may call which method (default deny);
//! the shell gets `start`, `stop`, `list`, `permissions`, `grant`,
//! `revoke`. `install` and `uninstall` additionally need the pseudo method
//! `launcher.admin` in the same policy file (read at start and on
//! `SIGHUP`) – and so do `free_items` and `free` –, so a policy line that opens them by mistake – or a pattern
//! like `launcher.*` for the shell – does not make the caller an installer.
//! The Store holds the narrower `launcher.store`: the same four methods, but a new app, an
//! update with new rights and every removal wait for an administrator's confirmation in
//! the system dialog ([`crate::confirm`]).
//! `install_foreign` needs the pseudo method `launcher.foreign` the same way (the
//! service for apps from other systems); with it a caller may also uninstall apps from
//! other systems – never any other app. `job_run` and `job_stop` need the pseudo method
//! `launcher.jobs` (the device mesh: computing jobs in a cell, [`crate::jobs`]);
//! `file_send`, `file_receive` and `file_keep` need `launcher.files` (the device mesh:
//! one open file of the person's areas, [`crate::handover`]). `file_ticket` – "the person
//! chose this file to be sent" – needs `launcher.choice` (the Files window), and like
//! `pick_ticket` it is only answered for a service that holds `launcher.files` and is
//! not the caller. `pick`, `pick_place` and `pick_ticket` need no pseudo method: the person chooses in
//! the Files window what the caller gets; `ask_right` needs none, the person decides in the system
//! dialog ([`crate::askright`]). `file_offer`, `file_discard` and `save_begin`
//! need none either: the caller proves with an open descriptor that it means a file the
//! person chose for it (`file_offer` is also only answered for a service that holds
//! `launcher.files`); `file_offer_arm` – "the person asked to hand over" – is the shell's
//! and the helper's by the bus policy. The file broker ([`crate::places`], OFFEN-PLAN 9.5):
//! `place_*`, `share_list` and `share_remove` need `launcher.places` (the Files window),
//! `share_add` also `launcher.choice`; `peer_list`, `peer_ticket` and `peer_gone` need
//! `launcher.files` (the device mesh: a paired device asks what is shared with it, or is none
//! any more).

use crate::error::LaunchError;
use crate::launcher::{lock, Launcher};
use crate::open::Opening;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::filepick::{with_places, Picked};
use ultar_bus::messages::launcher::Role;
use ultar_bus::messages::launcher::{
    About, Candidates, CandidatesReply, Free, FreeItems, History, InstallCancel, InstallCancelReply,
    JobRun, JobStop, JobStopReply, List, ListReply, Permissions, Resolve, ResolveReply, Rests,
    ShowFile, Start, StartReplyV1, StartV1, Stop, Uninstall, ADMIN_METHOD, CHOICE_METHOD,
    FILES_METHOD, FOREIGN_METHOD, JOBS_METHOD, PEOPLE_METHOD, PLACES_METHOD, SERVICE,
    SESSION_METHOD, STORE_METHOD,
};
use ultar_bus::Message;
use ultar_bus::{Client, ErrorCode, Identity, IncomingRequest, Policy};
use ultar_service::{BusSession, Lifecycle, SessionOptions};

/// Pause before the bus is tried again.
const RETRY: Duration = Duration::from_secs(1);
/// Threads that answer `start` (a start waits up to `START_DEADLINE` for the
/// cell's handshake).
const START_THREADS: usize = 4;
/// Starts that may wait for a free start thread.
const START_QUEUE: usize = 16;
/// The app whose window is the picker of files (`launcher.pick`).
pub(crate) const PICKER_APP: &str = "files";
/// The shell's identity: the desktop and the phone.
const SHELL: &str = "system.shell";

/// Answers `launcher.start` on threads of their own, so a slow cell start
/// never holds up `stop`, `list` or `revoke` on the bus thread (review
/// R2-5). The threads live as long as the launcher: stage 1 of a cell ends
/// with the thread that started it (`PR_SET_PDEATHSIG`), so a start never
/// runs on a short-lived thread.
pub struct StartPool {
    jobs: Option<std::sync::mpsc::SyncSender<IncomingRequest>>,
}

impl StartPool {
    /// `threads` start threads for `launcher` (none: every start is answered
    /// where it arrives).
    pub fn new(launcher: &Arc<Launcher>, threads: usize) -> Self {
        let (jobs, queue) = std::sync::mpsc::sync_channel::<IncomingRequest>(START_QUEUE);
        let queue = Arc::new(Mutex::new(queue));
        let mut started = 0;
        for n in 0..threads {
            let (launcher, queue) = (Arc::clone(launcher), Arc::clone(&queue));
            let spawned = std::thread::Builder::new()
                .name(format!("ultar-launcher-start-{n}"))
                .spawn(move || loop {
                    let next = lock(&queue).recv();
                    let Ok(request) = next else { return };
                    let _ = start(request, &launcher);
                });
            started += usize::from(spawned.is_ok());
        }
        Self {
            jobs: (started > 0).then_some(jobs),
        }
    }

    /// Hands `request` to a start thread; `Some(request)` back when none can
    /// take it now (the caller answers it itself).
    pub fn submit(&self, request: IncomingRequest) -> Option<IncomingRequest> {
        let Some(jobs) = &self.jobs else {
            return Some(request);
        };
        match jobs.try_send(request) {
            Ok(()) => None,
            Err(
                std::sync::mpsc::TrySendError::Full(r)
                | std::sync::mpsc::TrySendError::Disconnected(r),
            ) => Some(r),
        }
    }
}

/// Who may install and uninstall.
#[derive(Default)]
pub struct Admins {
    policy: Option<Policy>,
}

impl Admins {
    /// Installers by `policy`; `None`: nobody (fail closed).
    pub fn new(policy: Option<Policy>) -> Self {
        Self { policy }
    }

    /// Reads the policy file; a missing or faulty file means nobody.
    pub fn load(path: Option<&Path>) -> Self {
        Self::new(path.and_then(|p| Policy::load(p).ok()))
    }

    /// Whether `identity` holds `launcher.admin`.
    pub fn allows(&self, identity: &str) -> bool {
        self.holds(identity, ADMIN_METHOD)
    }

    /// Whether `identity` holds `launcher.store` (installs and removes after a question).
    pub fn allows_store(&self, identity: &str) -> bool {
        self.holds(identity, STORE_METHOD)
    }

    /// Whether `identity` holds `launcher.foreign` (apps from other systems only).
    pub fn allows_foreign(&self, identity: &str) -> bool {
        self.holds(identity, FOREIGN_METHOD)
    }

    /// Whether `identity` holds `launcher.jobs` (computing jobs of the device mesh).
    pub fn allows_jobs(&self, identity: &str) -> bool {
        self.holds(identity, JOBS_METHOD)
    }

    /// Whether `identity` holds `launcher.files` (open files for the device mesh).
    pub fn allows_files(&self, identity: &str) -> bool {
        self.holds(identity, FILES_METHOD)
    }

    /// Whether `identity` holds `launcher.choice` (it speaks for what the person chose
    /// to send: the Files window).
    pub fn allows_choice(&self, identity: &str) -> bool {
        self.holds(identity, CHOICE_METHOD)
    }

    /// Whether `identity` holds `launcher.places` (the file broker: the apps' separated
    /// areas and the person's shares – the Files window).
    pub fn allows_places(&self, identity: &str) -> bool {
        self.holds(identity, PLACES_METHOD)
    }

    /// Whether `caller` may have a ticket made for `service`: a service that may send
    /// files, and never the caller itself (nobody makes its own ticket).
    pub fn sends_for(&self, caller: &str, service: &str) -> bool {
        service != caller && self.allows_files(service)
    }

    fn holds(&self, identity: &str, pseudo: &str) -> bool {
        let Some(policy) = &self.policy else {
            return false;
        };
        Identity::new(identity).is_ok_and(|id| policy.may_call(&id, SERVICE, pseudo))
    }
}

/// Whether the caller of `request` may do what it asks: `install`, `free_items` and `free`
/// need `launcher.admin` or `launcher.store`, `install_foreign` needs `launcher.foreign`,
/// `uninstall` needs one of the three – the third only for an app from another system.
fn permitted(request: &IncomingRequest, admins: &Admins) -> bool {
    let caller = request.caller();
    match request.method() {
        "install" | "install_cancel" | "free_items" | "free" | "cache_items" | "cache_free"
        | "rollback" => admins.allows(caller) || admins.allows_store(caller),
        "install_foreign" => admins.allows_foreign(caller),
        "install_made" => admins.holds(caller, "install_made"),
        "job_run" | "job_stop" => admins.allows_jobs(caller),
        "person_front" | "person_end" | "person_none" => admins.holds(caller, SESSION_METHOD),
        "person_remove" => admins.holds(caller, PEOPLE_METHOD),
        "file_send" | "file_receive" | "file_keep" | "peer_list" | "peer_ticket" | "peer_gone" => {
            admins.allows_files(caller)
        }
        "place_areas" | "place_list" | "place_open" | "place_unlock" | "place_lock"
        | "share_list" | "share_remove" => admins.allows_places(caller),
        "share_add" => admins.allows_places(caller) && admins.allows_choice(caller),
        "file_ticket" => {
            admins.allows_choice(caller)
                && request
                    .decode::<ultar_bus::messages::launcher::FileTicket>()
                    .is_ok_and(|t| admins.sends_for(caller, &t.service))
        }
        "pick_ticket" => request
            .decode::<ultar_bus::messages::launcher::PickTicket>()
            .is_ok_and(|t| admins.sends_for(caller, &t.service)),
        "file_offer" => request
            .decode::<ultar_bus::messages::launcher::FileOffer>()
            .is_ok_and(|t| admins.sends_for(caller, &t.service)),
        "uninstall" => {
            admins.allows(caller)
                || admins.allows_store(caller)
                || (admins.allows_foreign(caller)
                    && request.decode::<Uninstall>().is_ok_and(|u| {
                        crate::appid::AppId::new(&u.app)
                            .is_ok_and(|id| crate::foreign::is_foreign_id(&id))
                    }))
        }
        _ => true,
    }
}

pub(crate) fn code(error: LaunchError) -> ErrorCode {
    ErrorCode::Service(error.code())
}

/// `launcher.start` in its version (version 1: no URI, no `opened`).
fn start(request: IncomingRequest, launcher: &Arc<Launcher>) -> Result<(), ultar_bus::BusError> {
    if request.version() == StartV1::VERSION {
        let Ok(old) = request.decode_raw::<StartV1>() else {
            return request.fail(ErrorCode::BadPayload);
        };
        return match launcher.start(&old.app, old.role, old.activation_token) {
            Ok(r) => request.reply(&StartReplyV1 {
                state: r.state,
                pid: r.pid,
                already: r.already,
            }),
            Err(error) => request.fail(code(error)),
        };
    }
    let caller = request.caller().to_owned();
    request.respond::<Start>(|s| {
        // a request to choose a file, started by the app itself (Settings): framed as one
        let app = ultar_bus::messages::launcher::launcher_id(&s.app);
        let uri = s.uri.map(|uri| match app {
            PICKER_APP => launcher.announce_picker(&caller, PICKER_APP, &uri),
            _ => uri,
        });
        let opening = Opening {
            token: s.activation_token,
            uri,
            new_window: s.new_window,
        };
        let started = launcher.start_opening(&s.app, s.role, &opening);
        // a file the app is started to open is one the person chose for it: the app may
        // offer exactly that file for handing over (`launcher.file_offer`)
        if let (Ok(_), Some(uri)) = (&started, &opening.uri) {
            let identity = crate::rightsfile::bus_identity(app);
            launcher.handover.opened_with(&identity, uri);
            launcher.say_used();
        }
        // the shell has no window to say it in; every other caller has
        if let (Err(error), SHELL) = (&started, &*caller) {
            launcher.start_refused(app, s.role, *error);
        }
        started.map_err(code)
    })
}

/// `launcher.job_run`: checked and given its place here, run on a thread of its own. A
/// job holds that thread until its cell is gone (stage 1 of a cell ends with the thread
/// that started it), and the places for jobs bound the threads.
fn job_run(request: IncomingRequest, launcher: &Arc<Launcher>) {
    let run = match request.decode::<JobRun>() {
        Ok(run) => run,
        Err(ultar_bus::BusError::Malformed) => {
            let _ = request.fail(ErrorCode::BadPayload);
            return;
        }
        Err(error) => {
            let _ = request.fail(error.code());
            return;
        }
    };
    let reserved = match launcher.job_reserve(request.caller(), &run) {
        Ok(reserved) => reserved,
        Err(error) => {
            let _ = request.fail(code(error));
            return;
        }
    };
    let work = move || {
        let _ = match reserved.run() {
            Ok(reply) => request.reply(&reply),
            Err(error) => request.fail(code(error)),
        };
    };
    // no thread: the request and the place are dropped with the work (answer: no reply)
    let _ = std::thread::Builder::new()
        .name("ultar-launcher-job".into())
        .spawn(work);
}

/// `launcher.job_stop`: ends a job of the caller.
fn job_stop(request: IncomingRequest, launcher: &Launcher) -> Result<(), ultar_bus::BusError> {
    let caller = request.caller().to_owned();
    request.respond::<JobStop>(|stop| {
        let stopped = launcher.job_stop(&caller, stop.job);
        Ok(JobStopReply { stopped })
    })
}

/// `launcher.show_file`: Files opens in the folder of one of the caller's own files.
fn show_file(
    request: IncomingRequest,
    launcher: &Arc<Launcher>,
) -> Result<(), ultar_bus::BusError> {
    let caller = request.caller().to_owned();
    request.respond::<ShowFile>(|s| launcher.show_file(&caller, &s.place, PICKER_APP))
}

/// Starts the Files window as the picker for the request in `uri` of `caller` (`launcher.pick`);
/// `own`: only the caller's own writable areas are offered.
pub(crate) fn start_picker(
    launcher: &Arc<Launcher>,
    caller: &str,
    (uri, own): (&str, bool),
) -> bool {
    let mut uri = launcher.announce_picker(caller, PICKER_APP, uri);
    if own {
        uri = with_places(&uri, &launcher.writable_places(caller));
    }
    let opening = Opening {
        token: None,
        uri: Some(uri),
        new_window: true,
    };
    let started = launcher.start_opening(PICKER_APP, Role::Ui, &opening);
    started.is_ok_and(|reply| reply.opened)
}

/// Passes what Files says was chosen (`files.picked`) to the apps that wait for it, on a
/// thread of its own that ends with the connection. Without the right to subscribe no
/// choice arrives and every `launcher.pick` ends as cancelled when its time is over.
fn follow_picks(client: &Client, launcher: &Arc<Launcher>) {
    let Ok(picks) = client.subscribe::<Picked>() else {
        return;
    };
    let launcher = Arc::clone(launcher);
    let work = move || loop {
        match picks.recv() {
            Ok(picked) => {
                launcher.picker_done(&picked.ticket);
                let shown = |caller: &str, host: &str| launcher.shown_to(caller, host);
                launcher.handover.picked(&picked, &shown);
                launcher.say_used();
            }
            Err(ultar_bus::BusError::Lagged(_) | ultar_bus::BusError::Malformed) => {}
            Err(_) => return,
        }
    };
    let _ = std::thread::Builder::new()
        .name("ultar-launcher-picks".into())
        .spawn(work);
}

/// `list`, `resolve`, `candidates`, `rests`, `about`: what is installed, which app opens what,
/// which app sleeps, what an app is called.
fn answer_query(request: IncomingRequest, launcher: &Launcher) -> Result<(), ultar_bus::BusError> {
    match request.method() {
        "list" => request.respond::<List>(|_| {
            Ok(ListReply {
                apps: launcher.list(),
            })
        }),
        "resolve" => request.respond::<Resolve>(|r| {
            Ok(ResolveReply {
                app: launcher.resolve(&r.uri),
            })
        }),
        "candidates" => request.respond::<Candidates>(|c| {
            Ok(CandidatesReply {
                apps: launcher.candidates(c.kind),
            })
        }),
        "rests" => request.respond::<Rests>(|_| Ok(launcher.rests())),
        "about" => request.respond::<About>(|a| Ok(launcher.about(&a.lang))),
        _ => request.fail(ErrorCode::UnknownMethod),
    }
}

/// `permissions`, `grant`, `revoke`: an app's rights.
fn answer_permissions(
    request: IncomingRequest,
    launcher: &Launcher,
) -> Result<(), ultar_bus::BusError> {
    match request.method() {
        "permissions" => {
            request.respond::<Permissions>(|p| launcher.permissions(&p.app).map_err(code))
        }
        "grant" => crate::record::permission(request, launcher, true),
        "revoke" => crate::record::permission(request, launcher, false),
        _ => request.fail(ErrorCode::UnknownMethod),
    }
}

/// Answers one request.
pub fn answer(request: IncomingRequest, launcher: &Arc<Launcher>, admins: &Mutex<Admins>) {
    if !permitted(&request, &lock(admins)) {
        launcher.refused(request.caller());
        let _ = request.fail(ErrorCode::PermissionDenied);
        return;
    }
    // files in place: only of a person who is in front, and not while they change hands
    let files = crate::people::personal(request.method()).then(|| launcher.turns.files());
    match files.as_ref().map(|_| launcher.files_open()) {
        Some(Err(code)) => drop(request.fail(code)),
        _ => answer_permitted(request, launcher, admins),
    }
}

/// Whether the person is asked first about what `request` changes: the Store's changes and the
/// App-Builder's.
fn asks_first(request: &IncomingRequest, admins: &Mutex<Admins>) -> bool {
    match request.method() {
        "install_made" => true,
        "install" | "uninstall" | "rollback" => {
            let admins = lock(admins);
            !admins.allows(request.caller()) && admins.allows_store(request.caller())
        }
        _ => false,
    }
}

/// The files an app hands over, picks or saves (`handover`).
fn answer_files(request: IncomingRequest, launcher: &Arc<Launcher>) {
    let caller = request.caller().to_owned();
    match request.method() {
        "pick" if !launcher.may_pick(&caller) => {
            launcher.refused(&caller);
            let _ = request.fail(ErrorCode::PermissionDenied);
            return;
        }
        "file_offer" => {
            let own = launcher.own_places(&caller);
            launcher.handover.answer_offer(request, &own);
        }
        _ => {
            let start = |uri: &str, own| start_picker(launcher, &caller, (uri, own));
            launcher.handover.answer(request, &start);
        }
    }
    launcher.say_used();
}

/// Answers one request of a caller who may ask it.
fn answer_permitted(request: IncomingRequest, launcher: &Arc<Launcher>, admins: &Mutex<Admins>) {
    if asks_first(&request, admins) {
        // on a thread of its own
        return crate::confirm::answer(request, launcher);
    }
    if request.method() == "ask_right" {
        // who may take rights back may have the person asked for any app; an app, for itself
        let for_any = lock(admins).holds(request.caller(), "revoke");
        return crate::askright::answer(request, launcher, for_any);
    }
    let _ = match request.method() {
        "list" | "resolve" | "candidates" | "rests" | "about" => answer_query(request, launcher),
        "history" => request.respond::<History>(|h| launcher.history(&h.app).map_err(code)),
        "rollback" => crate::record::rollback(request, launcher, None),
        "start" => start(request, launcher),
        "job_run" => return job_run(request, launcher),
        "person_front" | "person_end" | "person_none" | "person_remove" => {
            return crate::people::answer(request, launcher);
        }
        "file_send" | "file_receive" | "file_keep" | "pick" | "file_ticket" | "pick_ticket"
        | "pick_place" | "file_offer" | "file_offer_arm" | "file_discard" | "save_begin"
        | "save_end" => return answer_files(request, launcher),
        "place_areas" | "place_list" | "place_open" | "place_unlock" | "place_lock"
        | "share_add" | "share_list" | "share_remove" | "peer_list" | "peer_ticket"
        | "peer_gone" => {
            return crate::places::answer(request, launcher);
        }
        "show_file" => show_file(request, launcher),
        "job_stop" => job_stop(request, launcher),
        "stop" => request.respond::<Stop>(|s| launcher.stop(&s.app, s.role).map_err(code)),
        "permissions" | "grant" | "revoke" => answer_permissions(request, launcher),
        "install" | "install_foreign" => crate::record::install(request, launcher, None),
        "install_cancel" => request.respond::<InstallCancel>(|c| {
            let running = launcher.install_cancel(&c.package);
            Ok(InstallCancelReply { running })
        }),
        "free_items" => request.respond::<FreeItems>(|_| Ok(launcher.free_items())),
        "free" => request.respond::<Free>(|f| launcher.free(&f.items).map_err(code)),
        "cache_items" | "cache_free" => crate::caches::answer(request, launcher),
        "take_opening" => crate::openings::answer(request, launcher),
        "uninstall" => crate::record::uninstall(request, launcher, None),
        _ => request.fail(ErrorCode::UnknownMethod),
    };
}

/// Keeps the launcher on the bus at `socket` (again whenever the broker
/// comes back) until `lifecycle` stops: the stop closes the connection,
/// which ends the wait for requests. Requests are answered one at a time
/// on this thread, except `start`, which goes to the [`StartPool`].
pub fn serve(
    socket: PathBuf,
    launcher: Arc<Launcher>,
    admins: Arc<Mutex<Admins>>,
    lifecycle: Lifecycle,
) {
    let starts = StartPool::new(&launcher, START_THREADS);
    let slot: Arc<Mutex<Option<Client>>> = Arc::default();
    let closer = Arc::clone(&slot);
    lifecycle.on_stop(move || {
        if let Some(client) = lock(&closer).take() {
            client.close();
        }
    });
    while !lifecycle.is_stopping() {
        let mut options = SessionOptions::named("ultar-launcher");
        options.connect_wait = RETRY;
        options.stop = Some(lifecycle.clone());
        let Ok(session) = BusSession::connect(&socket, options) else {
            continue;
        };
        *lock(&slot) = Some(session.client().clone());
        *lock(&launcher.bus) = Some(session.client().clone());
        if lifecycle.is_stopping() {
            session.close();
        }
        follow_picks(session.client(), &launcher);
        match session.register(SERVICE) {
            Ok(endpoint) => {
                crate::people::ask_who(session.client(), &launcher);
                endpoint.run(|request| {
                    let request = if request.method() == "start" {
                        match starts.submit(request) {
                            Some(back) => back,
                            None => return,
                        }
                    } else {
                        request
                    };
                    answer(request, &launcher, &admins)
                })
            }
            Err(_) => {
                lifecycle.wait_for_timeout(ultar_service::State::Stopping, RETRY);
            }
        }
        *lock(&slot) = None;
        *lock(&launcher.bus) = None;
        session.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_admin_pseudo_method_makes_an_installer() {
        let policy = Policy::from_toml_str(
            r#"
[[rule]]
identity = "system.admin"
call = ["launcher.*"]
[[rule]]
identity = "system.shell"
call = ["launcher.start", "launcher.install"]
"#,
        )
        .unwrap();
        let admins = Admins::new(Some(policy));
        assert!(admins.allows("system.admin"));
        assert!(!admins.allows("system.shell"));
        // the administrator's pattern includes launcher.jobs; a named call does not
        assert!(admins.allows_jobs("system.admin"));
        assert!(!admins.allows_jobs("system.shell"));
        assert!(!Admins::default().allows_jobs("system.mesh"));
        // and so does it include launcher.files; naming file_send alone does not
        assert!(admins.allows_files("system.admin"));
        assert!(!admins.allows_files("system.shell"));
        assert!(!Admins::default().allows_files("system.mesh"));
        assert!(!admins.allows("Not A Name"));
        assert!(!Admins::default().allows("system.admin"));
        assert!(!Admins::load(Some(Path::new("/nonexistent/policy.toml"))).allows("system.admin"));
        assert!(!Admins::load(None).allows("system.admin"));
        assert_eq!(code(LaunchError::Limit), ErrorCode::Service(6));
    }
}
