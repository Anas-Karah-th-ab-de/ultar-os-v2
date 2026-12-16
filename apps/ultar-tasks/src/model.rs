//! What the window shows, as data: the tabs, the rows of the tables in their order, the texts
//! of shares and sizes. No widget here – the tests read it directly.

use ultar_bus::messages::tasks::{Owner, Process, Service, ServicesReply, Start};
use ultar_i18n::units::format_size;
use ultar_i18n::Translator;
use ultar_ui::widgets::Label;

/// The tabs, in their order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    /// What runs, the busiest first.
    #[default]
    Processes,
    /// Processor, memory, graphics, network, storage.
    Performance,
    /// The services of the system.
    Services,
    /// What starts with the system, and the apps' background programs.
    Startup,
}

impl Tab {
    /// Every tab, in the order of the bar.
    pub const ALL: [Tab; 4] = [
        Tab::Processes,
        Tab::Performance,
        Tab::Services,
        Tab::Startup,
    ];

    /// The tab's label key.
    pub fn key(self) -> &'static str {
        match self {
            Tab::Processes => "tasks.tab.processes",
            Tab::Performance => "tasks.tab.performance",
            Tab::Services => "tasks.tab.services",
            Tab::Startup => "tasks.tab.startup",
        }
    }

    /// The tab at `index` of the bar.
    pub fn at(index: usize) -> Tab {
        Tab::ALL.get(index).copied().unwrap_or_default()
    }

    /// Its index in the bar.
    pub fn index(self) -> usize {
        Tab::ALL.iter().position(|t| *t == self).unwrap_or(0)
    }
}

/// The columns of the process table, in their order.
pub const PROCESS_COLUMNS: [&str; 5] = [
    "tasks.col.name",
    "tasks.col.owner",
    "tasks.col.cpu",
    "tasks.col.memory",
    "tasks.col.pid",
];

/// The columns of the service table.
pub const SERVICE_COLUMNS: [&str; 4] = [
    "tasks.col.name",
    "tasks.col.state",
    "tasks.col.start",
    "tasks.col.pid",
];

/// The columns of the startup table.
pub const STARTUP_COLUMNS: [&str; 3] = ["tasks.col.name", "tasks.col.kind", "tasks.col.state"];

/// A share in tenths of a percent as the person's locale writes it (`12,5 %`).
pub fn percent(permille: u32, tr: &Translator) -> String {
    let fixed = ultar_i18n::numbers::format_fixed(i64::from(permille), 1, tr.lang());
    Label::key_with("tasks.percent", &[("value", &fixed)])
        .resolve(tr)
        .into_owned()
}

/// A rate in bytes per second (`1,2 MB/s`).
pub fn rate(bytes_per_s: u64, tr: &Translator) -> String {
    let size = format_size(bytes_per_s, tr);
    Label::key_with("tasks.rate", &[("size", &size)])
        .resolve(tr)
        .into_owned()
}

/// The owner as the table shows it.
pub fn owner(owner: &Owner) -> Label {
    match owner {
        Owner::App(app) => Label::key_with("tasks.owner.app", &[("name", app)]),
        Owner::Service(name) => Label::key_with("tasks.owner.service", &[("name", name)]),
        Owner::System => Label::key("tasks.owner.system"),
    }
}

/// Sorts `processes` by column `column` (see [`PROCESS_COLUMNS`]).
pub fn sort_processes(processes: &mut [Process], column: usize, ascending: bool) {
    processes.sort_by(|a, b| {
        let order = match column {
            0 => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            1 => a.owner.cmp(&b.owner),
            2 => a.cpu_permille.cmp(&b.cpu_permille),
            3 => a.memory_bytes.cmp(&b.memory_bytes),
            _ => a.pid.cmp(&b.pid),
        };
        let order = order.then(a.pid.cmp(&b.pid));
        if ascending {
            order
        } else {
            order.reverse()
        }
    });
}

