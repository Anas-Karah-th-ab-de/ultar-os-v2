//! A node on the network: applies what the node wants sent, has the jobs it lends its
//! computing power to run in a cell ([`crate::job_cell`]: a job of another device runs
//! there or not at all), and drives a run of jobs this device asked for. What is left for
//! the host – asking the person, opening an app, the clipboard – comes back as effects.

use crate::compute::{Job, Memory, Outcome, Scheduler, LOCAL};
use crate::job_cell::{JobCell, NoCell, Ran};
use crate::net::NetEvent;
use crate::node::{Effect, Node};
use crate::secure::Sender;
use crate::wire::Frame;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_bus::messages::mesh::{Capability, Right};

/// Longest output of a job that is sent back.
pub const MAX_OUTPUT: usize = 16 * 1024;
const ALIVE_EVERY: Duration = Duration::from_secs(2);
/// How often the bindings are checked against the time and the own one read again.
pub const BINDINGS_EVERY: Duration = Duration::from_secs(30);

/// How often the binding file is looked at for a withdrawn or replaced binding.
pub const BINDING_LOOK: Duration = Duration::from_secs(2);

/// A node with its channels.
pub struct Runtime {
    /// The node.
    pub node: Node,
    /// Open channel per device: number, sender, opened by this device.
    senders: BTreeMap<String, (u64, Sender, bool)>,
    events: mpsc::Sender<NetEvent>,
    memory: Memory,
    running: Arc<AtomicUsize>,
    run: Option<Scheduler>,
    jobs: Option<PathBuf>,
    binding: Option<PathBuf>,
    /// The clock bindings are checked by (Unix seconds; [`Runtime::set_clock`] for tests).
    clock: fn() -> u64,
    /// When the bindings are checked next.
    bindings_at: Option<Instant>,
    /// What the binding file held when it was last read, and when that was.
    binding_seen: Option<(Option<crate::binding::Binding>, Instant)>,
    cell: Option<Arc<dyn JobCell>>,
    /// The jobs of other devices that run in a cell, by device and job id.
    lent: BTreeMap<(String, String), Lent>,
    tokens: u64,
}

/// A job by the device that asked for it ([`LOCAL`]: this one) and its id.
type JobKey = (String, String);
/// What runs a job: its result, or no cell.
type Work = Box<dyn FnOnce() -> Result<Ran, NoCell> + Send>;

/// A job of another device in its cell.
struct Lent {
    /// Its name for the cells ([`JobCell::stop`]).
    token: u64,
    /// Its cell is being ended because its device left: its result is nobody's.
    stopped: bool,
}

fn cut(mut text: String) -> String {
    if text.len() > MAX_OUTPUT {
        let mut end = MAX_OUTPUT;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
    }
    text
}

/// The program a job names, inside `jobs`: a bare file name of a file that is there.
/// A device lends its computing power to the programs its owner put into that folder and
/// to nothing else.
pub fn job_program(jobs: Option<&Path>, program: &str) -> Option<PathBuf> {
    let plain = ultar_bus::messages::launcher::job_program_ok(program);
    let path = jobs.filter(|_| plain)?.join(program);
    path.is_file().then_some(path)
}

fn execute(program: &Path, args: &[String]) -> (Option<i32>, String) {
    match std::process::Command::new(program).args(args).output() {
        Ok(out) => (
            out.status.code(),
            cut(String::from_utf8_lossy(&out.stdout).into_owned()),
        ),
        Err(_) => (None, String::new()),
    }
}

impl Runtime {
    /// `node` on the network; `events` is where the network reports to.
    pub fn new(node: Node, events: mpsc::Sender<NetEvent>) -> Self {
        Self {
            node,
            senders: BTreeMap::new(),
            events,
            memory: Memory::default(),
            running: Arc::new(AtomicUsize::new(0)),
            run: None,
            jobs: None,
            binding: None,
            clock: crate::binding::now,
            bindings_at: None,
            binding_seen: None,
            cell: None,
            lent: BTreeMap::new(),
            tokens: 0,
        }
    }

