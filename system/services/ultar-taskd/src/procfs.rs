//! The kernel's process and load files, read and turned into shares.
//!
//! The Ultar kernel offers them in the Linux layout (`kernel/ultar-kern/src/procfs.rs`):
//! `/proc/stat` (busy and idle time of all processors and of each), `/proc/meminfo`,
//! `/proc/uptime`, `/proc/cpuinfo`, `/proc/net/dev`, `/proc/diskstats`, per process `status`
//! (name, parent, ids, resident memory, threads), `schedstat` (nanoseconds on a processor) and
//! `io` (what the disks moved for it), and `/proc/ultar/gpu_busy_ns` and `gpu_bytes` (time the
//! graphics unit worked, memory in its buffers). Only what both kernels write is read, so the
//! same code runs on Linux for the tests. Every file is read with a bound; a file that is
//! missing or malformed leaves its value out, it never fails the snapshot.

use crate::disks::{self, Moved};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;
use ultar_bus::messages::tasks::{
    short_name, Interface, MAX_CORES, MAX_INTERFACES, MAX_PROCESSES,
};

/// Longest file read (the process files are short; `/proc/net/dev` of 16 interfaces too).
const MAX_FILE: u64 = 64 * 1024;

/// One process as the kernel describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Raw {
    /// Process id.
    pub pid: u32,
    /// Parent.
    pub ppid: u32,
    /// Program name.
    pub name: String,
    /// Effective user id.
    pub uid: u32,
    /// Resident memory, bytes.
    pub memory_bytes: u64,
    /// Threads.
    pub threads: u32,
    /// Nanoseconds on a processor since it started.
    pub run_ns: u64,
    /// What the disks read and wrote for it since it started.
    pub disk: Moved,
}

/// The machine at one moment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reading {
    /// Busy and total time of all processors (`/proc/stat`).
    pub cpu: Option<(u64, u64)>,
    /// The same of each processor.
    pub cores: Vec<(u64, u64)>,
    /// `MemTotal`, `MemAvailable` in bytes.
    pub memory: (u64, u64),
    /// Milliseconds since the start.
    pub uptime_ms: u64,
    /// Processors.
    pub processors: u32,
    /// Nanoseconds the graphics unit worked.
    pub gpu_ns: Option<u64>,
    /// Bytes in the graphics buffers of all programs.
    pub gpu_bytes: Option<u64>,
    /// Bytes received and sent per interface.
    pub net: BTreeMap<String, (u64, u64)>,
    /// What each disk did.
    pub disks: BTreeMap<String, disks::Counted>,
    /// The processes.
    pub processes: Vec<Raw>,
}

/// Reads a file of the process tree; `None` when it is missing or unreadable.
fn read(path: &Path) -> Option<String> {
    let file = std::fs::File::open(path).ok()?;
    let mut text = String::new();
    file.take(MAX_FILE).read_to_string(&mut text).ok()?;
    Some(text)
}

/// Busy and total time from `/proc/stat` (first line `cpu  user nice system idle iowait …`).
pub fn cpu_times(stat: &str) -> Option<(u64, u64)> {
    times(stat.lines().find(|l| l.starts_with("cpu "))?)
}

/// Busy and total time of each processor (the lines `cpu0 …`, `cpu1 …`, in their order).
pub fn core_times(stat: &str) -> Vec<(u64, u64)> {
    let own = |l: &&str| {
        let number = l.strip_prefix("cpu").and_then(|l| l.split(' ').next());
        number.is_some_and(|n| n.parse::<u32>().is_ok())
    };
    let lines = stat.lines().filter(own).take(MAX_CORES);
    lines.filter_map(times).collect()
}

/// Busy and total time of one `cpu` line.
fn times(line: &str) -> Option<(u64, u64)> {
    let values: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .filter_map(|v| v.parse().ok())
        .collect();
    if values.len() < 4 {
        return None;
    }
    let total: u64 = values.iter().fold(0u64, |a, v| a.saturating_add(*v));
    let idle = values[3].saturating_add(values.get(4).copied().unwrap_or(0));
    Some((total.saturating_sub(idle), total))
}

/// The value of `field` (`MemTotal:`) in a `key: value kB` file, in bytes.
fn kb_field(text: &str, field: &str) -> Option<u64> {
    let line = text.lines().find(|l| l.starts_with(field))?;
    let kb: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb.saturating_mul(1024))
}