/// Processes whose name or owner contains `filter` (case ignored); all for an empty one.
pub fn filtered<'a>(processes: &'a [Process], filter: &str) -> Vec<&'a Process> {
    let needle = filter.trim().to_lowercase();
    processes
        .iter()
        .filter(|p| {
            if needle.is_empty() {
                return true;
            }
            let owner = match &p.owner {
                Owner::App(n) | Owner::Service(n) => n.to_lowercase(),
                Owner::System => String::new(),
            };
            p.name.to_lowercase().contains(&needle) || owner.contains(&needle)
        })
        .collect()
}

/// The rows of the process table and their keys (the pids).
pub fn process_rows(processes: &[&Process], tr: &Translator) -> (Vec<Vec<Label>>, Vec<u64>) {
    let rows = processes
        .iter()
        .map(|p| {
            vec![
                Label::data(&p.name),
                owner(&p.owner),
                Label::data(&percent(p.cpu_permille, tr)),
                Label::data(&format_size(p.memory_bytes, tr)),
                Label::data(&ultar_i18n::numbers::format_uint(
                    u64::from(p.pid),
                    tr.lang(),
                )),
            ]
        })
        .collect();
    let keys = processes.iter().map(|p| u64::from(p.pid)).collect();
    (rows, keys)
}

/// The key of a state word of the service manager or the launcher.
pub fn state(word: &str) -> Label {
    match word {
        "running" | "starting" | "stopping" | "stopped" | "failed" | "waiting" | "backoff"
        | "done" | "crashed" => Label::key(format!("tasks.state.{word}")),
        other => Label::data(other),
    }
}

/// How a service is started, as the table shows it.
pub fn start(start: Start) -> Label {
    Label::key(match start {
        Start::Boot => "tasks.start.boot",
        Start::OnDemand => "tasks.start.demand",
        Start::Unknown => "tasks.start.unknown",
    })
}

/// A stable key for a row named `name` (FNV-1a).
pub fn name_key(name: &str, app: bool) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ u64::from(app);
    for b in name.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// The rows of the service table.
pub fn service_rows(services: &[Service], tr: &Translator) -> (Vec<Vec<Label>>, Vec<u64>) {
    let pid = |p: u32| {
        if p == 0 {
            Label::data("")
        } else {
            Label::data(&ultar_i18n::numbers::format_uint(u64::from(p), tr.lang()))
        }
    };
    let rows = services
        .iter()
        .map(|s| {
            let name = if s.protected {
                Label::key_with("tasks.protected_name", &[("name", &s.name)])
            } else {
                Label::data(&s.name)
            };
            vec![name, state(&s.state), start(s.start), pid(s.pid)]
        })
        .collect();
    let keys = services.iter().map(|s| name_key(&s.name, false)).collect();
    (rows, keys)
}

/// One row of the startup table: a service that starts with the system, or an app's
/// background program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupItem {
    /// The service's name or the app's id.
    pub name: String,
    /// `true`: an app's background program.
    pub app: bool,
    /// State word.
    pub state: String,
}

/// What starts with the system (services first, then the apps' background programs).
pub fn startup_items(list: &ServicesReply) -> Vec<StartupItem> {
    let services = list
        .services
        .iter()
        .filter(|s| s.start == Start::Boot)
        .map(|s| StartupItem {
            name: s.name.clone(),
            app: false,
            state: s.state.clone(),
        });
    let apps = list.app_services.iter().map(|a| StartupItem {
        name: a.app.clone(),
        app: true,
        state: a.state.clone(),
    });
    services.chain(apps).collect()
}

/// The rows of the startup table.
pub fn startup_rows(items: &[StartupItem]) -> (Vec<Vec<Label>>, Vec<u64>) {
    let rows = items
        .iter()
        .map(|i| {
            let kind = if i.app {
                "tasks.kind.app"
            } else {
                "tasks.kind.service"
            };
            vec![Label::data(&i.name), Label::key(kind), state(&i.state)]
        })
        .collect();
    let keys = items.iter().map(|i| name_key(&i.name, i.app)).collect();
    (rows, keys)
}

/// Time since the start in hours and minutes.
pub fn uptime(ms: u64) -> Label {
    let minutes = ms / 60_000;
    let (h, m) = ((minutes / 60).to_string(), (minutes % 60).to_string());
    Label::key_with("tasks.uptime", &[("hours", &h), ("minutes", &m)])
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