    /// The file the account service puts this device's binding into (`None`: the node
    /// keeps the binding it was given). Read before every link, so the mesh follows a new
    /// or a withdrawn device key without a restart.
    pub fn set_binding_file(&mut self, file: Option<PathBuf>) {
        self.binding = file;
    }

    /// The folder with the programs jobs may run (`None`: no job runs here).
    pub fn set_jobs(&mut self, jobs: Option<PathBuf>) {
        self.jobs = jobs;
    }

    /// Where the jobs of other devices run (`None`: nowhere – each one is refused).
    pub fn set_job_cell(&mut self, cell: Option<Arc<dyn JobCell>>) {
        self.cell = cell;
    }

    /// The account service signed `hash` for `peer` (6.3b): sent when that channel is still up.
    pub fn prove(&mut self, peer: &str, hash: &[u8; 32], proof: &str) -> bool {
        match self.node.fresh_frame(peer, hash, proof) {
            Some(frame) => self.send(peer, &frame),
            None => false,
        }
    }

    /// The clock bindings are checked by (Unix seconds).
    pub fn set_clock(&mut self, clock: fn() -> u64) {
        self.clock = clock;
    }

    fn read_binding(&mut self) {
        let now = (self.clock)();
        // only the time is set here; ended links are closed by the next check
        let _ = self.node.set_time(now);
        if let Some(file) = &self.binding {
            let binding = crate::binding::Binding::read(file, &self.node.key, now);
            self.node.set_binding(binding.clone());
            self.binding_seen = Some((binding, Instant::now()));
        }
    }

    /// Looks at the binding file every [`BINDING_LOOK`]: when the account service withdrew
    /// or replaced this device's binding (signed out, removed from the account), every
    /// standing channel ends, so the paired devices check again on the next link instead
    /// of trusting the old one until it breaks (`docs/OFFEN-PLAN.md` 6.3b).
    fn follow_binding(&mut self, now: Instant) {
        let Some(file) = &self.binding else {
            return;
        };
        let due = self
            .binding_seen
            .as_ref()
            .is_none_or(|(_, at)| now.saturating_duration_since(*at) >= BINDING_LOOK);
        if !due {
            return;
        }
        let binding = crate::binding::Binding::read(file, &self.node.key, (self.clock)());
        let changed = self
            .binding_seen
            .as_ref()
            .is_some_and(|(seen, _)| *seen != binding);
        self.node.set_binding(binding.clone());
        self.binding_seen = Some((binding, now));
        if changed {
            for (_, (_, sender, _)) in std::mem::take(&mut self.senders) {
                sender.close();
            }
        }
    }

    /// Closes the channel to `peer` and forgets the link, as when the network lost it.
    fn drop_link(&mut self, peer: &str) -> Vec<Effect> {
        if let Some((_, sender, _)) = self.senders.remove(peer) {
            sender.close();
        }
        self.stop_lent(Some(peer));
        if let Some(run) = self.run.as_mut() {
            run.gone(peer);
        }
        self.node.link_down(peer)
    }

    /// Checks the bindings at `now` (Unix seconds): the channels of paired devices whose
    /// binding ended (or did not hold) are closed; this device's own binding is read again –
    /// withdrawn or ended, every channel is closed (the others see this device anew, and one
    /// that kept its device key no longer takes it as paired); renewed, it goes to every
    /// paired device linked now. Returns what is left for the host.
    pub fn check_bindings(&mut self, now: u64) -> Vec<Effect> {
        let mut effects = Vec::new();
        for peer in self.node.set_time(now) {
            effects.extend(self.drop_link(&peer));
        }
        let before = self.node.binding().cloned();
        let fresh = match &self.binding {
            Some(file) => crate::binding::Binding::read(file, &self.node.key, now),
            None => before.clone(),
        };
        self.node.set_binding(fresh);
        let after = self.node.binding().cloned();
        if before.is_some() && after.is_none() {
            let peers: Vec<String> = self.senders.keys().cloned().collect();
            for peer in peers {
                effects.extend(self.drop_link(&peer));
            }
            effects.push(Effect::Changed);
        } else if after.is_some() && after != before {
            effects.extend(self.node.rebind());
        }
        self.apply(effects)
    }

