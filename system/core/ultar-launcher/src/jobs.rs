//! Computing jobs of the device mesh (`launcher.job_run`, `launcher.job_stop`): each one in
//! a short-lived cell of its own, built the way an app's cell is ([`crate::cell`]).
//!
//! A job is a program of the jobs folder with the arguments of another device – foreign
//! input, so it gets less than any app:
//!
//! * **no network** (a network namespace of its own: its loopback and nothing else) – no
//!   job can ask for more;
//! * **nothing of the person or the system**: the read-only system view and the jobs
//!   folder (read-only, at `/app`); no file area, no data directory, no socket directory
//!   (no bus, no compositor, no sound);
//! * a **user of its own** (one per place, outside the apps' range), every kernel right
//!   dropped, no new privileges;
//! * a **memory group** `cells/job-<place>` with `memory.max` and `pids.max`, and a **time
//!   limit**;
//! * its only writable place is the private `/tmp` of the cell – in memory, bounded, gone
//!   with the cell.
//!
//! Nothing missing is ever accepted (`accept_missing` does not count, as for apps from
//! other systems): without ids, cell, groups and the network namespace the job is refused –
//! it never runs unconfined. When the answer goes out the cell is gone: its group was
//! emptied, whatever the program left running went with it. A group that does not empty
//! keeps its place, so no second cell is ever started beside a leftover.

use crate::cell::{view, CellFailure, CellLimits, CellPlan, ForeignBinds, OwnDirs};
use crate::config::Config;
use crate::error::LaunchError;
use crate::launcher::{lock, Launcher};
use crate::manifest::Program;
use crate::platform::{Feature, Platform};
use crate::spawn::{self, Events, Handshake, START_DEADLINE};
use std::collections::BTreeMap;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::launcher::{
    job_args_ok, job_program_ok, Exit, JobEnd, JobRun, JobRunReply, MAX_JOB_OUTPUT,
};
use ultar_init::groups::GroupTree;
use ultar_init::spec::Slice;
use ultar_service::log::output::Stream;
use ultar_service::log::{Level, Record};
use ultar_sys::cell::{send_signal, Namespaces, StopSignal};

mod rules;
pub(crate) use rules::RawJobs;
pub use rules::Rules;

/// How long a cell gets to end after it was told to.
const END_WAIT: Duration = Duration::from_secs(3);
/// How long the rest of a job's output is waited for after its program ended.
const DRAIN: Duration = Duration::from_secs(2);
/// The empty directory of the launcher every job's cell gets as its data directory: the
/// job's user can neither enter nor write it.
const NO_DATA: &str = "_job-nodata";

/// What is known of one job's cell while it runs.
#[derive(Default)]
struct Watched {
    /// Stage 1 while it is this launcher's unreaped child – the only process ever signalled.
    helper: Option<u32>,
    /// Its end was asked for.
    stop: bool,
    output: String,
    /// More was printed than is kept.
    full: bool,
}

#[derive(Default)]
struct Watch(Mutex<Watched>);

impl Watch {
    /// Ends the whole cell at once (stage 1 ends the cell's first process).
    fn end_cell(&self) {
        // held while signalling: the number is cleared under this lock before it is reaped
        let watched = lock(&self.0);
        if let Some(helper) = watched.helper {
            let _ = send_signal(helper, StopSignal::KillRequest);
        }
    }

    fn stop(&self) {
        lock(&self.0).stop = true;
        self.end_cell();
    }
}

/// Keeps a job's standard output and tells its end.
struct Collector {
    watch: Arc<Watch>,
    ended: Mutex<mpsc::Sender<Exit>>,
}

impl Events for Collector {
    fn line(&self, stream: Stream, text: &str) {
        if !matches!(stream, Stream::Out) {
            return;
        }
        let mut watched = lock(&self.watch.0);
        if watched.full {
            return;
        }
        let room = MAX_JOB_OUTPUT - watched.output.len();
        if text.len() < room {
            watched.output.push_str(text);
            watched.output.push('\n');
        } else {
            let mut end = room;
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            watched.output.push_str(&text[..end]);
            watched.full = true;
        }
    }

    fn ended(&self, exit: Exit) {
        // stage 1 is reaped after this: its number is nobody's to signal from here on
        lock(&self.watch.0).helper = None;
        let _ = lock(&self.ended).send(exit);
    }
}

/// Where the start of a job's cell stopped – for the record (`step`, `errno`); the caller
/// hears `StartFailed` whatever the step.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum NotStarted {
    /// Stage 1 could not be started: the `errno`.
    Helper(i32),
    /// A stage stopped before the program ran.
    Stage(CellFailure),
    /// Stage 1 ended or did not answer in time.
    Lost,
    /// No thread to watch the cell: the `errno`.
    Watcher(i32),
}