/// `MemTotal` and `MemAvailable` in bytes (0 where missing).
pub fn memory(meminfo: &str) -> (u64, u64) {
    let total = kb_field(meminfo, "MemTotal:").unwrap_or(0);
    let available = kb_field(meminfo, "MemAvailable:")
        .or_else(|| kb_field(meminfo, "MemFree:"))
        .unwrap_or(0);
    (total, available.min(total))
}

/// Milliseconds from `/proc/uptime` (`seconds.hundredths …`).
pub fn uptime_ms(text: &str) -> u64 {
    let first = text.split_whitespace().next().unwrap_or("");
    let (s, frac) = first.split_once('.').unwrap_or((first, "0"));
    let s: u64 = s.parse().unwrap_or(0);
    let hundredths: u64 = frac.get(..2).unwrap_or(frac).parse().unwrap_or(0);
    s.saturating_mul(1000)
        .saturating_add(hundredths.saturating_mul(10))
}

/// Processors listed in `/proc/cpuinfo` (at least one).
pub fn processors(cpuinfo: &str) -> u32 {
    let n = cpuinfo
        .lines()
        .filter(|l| l.starts_with("processor"))
        .count();
    u32::try_from(n.max(1)).unwrap_or(u32::MAX)
}

/// Bytes received and sent per interface from `/proc/net/dev` (the loopback left out).
pub fn net(dev: &str) -> BTreeMap<String, (u64, u64)> {
    let mut out = BTreeMap::new();
    for line in dev.lines().skip(2) {
        let Some((name, rest)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim();
        if name.is_empty() || name == "lo" || out.len() >= MAX_INTERFACES {
            continue;
        }
        let f: Vec<u64> = rest
            .split_whitespace()
            .filter_map(|v| v.parse().ok())
            .collect();
        if f.len() >= 9 {
            out.insert(short_name(name), (f[0], f[8]));
        }
    }
    out
}

/// One process from its `status` and `schedstat`; `None` without a name or ids. What the
/// disks moved for it is not in there.
pub fn process(pid: u32, status: &str, schedstat: Option<&str>) -> Option<Raw> {
    let field = |key: &str| {
        status
            .lines()
            .find_map(|l| l.strip_prefix(key))
            .map(str::trim)
    };
    let name = field("Name:")?;
    let ppid = field("PPid:")?.parse().ok()?;
    // Uid: real effective saved fs – the effective one counts
    let uid = field("Uid:")?.split_whitespace().nth(1)?.parse().ok()?;
    let memory_bytes = kb_field(status, "VmRSS:").unwrap_or(0);
    let threads = field("Threads:").and_then(|t| t.parse().ok()).unwrap_or(1);
    let run_ns = schedstat
        .and_then(|s| s.split_whitespace().next())
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    Some(Raw {
        pid,
        ppid,
        name: short_name(name),
        uid,
        memory_bytes,
        threads,
        run_ns,
        disk: Moved::default(),
    })
}

/// The process tree below `root` (`/proc` on the machine, a directory in tests).
#[derive(Debug, Clone)]
pub struct Tree {
    root: PathBuf,
}

impl Tree {
    /// The tree at `root`.
    pub fn new(root: impl Into<PathBuf>) -> Tree {
        Tree { root: root.into() }
    }

    fn text(&self, rel: &str) -> Option<String> {
        read(&self.root.join(rel))
    }

    /// The processes (at most [`MAX_PROCESSES`]; one that ends while it is read is left out).
    pub fn processes(&self) -> Vec<Raw> {
        let Ok(dir) = std::fs::read_dir(&self.root) else {
            return Vec::new();
        };
        let mut pids: Vec<u32> = dir
            .filter_map(|e| e.ok()?.file_name().to_str()?.parse().ok())
            .collect();
        pids.sort_unstable();
        pids.truncate(MAX_PROCESSES);
        pids.into_iter()
            .filter_map(|pid| {
                let status = self.text(&format!("{pid}/status"))?;
                let sched = self.text(&format!("{pid}/schedstat"));
                let io = self.text(&format!("{pid}/io")).unwrap_or_default();
                Some(Raw {
                    disk: disks::of_process(&io),
                    ..process(pid, &status, sched.as_deref())?
                })
            })
            .collect()
    }

    /// Everything at once.
    pub fn read(&self) -> Reading {
        let text = |rel: &str| self.text(rel).unwrap_or_default();
        let number = |rel: &str| self.text(rel).and_then(|t| t.trim().parse().ok());
        let stat = text("stat");
        Reading {
            cpu: cpu_times(&stat),
            cores: core_times(&stat),
            memory: memory(&text("meminfo")),
            uptime_ms: uptime_ms(&text("uptime")),
            processors: processors(&text("cpuinfo")),
            gpu_ns: number("ultar/gpu_busy_ns"),
            gpu_bytes: number("ultar/gpu_bytes"),
            net: net(&text("net/dev")),
            disks: disks::counted(&text("diskstats")),
            processes: self.processes(),
        }
    }
}

/// Share of `part` in `whole` in tenths of a percent (`None` when `whole` is 0).
pub fn permille(part: u64, whole: u64) -> Option<u32> {
    if whole == 0 {
        return None;
    }
    let p = u128::from(part) * 1000 / u128::from(whole);
    Some(u32::try_from(p).unwrap_or(u32::MAX))
}

/// What changed between two readings `wall` apart.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shares {
    /// Load of all processors, tenths of a percent.
    pub cpu: Option<u32>,
    /// Load of each processor, tenths of a percent.
    pub cores: Vec<u32>,
    /// Graphics unit, tenths of a percent (at most 1000).
    pub gpu: Option<u32>,
    /// Per process id: share of one processor, tenths of a percent.
    pub per_process: BTreeMap<u32, u32>,
    /// Per interface: bytes per second received and sent.
    pub net: BTreeMap<String, (u64, u64)>,
    /// Per process id: bytes per second the disks read and wrote for it.
    pub disk: BTreeMap<u32, Moved>,
}