    fn refuse(&mut self, peer: &str, id: String) {
        if peer == LOCAL {
            if let Some(run) = self.run.as_mut() {
                run.done(LOCAL, &id, None, String::new());
            }
        } else {
            let _ = self.send(peer, &Frame::JobRefused { id });
        }
    }

    fn send(&self, peer: &str, frame: &Frame) -> bool {
        self.senders
            .get(peer)
            .is_some_and(|(_, s, _)| s.send(frame))
    }

    fn start_job(&mut self, peer: &str, id: String, program: String, args: Vec<String>) {
        if let Some((code, output)) = self.memory.get(peer, &id).cloned() {
            let _ = self.send(peer, &Frame::JobDone { id, code, output });
            return;
        }
        let key = (peer.to_owned(), id.clone());
        if self.lent.get(&key).is_some_and(|lent| !lent.stopped) {
            // it runs in its cell: its result answers
            return;
        }
        let started = match self.job_work(&key, program, args) {
            Some(work) => self.run_job(&key, work),
            None => false,
        };
        if !started {
            // a cell that was named for it and never started
            if self.lent.get(&key).is_some_and(|lent| !lent.stopped) {
                self.lent.remove(&key);
            }
            self.refuse(peer, id);
        }
    }

    /// What runs the job `key` (device, job id); `None`: it is refused. A job of another
    /// device runs in a cell or not at all. What this device does itself of a run its own
    /// person asked for runs as before.
    fn job_work(&mut self, key: &JobKey, program: String, args: Vec<String>) -> Option<Work> {
        let file = job_program(self.jobs.as_deref(), &program)?;
        if key.0 == LOCAL {
            return Some(Box::new(move || Ok(execute(&file, &args))));
        }
        // one whose cell is still being ended is not waited for
        let cell = self.cell.clone().filter(|_| !self.lent.contains_key(key))?;
        self.tokens += 1;
        let token = self.tokens;
        let lent = Lent {
            token,
            stopped: false,
        };
        self.lent.insert(key.clone(), lent);
        Some(Box::new(move || cell.run(token, &program, &args)))
    }

    /// Starts `work` for the job `key` on a thread of its own, with a sign of life to its
    /// device while it runs. `false`: every core is busy.
    fn run_job(&mut self, key: &JobKey, work: Work) -> bool {
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        if self.running.fetch_add(1, Ordering::SeqCst) >= cores {
            self.running.fetch_sub(1, Ordering::SeqCst);
            return false;
        }
        let (events, running) = (self.events.clone(), self.running.clone());
        let sender = self.senders.get(&key.0).map(|(_, s, _)| s.clone());
        let (peer, id) = key.clone();
        let started = std::thread::Builder::new().spawn(move || {
            let (done_tx, done_rx) = mpsc::channel::<()>();
            let alive = sender.map(|sender| {
                let id = id.clone();
                std::thread::spawn(move || {
                    let waiting = mpsc::RecvTimeoutError::Timeout;
                    while done_rx.recv_timeout(ALIVE_EVERY) == Err(waiting) {
                        if !sender.send(&Frame::JobAlive { id: id.clone() }) {
                            break;
                        }
                    }
                })
            });
            let ran = work();
            drop(done_tx);
            if let Some(alive) = alive {
                let _ = alive.join();
            }
            running.fetch_sub(1, Ordering::SeqCst);
            let _ = events.send(match ran {
                Ok((code, output)) => NetEvent::Ran {
                    peer,
                    id,
                    code,
                    output: cut(output),
                },
                Err(NoCell) => NetEvent::Unrun { peer, id },
            });
        });
        if started.is_err() {
            self.running.fetch_sub(1, Ordering::SeqCst);
        }
        started.is_ok()
    }

