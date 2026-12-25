//! What runs on this device and how busy it is (OFFEN-PLAN 5.15): `processes` and `services` ask
//! the task service, which only answers here – the helper has no right to end, start or restart
//! anything there (`bus-policy.toml`: `tasks.snapshot` and `tasks.services`, nothing else).

use crate::toolbox::{done, BusTools, CALL_TIME};
use crate::tools::Outcome;
use ultar_bus::messages::tasks::{
    Owner, Service, Services, ServicesReply, Snapshot, SnapshotReply, Start,
};

/// Most processes and services told in one answer.
const SHOWN: usize = 12;
/// Shares are measured between two looks: how long the first one is left alone.
const BETWEEN: std::time::Duration = std::time::Duration::from_millis(600);

fn mib(bytes: u64) -> u64 {
    bytes / (1 << 20)
}

fn percent(permille: u32) -> String {
    format!("{}.{}", permille / 10, permille % 10)
}

/// The load, the memory and the processes that take most of either.
fn load_words(s: &SnapshotReply) -> String {
    let mut text = format!(
        "up {} minutes; {} processors, load {}; memory {} of {} MiB free; graphics {}\n",
        s.uptime_ms / 60_000,
        s.processors,
        s.cpu_permille
            .map_or("not measured".to_owned(), |c| percent(c) + " percent"),
        mib(s.memory_available),
        mib(s.memory_total),
        s.gpu_permille
            .map_or("not measured".to_owned(), |c| percent(c) + " percent"),
    );
    let mut by_memory: Vec<_> = s.processes.iter().collect();
    by_memory.sort_by_key(|p| std::cmp::Reverse(p.memory_bytes));
    // the service lists the busiest first
    let busiest = s.processes.iter().take(SHOWN / 2);
    let mut shown: Vec<u32> = Vec::new();
    for p in busiest.chain(by_memory.into_iter().take(SHOWN / 2)) {
        if shown.contains(&p.pid) {
            continue;
        }
        shown.push(p.pid);
        let owner = match &p.owner {
            Owner::App(id) => format!("app {id}"),
            Owner::Service(name) => format!("service {name}"),
            Owner::System => "system".to_owned(),
        };
        text.push_str(&format!(
            "{} ({owner}): {} percent of one processor, {} MiB\n",
            p.name,
            percent(p.cpu_permille),
            mib(p.memory_bytes)
        ));
    }
    text.push_str(&format!("{} processes in all", s.processes.len()));
    text
}

/// How many services run and how many rest until something wakes them, and each one that does
/// neither although it starts with the system, or that was started again.
fn service_words(r: &ServicesReply) -> String {
    let count = |state: &str| r.services.iter().filter(|s| s.state == state).count();
    let (running, resting) = (count("running"), count("resting"));
    let mut text = format!(
        "{running} of {} services run, {resting} rest until they are needed\n",
        r.services.len()
    );
    let well = |s: &Service| matches!(s.state.as_str(), "running" | "resting");
    let odd: Vec<String> = r
        .services
        .iter()
        .filter(|s| s.restarts > 0 || (s.start == Start::Boot && !well(s)))
        .map(|s| {
            format!(
                "{}: {}, started again {} times",
                s.name, s.state, s.restarts
            )
        })
        .collect();
    if odd.is_empty() {
        text.push_str("none that starts with the system is missing, none was started again");
    } else {
        text.push_str(&odd[..odd.len().min(SHOWN)].join("\n"));
        if odd.len() > SHOWN {
            text.push_str(&format!("\nand {} more", odd.len() - SHOWN));
        }
    }
    text
}

impl BusTools<'_> {
    fn processes(&self) -> Outcome {
        const AWAY: &str = "the task service did not answer";
        let look = || self.client.call(&Snapshot {}, CALL_TIME);
        let Ok(first) = look() else {
            return done(false, AWAY);
        };
        // the first look after the service started has no shares yet
        let now = if first.cpu_permille.is_some() {
            first
        } else {
            std::thread::sleep(BETWEEN);
            look().unwrap_or(first)
        };
        done(true, &load_words(&now))
    }

    fn services(&self) -> Outcome {
        match self.client.call(&Services {}, CALL_TIME) {
            Ok(r) if !r.services.is_empty() => done(true, &service_words(&r)),
            Ok(_) => done(false, "the service manager did not answer"),
            Err(_) => done(false, "the task service did not answer"),
        }
    }

    /// The tools of this file; `None`: another one.
    pub(crate) fn run_tasks(&self, name: &str) -> Option<Outcome> {
        match name {
            "processes" => Some(self.processes()),
            "services" => Some(self.services()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::tasks::Process;

    fn process(pid: u32, name: &str, cpu_permille: u32, mib: u64) -> Process {
        Process {
            pid,
            ppid: 1,
            name: name.into(),
            uid: 1000,
            owner: Owner::App("browser".into()),
            cpu_permille,
            memory_bytes: mib << 20,
            threads: 1,
            main: true,
            read_per_s: 0,
            written_per_s: 0,
        }
    }

    #[test]
    fn the_busiest_and_the_largest_are_told_once() {
        let mut s = SnapshotReply {
            processors: 16,
            cpu_permille: Some(423),
            memory_total: 96 << 30,
            memory_available: 40 << 30,
            processes: (0..40).map(|i| process(100 + i, "idle", 0, 1)).collect(),
            ..Default::default()
        };
        s.processes.insert(0, process(7, "web", 1500, 900));
        s.processes.push(process(8, "large", 1, 5000));
        let text = load_words(&s);
        assert!(text.contains("load 42.3 percent") && text.contains("graphics not measured"));
        assert_eq!(text.matches("web (app browser): 150.0 percent").count(), 1);
        assert!(text.contains("large (app browser)") && text.ends_with("42 processes in all"));
        assert!(text.lines().count() <= SHOWN + 2);
    }

    #[test]
    fn only_services_with_a_problem_are_named() {
        let service = |name: &str, state: &str, restarts, start| Service {
            name: name.into(),
            state: state.into(),
            pid: 0,
            uid: 800,
            restarts,
            start,
            protected: false,
        };
        let mut r = ServicesReply {
            services: vec![
                service("netd", "running", 0, Start::Boot),
                service("printd", "resting", 0, Start::OnDemand),
                // no drive is there: it looked once and went to rest
                service("volumed", "resting", 0, Start::Boot),
            ],
            ..Default::default()
        };
        let text = service_words(&r);
        assert!(text.contains("none that starts with the system is missing"));
        assert!(text.starts_with("1 of 3 services run, 2 rest"), "{text}");
        r.services
            .push(service("audiod", "stopped", 5, Start::Boot));
        let text = service_words(&r);
        assert!(text.contains("audiod: stopped, started again 5 times"));
        assert!(!text.contains("printd") && !text.contains("netd:") && !text.contains("volumed"));
    }
}
