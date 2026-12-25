//! The task service under the service manager (OFFEN-PLAN 11.22): the question of the task manager
//! wakes it, and it answers with what this kernel counts – the load of every processor, the disks,
//! the memory, and whose process is whose.

use crate::setup::Run;
use crate::wait;
use std::time::{Duration, Instant};
use ultar_bus::messages::tasks::{Owner, Snapshot, SnapshotReply};
use ultar_bus::Client;

const CALL: Duration = Duration::from_secs(30);
/// How long one processor is kept busy between two readings.
const WORK: Duration = Duration::from_secs(2);
/// What it has to show of that at least, tenths of a percent.
const BUSY: u32 = 500;
/// So much less than the process itself the processors together may show: every number is rounded,
/// and the kernel is asked for the one after the other.
const APART: u32 = 100;
/// So many readings may be taken. The kernel counts in the timer interrupts of each processor, and
/// a crowded computer keeps some of them from a guest – now here, now there. Work that is not
/// counted is missing in every reading.
const READINGS: u32 = 4;

/// The question of the task manager.
pub fn ask(app: &Client) -> Result<SnapshotReply, String> {
    wait("tasks.snapshot", || app.call(&Snapshot {}, CALL).ok())
}

fn work() {
    let end = Instant::now() + WORK;
    let mut n = 1_u64;
    while Instant::now() < end {
        n = std::hint::black_box(n.wrapping_mul(31).wrapping_add(7));
    }
}

/// The share of one processor this program had.
fn own(s: &SnapshotReply) -> u32 {
    let mut all = s.processes.iter();
    all.find(|p| p.name == "dienstetest")
        .map_or(0, |p| p.cpu_permille)
}

/// Whether `all` is the load of `cores` together: their mean, in which a processor weighs as much
/// as it counted – so an eighth to either side besides the rounding.
fn together(all: u32, cores: &[u32]) -> bool {
    let count = u32::try_from(cores.len()).unwrap_or(1);
    let sum: u32 = cores.iter().sum();
    (all * count).abs_diff(sum) <= 2 * count + sum / 8
}

/// What is wrong with a reading.
fn wrong(s: &SnapshotReply, ultar: bool) -> Option<&'static str> {
    let of = |name: &str| s.processes.iter().find(|p| p.name == name);
    let here = std::thread::available_parallelism().map_or(0, usize::from);
    let read: u64 = s.disks.iter().map(|d| d.read_total).sum();
    let own = own(s);
    let cores: u32 = s.cores.iter().sum();
    let checks = [
        (
            "processors",
            s.cores.len() == here && s.processors as usize == here,
        ),
        ("load of the process", own >= BUSY),
        // the scheduler may hand the work from one processor to the next (on a shared computer it
        // does): one of them need not be busy all the time, but nothing of the work may be missing
        ("load of the processors", cores + APART >= own),
        (
            "load of all together",
            s.cpu_permille.is_some_and(|c| together(c, &s.cores)),
        ),
        (
            "memory",
            s.memory_available > 0 && s.memory_available < s.memory_total,
        ),
        // (the programs of this run were read from a disk; a container may count none)
        ("disks", read > 0 || !ultar),
        (
            "whose process",
            of("ultar-busd").is_some_and(|p| p.main && p.owner == Owner::Service("bus".into())),
        ),
    ];
    checks.iter().find(|(_, ok)| !ok).map(|(what, _)| *what)
}

/// The check: readings with work in between.
pub fn check(run: &Run) -> Result<(), String> {
    let app = run.client("app.tasks")?;
    let ultar = ultar_hal_system::SystemSource::running()
        .kernel_rights_table()
        .is_some();
    ask(&app)?;
    let mut left = READINGS;
    let s = loop {
        work();
        let s = ask(&app)?;
        let Some(what) = wrong(&s, ultar) else {
            break s;
        };
        let seen = (s.processors, &s.cores, s.cpu_permille, own(&s), &s.disks);
        let seen = format!("{what} {seen:?} of {}", s.processes.len());
        left -= 1;
        if left == 0 {
            return Err(format!("task service: {seen}"));
        }
        println!("DIENSTE: task service, one more reading: {seen}");
    };
    println!(
        "DIENSTE: task service woken: {} processors, {} disks, {} processes and whose they are",
        s.cores.len(),
        s.disks.len(),
        s.processes.len()
    );
    Ok(())
}