    /// A job this device ran for `peer` ended.
    fn job_ran(&mut self, peer: &str, id: String, code: Option<i32>, output: String) {
        if peer == LOCAL {
            if let Some(run) = self.run.as_mut() {
                run.done(LOCAL, &id, code, output);
            }
            return;
        }
        let lent = self.lent.remove(&(peer.to_owned(), id.clone()));
        if lent.is_some_and(|lent| lent.stopped) {
            // ended because its device left: not a result to keep or to send
            return;
        }
        self.memory.put(peer, &id, code, output.clone());
        let _ = self.send(peer, &Frame::JobDone { id, code, output });
    }

    /// No cell could be built for a job of `peer`: it did not run, and its device is told.
    fn job_unrun(&mut self, peer: &str, id: String) {
        let lent = self.lent.remove(&(peer.to_owned(), id.clone()));
        if !lent.is_some_and(|lent| lent.stopped) {
            self.refuse(peer, id);
        }
    }

    /// Ends the cells of the jobs `peer` asked for (`None`: of every device): nobody
    /// waits for their results any more.
    fn stop_lent(&mut self, peer: Option<&str>) {
        let Some(cell) = &self.cell else {
            return;
        };
        for ((owner, _), lent) in &mut self.lent {
            if lent.stopped || peer.is_some_and(|p| p != owner) {
                continue;
            }
            lent.stopped = true;
            let (cell, token) = (Arc::clone(cell), lent.token);
            // on a thread of its own: the end of a cell is asked for over the bus
            let _ = std::thread::Builder::new().spawn(move || cell.stop(token));
        }
    }

    /// Does what the node wants on the network; returns what is left for the host.
    pub fn apply(&mut self, effects: Vec<Effect>) -> Vec<Effect> {
        let mut left = Vec::new();
        for effect in effects {
            match effect {
                Effect::Send(peer, frame) => {
                    let _ = self.send(&peer, &frame);
                }
                Effect::Run {
                    peer,
                    id,
                    program,
                    args,
                } => self.start_job(&peer, id, program, args),
                Effect::Job(peer, frame) => self.on_job_frame(&peer, frame),
                other => left.push(other),
            }
        }
        left
    }

    fn on_job_frame(&mut self, peer: &str, frame: Frame) {
        let Some(run) = self.run.as_mut() else {
            return;
        };
        match frame {
            Frame::JobAlive { id } => run.alive(peer, &id, Instant::now()),
            Frame::JobDone { id, code, output } => run.done(peer, &id, code, output),
            Frame::JobRefused { id } => run.refused(peer, &id),
            _ => {}
        }
    }

    /// A channel to `peer` opened.
    fn up(
        &mut self,
        peer: String,
        key: &[u8],
        link: u64,
        initiator: bool,
        sender: Sender,
        hash: [u8; 32],
    ) -> Vec<Effect> {
        // Both devices dialed at once: both keep the channel opened by the device
        // with the smaller id and close the other (else each might close another
        // one and no channel is left).
        let smaller_dialed = |mine: bool| mine == (self.node.id() < peer.as_str());
        let keep_old = self
            .senders
            .get(&peer)
            .is_some_and(|(_, _, mine)| *mine != initiator && smaller_dialed(*mine));
        if keep_old {
            sender.close();
            return Vec::new();
        }
        if let Some((_, old, _)) = self.senders.insert(peer.clone(), (link, sender, initiator)) {
            old.close();
        }
        self.read_binding();
        let mut effects = self.node.link_up(&peer, key);
        if effects.is_empty() {
            if let Some((_, refused, _)) = self.senders.remove(&peer) {
                refused.close();
            }
        } else {
            effects.extend(self.node.set_link_hash(&peer, hash));
        }
        effects
    }