/// The shares from `before` to `now`, `wall` apart.
pub fn shares(before: &Reading, now: &Reading, wall: Duration) -> Shares {
    let wall_ns = u64::try_from(wall.as_nanos()).unwrap_or(u64::MAX);
    let load = |a: &(u64, u64), b: &(u64, u64)| {
        permille(b.0.saturating_sub(a.0), b.1.saturating_sub(a.1))
    };
    let cpu = before.cpu.zip(now.cpu).and_then(|(a, b)| load(&a, &b));
    let cores = before.cores.iter().zip(&now.cores);
    let cores = cores.map(|(a, b)| load(a, b).unwrap_or(0)).collect();
    let gpu = match (before.gpu_ns, now.gpu_ns) {
        (Some(a), Some(b)) => permille(b.saturating_sub(a), wall_ns).map(|p| p.min(1000)),
        _ => None,
    };
    let ms = u64::try_from(wall.as_millis()).unwrap_or(u64::MAX).max(1);
    let earlier: BTreeMap<u32, &Raw> = before.processes.iter().map(|p| (p.pid, p)).collect();
    let (mut per_process, mut disk) = (BTreeMap::new(), BTreeMap::new());
    for p in &now.processes {
        let Some(was) = earlier.get(&p.pid) else {
            continue;
        };
        if let Some(share) = permille(p.run_ns.saturating_sub(was.run_ns), wall_ns) {
            per_process.insert(p.pid, share);
        }
        disk.insert(p.pid, p.disk.per_second(&was.disk, ms));
    }
    let net = now
        .net
        .iter()
        .map(|(name, (rx, tx))| {
            let (rx0, tx0) = before.net.get(name).copied().unwrap_or((*rx, *tx));
            let rate = |a: u64, b: u64| a.saturating_sub(b).saturating_mul(1000) / ms;
            (name.clone(), (rate(*rx, rx0), rate(*tx, tx0)))
        })
        .collect();
    Shares {
        cpu,
        cores,
        gpu,
        per_process,
        net,
        disk,
    }
}

/// The interfaces of `now` with their rates.
pub fn interfaces(now: &Reading, shares: &Shares) -> Vec<Interface> {
    now.net
        .iter()
        .map(|(name, (rx, tx))| {
            let (rx_per_s, tx_per_s) = shares.net.get(name).copied().unwrap_or((0, 0));
            Interface {
                name: name.clone(),
                rx_per_s,
                tx_per_s,
                rx_total: *rx,
                tx_total: *tx,
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "procfs_tests.rs"]
mod tests;
