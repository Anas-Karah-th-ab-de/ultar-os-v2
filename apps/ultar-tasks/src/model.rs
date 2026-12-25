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

/// The columns of the process table, in their order (a narrow window leaves out the last one).
pub const PROCESS_COLUMNS: [&str; 6] = [
    "tasks.col.name",
    "tasks.col.owner",
    "tasks.col.cpu",
    "tasks.col.memory",
    "tasks.col.pid",
    "tasks.col.disk",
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

/// Bytes per second the disks move for a process, both ways.
fn disk(p: &Process) -> u64 {
    p.read_per_s.saturating_add(p.written_per_s)
}

/// Sorts `processes` by column `column` (see [`PROCESS_COLUMNS`]). Equal ones stand by name and
/// then by pid, whichever way the column is sorted: a list of idle processes does not turn.
pub fn sort_processes(processes: &mut [Process], column: usize, ascending: bool) {
    let name = |p: &Process| p.name.to_lowercase();
    processes.sort_by(|a, b| {
        let order = match column {
            0 => name(a).cmp(&name(b)),
            1 => a.owner.cmp(&b.owner),
            2 => a.cpu_permille.cmp(&b.cpu_permille),
            3 => a.memory_bytes.cmp(&b.memory_bytes),
            5 => disk(a).cmp(&disk(b)),
            _ => a.pid.cmp(&b.pid),
        };
        let order = if ascending { order } else { order.reverse() };
        order
            .then_with(|| name(a).cmp(&name(b)))
            .then(a.pid.cmp(&b.pid))
    });
}

/// One row of the process table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The process as it was last read.
    pub process: Process,
    /// It ended while the pointer lay over the list: its row stays where it is.
    pub ended: bool,
}

/// How far the rows may move when the processes are read again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hold {
    /// Sorted anew.
    Free,
    /// A process is chosen: the others keep their order, new ones come last.
    Order,
    /// The pointer lies over the list, and what it points at must stay under it: no row moves,
    /// one whose process ended stays too, new ones come last.
    Places,
}

/// Whether `a` and `b` are one process: the system gives a pid again to another program.
pub fn same(a: &Process, b: &Process) -> bool {
    a.pid == b.pid && a.name == b.name
}

/// The rows for the processes running `now` (those `filter` leaves), after the rows shown
/// `before`: sorted by `sort`, or as far as `hold` lets them move.
pub fn arrange(
    before: Vec<Row>,
    now: &[Process],
    sort: (usize, bool),
    filter: &str,
    hold: Hold,
) -> Vec<Row> {
    let mut fresh: Vec<Process> = filtered(now, filter).into_iter().cloned().collect();
    sort_processes(&mut fresh, sort.0, sort.1);
    let mut rows = Vec::with_capacity(fresh.len());
    for row in before.into_iter().filter(|_| hold != Hold::Free) {
        match fresh.iter().position(|p| same(p, &row.process)) {
            Some(at) => rows.push(Row {
                process: fresh.remove(at),
                ended: false,
            }),
            None if hold == Hold::Places => rows.push(Row { ended: true, ..row }),
            None => {}
        }
    }
    let new = |process| Row {
        process,
        ended: false,
    };
    rows.extend(fresh.into_iter().map(new));
    rows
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

/// The rows of the process table (its first `columns` cells) and their keys: the pid, and the
/// name in the upper half – the selection never goes over to another program that got the pid.
pub fn process_rows(
    rows: &[Row],
    columns: usize,
    tr: &Translator,
) -> (Vec<Vec<Label>>, Vec<u64>) {
    let cells = |row: &Row| {
        let p = &row.process;
        let nothing = || Label::data("");
        let (cpu, memory, moved) = if row.ended {
            (Label::key("tasks.process.ended"), nothing(), nothing())
        } else {
            let moved = match disk(p) {
                0 => nothing(),
                bytes => Label::data(&rate(bytes, tr)),
            };
            (
                Label::data(&percent(p.cpu_permille, tr)),
                Label::data(&format_size(p.memory_bytes, tr)),
                moved,
            )
        };
        let pid = ultar_i18n::numbers::format_uint(u64::from(p.pid), tr.lang());
        let mut cells = vec![
            Label::data(&p.name),
            owner(&p.owner),
            cpu,
            memory,
            Label::data(&pid),
            moved,
        ];
        cells.truncate(columns);
        cells
    };
    let key = |row: &Row| {
        let name = name_key(&row.process.name, false);
        u64::from(row.process.pid) | (name >> 32 << 32)
    };
    (
        rows.iter().map(cells).collect(),
        rows.iter().map(key).collect(),
    )
}

/// The key of a state word of the service manager or the launcher.
pub fn state(word: &str) -> Label {
    match word {
        "running" | "starting" | "stopping" | "stopped" | "failed" | "waiting" | "backoff"
        | "done" | "crashed" | "resting" => Label::key(format!("tasks.state.{word}")),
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