    /// Something happened on the network; returns what is left for the host.
    pub fn handle(&mut self, event: NetEvent, now: Instant) -> Vec<Effect> {
        let effects = match event {
            NetEvent::Up {
                peer,
                key,
                link,
                initiator,
                sender,
                hash,
                relayed,
            } => {
                let effects = self.up(peer.clone(), &key, link, initiator, sender, hash);
                // only the channel that is kept says how the device is reached
                if self.senders.get(&peer).is_some_and(|(l, _, _)| *l == link) {
                    self.node.set_route(&peer, relayed);
                }
                effects
            }
            NetEvent::Frame { peer, link, frame } => {
                let current = self.senders.get(&peer).is_some_and(|(l, _, _)| *l == link);
                if current {
                    self.node.frame(&peer, frame, now)
                } else {
                    Vec::new()
                }
            }
            NetEvent::Down { peer, link } => {
                let current = self.senders.get(&peer).is_some_and(|(l, _, _)| *l == link);
                if !current {
                    return Vec::new();
                }
                self.senders.remove(&peer);
                self.stop_lent(Some(&peer));
                if let Some(run) = self.run.as_mut() {
                    run.gone(&peer);
                }
                self.node.link_down(&peer)
            }
            NetEvent::Ran {
                peer,
                id,
                code,
                output,
            } => {
                self.job_ran(&peer, id, code, output);
                Vec::new()
            }
            NetEvent::Unrun { peer, id } => {
                self.job_unrun(&peer, id);
                Vec::new()
            }
        };
        self.apply(effects)
    }

    /// Starts a run of `jobs` on the reachable paired devices that lend computing power
    /// (this device does what is left). `false` while another run is going.
    pub fn compute(&mut self, jobs: Vec<Job>) -> bool {
        if self.run.is_some() {
            return false;
        }
        let workers: Vec<String> = self
            .node
            .state()
            .peers
            .into_iter()
            .filter(|p| p.paired && p.reachable && p.capabilities.contains(&Capability::Compute))
            .map(|p| p.id)
            .collect();
        self.run = Some(Scheduler::new(jobs, &workers));
        true
    }

    /// The results of the run once every job has one (the run is over then).
    pub fn computed(&mut self) -> Option<Vec<Outcome>> {
        if !self.run.as_ref().is_some_and(Scheduler::finished) {
            return None;
        }
        let run = self.run.take()?;
        Some(run.results().into_iter().flatten().cloned().collect())
    }

    /// Regular work; returns what is left for the host.
    pub fn tick(&mut self, now: Instant) -> Vec<Effect> {
        self.follow_binding(now);
        let orders = self.run.as_mut().map_or_else(Vec::new, |r| r.step(now));
        for (worker, job) in orders {
            if worker == LOCAL {
                self.start_job(LOCAL, job.id, job.program, job.args);
            } else {
                let frame = Frame::Job {
                    id: job.id.clone(),
                    program: job.program,
                    args: job.args,
                };
                if !self.send(&worker, &frame) {
                    if let Some(run) = self.run.as_mut() {
                        run.refused(&worker, &job.id);
                    }
                }
            }
        }
        let effects = self.node.tick(now);
        let mut left = self.apply(effects);
        if self.bindings_at.is_none_or(|at| now >= at) {
            self.bindings_at = Some(now + BINDINGS_EVERY);
            let clock = (self.clock)();
            left.extend(self.check_bindings(clock));
        }
        left
    }

    /// Switches the mesh on or off; off closes every channel.
    pub fn set_enabled(&mut self, on: bool) -> Vec<Effect> {
        if !on {
            for (_, (_, sender, _)) in std::mem::take(&mut self.senders) {
                sender.close();
            }
            self.stop_lent(None);
        }
        let effects = self.node.set_enabled(on);
        self.apply(effects)
    }

    /// `true` when `peer` may run jobs here (shown in the settings).
    pub fn lends_to(&self, peer: &str) -> bool {
        self.node
            .state()
            .peers
            .iter()
            .any(|p| p.id == peer && p.paired && p.rights.contains(&Right::Compute))
    }
}