impl NotStarted {
    fn of(error: &std::io::Error, step: fn(i32) -> Self) -> Self {
        step(error.raw_os_error().unwrap_or(0))
    }

    const fn step(self) -> &'static str {
        match self {
            Self::Helper(_) => "helper_start",
            Self::Stage(failure) => failure.word(),
            Self::Lost => "helper_lost",
            Self::Watcher(_) => "watcher_start",
        }
    }

    const fn errno(self) -> Option<i32> {
        match self {
            Self::Helper(errno) | Self::Watcher(errno) => Some(errno),
            Self::Stage(_) | Self::Lost => None,
        }
    }
}

/// The step a job did not get past: its start, or a stage that failed after it.
fn not_started(ran: &Result<(Option<Exit>, bool), NotStarted>) -> Option<NotStarted> {
    match ran {
        Err(step) => Some(*step),
        Ok((Some(Exit::Setup(code)), _)) => CellFailure::from_code(*code).map(NotStarted::Stage),
        Ok(_) => None,
    }
}

struct Running {
    caller: String,
    job: u64,
    watch: Arc<Watch>,
}

/// The places of jobs' cells. `None`: held back – its cell did not end, nothing starts there.
#[derive(Default)]
pub(crate) struct Table {
    places: BTreeMap<u32, Option<Running>>,
}

/// Every isolation feature, strictly: a job never runs with less.
fn isolation(platform: &Platform) -> Result<(), LaunchError> {
    for feature in [Feature::Ids, Feature::Cell, Feature::Groups, Feature::Net] {
        platform
            .require_strictly(feature)
            .map_err(LaunchError::Platform)?;
    }
    Ok(())
}

/// Whether `name` is a program of the jobs folder: a regular file in a directory (neither
/// a link) that only their owners may change.
fn in_folder(folder: &Path, name: &str) -> bool {
    let closed = |path: &Path, dir: bool| {
        std::fs::symlink_metadata(path)
            .is_ok_and(|m| m.is_dir() == dir && (dir || m.is_file()) && m.mode() & 0o022 == 0)
    };
    closed(folder, true) && closed(&folder.join(name), false)
}

fn group_name(place: u32) -> String {
    format!("job-{place}")
}

/// Share of a busy machine (`cpu.weight`) of a computing job beside other cells and jobs: half.
const WEIGHT: &str = "50";

/// The memory group of the cell at `place`, with nothing in it: what a cell before left
/// there is ended first – never a second one beside it.
fn group(config: &Config, rules: &Rules, place: u32) -> Result<PathBuf, LaunchError> {
    let no_groups = LaunchError::Platform(Feature::Groups);
    let tree = config.paths.group_root.as_deref().ok_or(no_groups)?;
    let limits = BTreeMap::from([
        ("memory.max".to_owned(), rules.memory_bytes.to_string()),
        ("pids.max".to_owned(), rules.pids.to_string()),
        ("cpu.weight".to_owned(), WEIGHT.to_owned()),
    ]);
    let prepared = GroupTree::detect(tree).prepare(Slice::Cells, &group_name(place), &limits);
    let Ok(Some(prepared)) = prepared else {
        return Err(no_groups);
    };
    if !crate::cleanup::end_group(&prepared.dir) {
        return Err(LaunchError::Busy);
    }
    Ok(prepared.dir)
}

/// What a job's cell may do at most: its private `/tmp`, no kernel right, its process count and – on
/// the Ultar kernel – the system call filter `app` like every app (OFFEN-PLAN 7.13 (2); before
/// 21.12.2026 a job, foreign input, ran without the filter an app has).
fn limits(rules: &Rules, platform: &Platform) -> CellLimits {
    CellLimits {
        tmp_bytes: rules.tmp_bytes,
        drop_rights: platform.ultar.then_some(u64::MAX),
        nproc: Some(u64::from(rules.pids)),
        syscalls: platform.ultar.then_some(ultar_sys::sysfilter::Profil::App),
        more_windows: false,
    }
}

