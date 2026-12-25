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

fn ask(app: &Client) -> Result<SnapshotReply, String> {
    wait("tasks.snapshot", || app.call(&Snapshot {}, CALL).ok())
}

fn work() {
    let end = Instant::now() + WORK;
    let mut n = 1_u64;
    while Instant::now() < end {
        n = std::hint::black_box(n.wrapping_mul(31).wrapping_add(7));
    }
}

/// What is wrong with the second reading.
fn wrong(s: &SnapshotReply, ultar: bool) -> Option<&'static str> {
    let of = |name: &str| s.processes.iter().find(|p| p.name == name);
    let here = std::thread::available_parallelism().map_or(0, usize::from);
    let read: u64 = s.disks.iter().map(|d| d.read_total).sum();
    let checks = [
        (
            "processors",
            s.cores.len() == here && s.processors as usize == here,
        ),
        (
            "load of a busy processor",
            s.cores.iter().any(|c| *c >= BUSY),
        ),
        (
            "load of all together",
            s.cpu_permille.is_some_and(|c| c > 0),
        ),
        (
            "load of the process",
            of("dienstetest").is_some_and(|p| p.cpu_permille >= BUSY),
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

/// The check: two readings with work in between.
pub fn check(run: &Run) -> Result<(), String> {
    let app = run.client("app.tasks")?;
    ask(&app)?;
    work();
    let s = ask(&app)?;
    let ultar = ultar_hal_system::SystemSource::running()
        .kernel_rights_table()
        .is_some();
    if let Some(what) = wrong(&s, ultar) {
        let seen = (s.processors, &s.cores, s.cpu_permille, &s.disks);
        return Err(format!(
            "task service: {what} {seen:?} of {}",
            s.processes.len()
        ));
    }
    println!(
        "DIENSTE: task service woken: load of {} processors, {} disks, {} processes and whose they are",
        s.cores.len(),
        s.disks.len(),
        s.processes.len()
    );
    Ok(())
}