/// The cell of the job at `place` and its memory group.
fn plan(
    config: &Config,
    platform: &Platform,
    rules: &Rules,
    place: u32,
    run: &JobRun,
) -> Result<(CellPlan, PathBuf), LaunchError> {
    let paths = &config.paths;
    let group = group(config, rules, place)?;
    let root = paths.cell_root.join(format!("_job-{place}"));
    let data = paths.cell_root.join(NO_DATA);
    for dir in [&root, &data] {
        crate::datadir::ensure_private_dir(dir).map_err(|_| LaunchError::StartFailed)?;
    }
    let uid = rules.uids.first + place;
    let plan = CellPlan {
        identity: Some((uid, uid)),
        group_dir: Some(group.clone()),
        namespaces: Namespaces {
            mount: true,
            pid: true,
            net: true,
            ipc: platform.ipc,
        },
        net_guard: None,
        root,
        data,
        view: config.system_view.clone(),
        shares: Vec::new(),
        areas: Vec::new(),
        own: OwnDirs {
            publish: None,
            app: Some(rules.programs.clone()),
            user_db: false,
            names: None,
        },
        groups: Vec::new(),
        dev: crate::plan::dev_mode(true, platform),
        limits: limits(rules, platform),
        foreign: ForeignBinds::default(),
        program: Program {
            exec: format!("{}/{}", crate::programs::IN_CELL, run.program),
            args: run.args.clone(),
        },
    };
    Ok((plan, group))
}

/// Ends the cells of jobs a previous run of the launcher left (found by their groups).
pub(crate) fn end_leftovers(config: &Config, platform: &Platform) {
    let (Some(rules), Some(tree), true) = (&config.jobs, &config.paths.group_root, platform.groups)
    else {
        return;
    };
    for place in 0..rules.cells() {
        let dir = tree.join(Slice::Cells.dir()).join(group_name(place));
        if dir.is_dir() && crate::cleanup::end_group(&dir) {
            ultar_init::groups::remove(&dir);
        }
    }
}

/// A job with its place: [`Reserved::run`] runs it; dropped, the place is free again.
pub struct Reserved {
    launcher: Arc<Launcher>,
    place: u32,
    watch: Arc<Watch>,
    plan: CellPlan,
    group: PathBuf,
    time: Duration,
    /// The cell did not end: the place stays taken.
    hold: bool,
}

impl Drop for Reserved {
    fn drop(&mut self) {
        let mut table = lock(&self.launcher.jobs);
        if self.hold {
            table.places.insert(self.place, None);
        } else {
            table.places.remove(&self.place);
        }
    }
}

impl Reserved {
    /// Runs the job in its cell and answers when the cell is gone. Blocks that long.
    pub fn run(mut self) -> Result<JobRunReply, LaunchError> {
        if lock(&self.launcher.core).stopping {
            // the shutdown began after the place was taken: the cell ends as it starts
            lock(&self.watch.0).stop = true;
        }
        let ran = self.in_cell();
        // whatever is left of the cell goes with its group
        if crate::cleanup::end_group(&self.group) {
            ultar_init::groups::remove(&self.group);
        } else {
            self.hold = true;
        }
        let watched = std::mem::take(&mut *lock(&self.watch.0));
        let stopped_at = not_started(&ran);
        let reply = ran
            .map_err(|_| LaunchError::StartFailed)
            .and_then(|(exit, timed_out)| answer(exit, timed_out, watched));
        let end = reply.as_ref().map_or("not-run", |r| r.end.word());
        let level = if self.hold { Level::Error } else { Level::Info };
        let mut record = Record::new(level, "launcher.job_ended")
            .count("place", u64::from(self.place))
            .word("end", end)
            .flag("cell_left", self.hold);
        if let Some(stopped_at) = stopped_at {
            record = record.word("step", stopped_at.step());
            if let Some(errno) = stopped_at.errno() {
                record = record.signed("errno", i64::from(errno));
            }
        }
        self.launcher.logger.emit(record);
        reply
    }

    /// Starts the cell and waits for its end: how the program ended (`None`: no word of
    /// it) and whether the time limit ended it.
    fn in_cell(&self) -> Result<(Option<Exit>, bool), NotStarted> {
        let env: Vec<(String, String)> = [
            ("PATH", crate::plan::PATH),
            ("HOME", view::TMP),
            ("TMPDIR", view::TMP),
        ]
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
        let mut spawned = spawn::spawn(&self.launcher.helper, &self.plan, &env, spawn::Input::Null)
            .map_err(|e| NotStarted::of(&e, NotStarted::Helper))?;
        let failed = match spawned.handshake(Instant::now() + START_DEADLINE) {
            Handshake::Running(_) => None,
            Handshake::Failed(failure) => Some(NotStarted::Stage(failure)),
            Handshake::Lost => Some(NotStarted::Lost),
        };
        let (ended, end) = mpsc::channel();
        let stopped = {
            let mut watched = lock(&self.watch.0);
            watched.helper = Some(spawned.helper());
            watched.stop
        };
        let events = Arc::new(Collector {
            watch: Arc::clone(&self.watch),
            ended: Mutex::new(ended),
        });
        if let Err(error) = spawned.watch(events) {
            // nobody reaps stage 1 now: its number is not signalled; its group ends it
            lock(&self.watch.0).helper = None;
            return Err(NotStarted::of(&error, NotStarted::Watcher));
        }
        if stopped || failed.is_some() {
            self.watch.end_cell();
        }
        let outcome = self.wait(&end);
        failed.map_or(Ok(outcome), Err)
    }

    fn wait(&self, end: &mpsc::Receiver<Exit>) -> (Option<Exit>, bool) {
        let limit = Instant::now() + self.time;
        let (mut exit, mut timed_out, mut ending) = (None, false, None);
        loop {
            let now = Instant::now();
            let until = match (exit.is_some(), ending) {
                (true, _) => now + DRAIN,
                (false, Some(by)) => by,
                (false, None) => limit,
            };
            match end.recv_timeout(until.saturating_duration_since(now)) {
                Ok(ended) => exit = exit.or(Some(ended)),
                // the watcher is done: every line of the output was read
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) if exit.is_some() || ending.is_some() => break,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    timed_out = true;
                    ending = Some(Instant::now() + END_WAIT);
                    self.watch.end_cell();
                }
            }
        }
        (exit, timed_out)
    }
}

fn answer(
    exit: Option<Exit>,
    timed_out: bool,
    watched: Watched,
) -> Result<JobRunReply, LaunchError> {
    let end = match exit {
        _ if watched.stop => JobEnd::Stopped,
        _ if timed_out => JobEnd::TimedOut,
        Some(Exit::Code(_)) => JobEnd::Exited,
        Some(Exit::Signal(_)) | None => JobEnd::Killed,
        Some(Exit::Setup(_)) => return Err(LaunchError::StartFailed),
    };
    let code = match (end, exit) {
        (JobEnd::Exited, Some(Exit::Code(code))) => Some(code),
        _ => None,
    };
    Ok(JobRunReply {
        end,
        code,
        output: watched.output,
    })
}

impl Launcher {
    /// Checks the job `run` of `caller` and takes a place for its cell. Every refusal is
    /// an error: the job does not run, in a cell or without one.
    pub fn job_reserve(
        self: &Arc<Self>,
        caller: &str,
        run: &JobRun,
    ) -> Result<Reserved, LaunchError> {
        if !job_program_ok(&run.program) || !job_args_ok(&run.args) {
            return Err(LaunchError::Invalid);
        }
        let core = lock(&self.core);
        if core.stopping {
            return Err(LaunchError::ShuttingDown);
        }
        let rules = core.config.jobs.clone().ok_or(LaunchError::NotDeclared)?;
        isolation(&core.platform)?;
        if !in_folder(&rules.programs, &run.program) {
            return Err(LaunchError::NotDeclared);
        }
        // the group may wait for what a cell before left: not under the launcher's lock
        let (config, platform) = (core.config.clone(), core.platform);
        drop(core);
        let mut table = lock(&self.jobs);
        let same = |r: &Running| r.caller == caller && r.job == run.job;
        if table.places.values().flatten().any(same) {
            return Err(LaunchError::Invalid);
        }
        let place = (0..rules.cells())
            .find(|place| !table.places.contains_key(place))
            .ok_or(LaunchError::Limit)?;
        let (plan, group) = plan(&config, &platform, &rules, place, run)?;
        let watch = Arc::new(Watch::default());
        let running = Running {
            caller: caller.to_owned(),
            job: run.job,
            watch: Arc::clone(&watch),
        };
        table.places.insert(place, Some(running));
        Ok(Reserved {
            launcher: Arc::clone(self),
            place,
            watch,
            plan,
            group,
            time: rules.time,
            hold: false,
        })
    }

    /// [`Launcher::job_reserve`] and [`Reserved::run`] in one.
    pub fn job_run(
        self: &Arc<Self>,
        caller: &str,
        run: &JobRun,
    ) -> Result<JobRunReply, LaunchError> {
        self.job_reserve(caller, run)?.run()
    }

    /// Ends the cell of `caller`'s job `job`; `false` when it has none.
    pub fn job_stop(&self, caller: &str, job: u64) -> bool {
        let table = lock(&self.jobs);
        let found = table
            .places
            .values()
            .flatten()
            .find(|r| r.caller == caller && r.job == job);
        found.map(|r| r.watch.stop()).is_some()
    }

    /// Ends every job's cell (the launcher shuts down).
    pub(crate) fn stop_jobs(&self) {
        for running in lock(&self.jobs).places.values().flatten() {
            running.watch.stop();
        }
    }
}

#[cfg(test)]
#[path = "jobs_tests.rs"]
mod tests;
