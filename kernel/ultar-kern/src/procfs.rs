//! /proc – Prozess- und Systemangaben im Linux-Format (für ps, free, uptime, top …)

use crate::fs::{DirEnt, Kind, Node};
use crate::isolation::mount::Opts;
use crate::proc::list::{self, Which};
use crate::proc::{self, State};
use crate::trybuf::Text;
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt::Write;

/// `/proc/sys/fs/inotify`: what a program may watch (some look before they do, to say why a file is not followed).
const NOTIFY_BOUNDS: [(&str, usize); 3] =
    [("max_queued_events", crate::notify::MOST_EVENTS), ("max_user_instances", crate::notify::INSTANCES.user), ("max_user_watches", crate::notify::WATCHES.user)];

fn file(s: String) -> Option<Node> {
    Some(Node::File(Arc::new(s.into_bytes())))
}

/// A directory whose entries are the numbers `n`, or nothing if there is no memory for that many.
fn numbers(mut v: Vec<DirEnt>, n: impl ExactSizeIterator<Item = u64>, kind: Kind) -> Option<Node> {
    // (an entry's name is a small object of its own)
    if !crate::mem::try_reserve(&mut v, n.len()) || !crate::trybuf::room_for(64 * n.len()) {
        return None;
    }
    v.extend(n.map(|i| DirEnt::new(format!("{i}"), kind)));
    Some(Node::Dir(v))
}

fn state_char(p: &list::Info) -> char {
    match p.state {
        State::Zombie(_) | State::Exiting | State::Dead => 'Z',
        _ if p.stopped => 'T',
        State::Ready | State::Running(_) => 'R',
        State::Blocked(_) => 'S',
    }
}

/// `/proc/mounts` in the Linux layout: the type alone, its mode in the options (HW-8d7b36cb ZB6: every place was "ro",
/// the writable /data too, and "(nur lesen)" stood in the type field) – "ro" where `statfs` says so too. A process in its
/// own mount namespace reads that namespace's table, and after it the disks it sees through a bind of a folder above them.
fn mounts() -> Option<Node> {
    let mode = |rw: bool, o: Opts| match (rw && !o.read_only, o.no_exec) {
        (true, false) => "rw",
        (true, true) => "rw,noexec",
        (false, false) => "ro",
        (false, true) => "ro,noexec",
    };
    let mut s = Text::new();
    let Some(ns) = proc::reader_mount_ns() else {
        for (p, t, rw) in crate::fs::mounts() {
            let _ = writeln!(s, "ultar {p} {t} {} 0 0", mode(rw, Opts::default()));
        }
        let _ = s.write_str("proc /proc proc rw 0 0\nram / ramfs rw 0 0\n");
        return file(s.done()?);
    };
    for (at, t, o, host) in ns.table() {
        let _ = writeln!(s, "{t} {at} {t} {} 0 0", mode(!crate::fs::fs_late::only_read(&host), o));
    }
    for (p, t, rw) in crate::fs::mounts() {
        for at in ns.paths_of(&p) {
            // (not where a later mount covers the path, and not a mount point: that has its line)
            let seen = ns.translate(&at);
            if seen.host == p && !seen.mount_point {
                let _ = writeln!(s, "ultar {at} {t} {} 0 0", mode(rw, seen.opts));
            }
        }
    }
    file(s.done()?)
}

pub fn open(path: &str) -> Option<Node> {
    let rest = path.strip_prefix("/proc").unwrap_or("").trim_start_matches('/');
    let mut it = rest.splitn(2, '/');
    let first = it.next().unwrap_or("");
    let sub = it.next().unwrap_or("");
    let (total, _, _, _) = crate::mem::stats();
    let free = crate::mem::free_bytes();
    let up = crate::arch::uptime_ms();
    // kernel log, firewall and mesh state belong to the machine: only readers in the initial pid namespace see them
    let host_reader = proc::reader_in_initial_pid_ns();
    match first {
        "" => {
            let v: Vec<DirEnt> = ["meminfo", "uptime", "cpuinfo", "version", "loadavg", "mounts", "stat", "diskstats", "net", "cmdline", "self", "sys", "ultar"]
                .iter()
                .filter(|n| host_reader || !matches!(**n, "ultar" | "diskstats"))
                .map(|n| DirEnt::new(*n, if *n == "self" { Kind::Link } else { Kind::of(matches!(*n, "ultar" | "sys" | "net")) }))
                .collect();
            numbers(v, list::pids()?.into_iter(), Kind::Dir)
        }
        "ultar" if !host_reader => None,
        "ultar" => match sub {
            "" => Some(Node::Dir(["firewall", "sicherheit", "cpu-schutz", "kpti", "sysfilter", "integritaet", "geraet", "ident", "ident_key", "anzeige", "protokoll", "gruppen", "rechenzeit", "rechte", "boot_slot", "boot_trial", "verity", "gpu_busy_ns", "gpu_bytes", "zeitplan", "wlan", "usb4", "ext4", "iommu", "pcie", "acpi", "pci-griffe", "ausgeworfen", "absturz", "energie", "ton"].iter().filter(|n| **n != "gpu_bytes" || crate::svcdev::dri::present()).map(|n| DirEnt::new(*n, Kind::File)).collect())),
            "geraet" => file(crate::geraet::text()),
            // raw hardware serials for ultar-ident: root only (mode 0400, perm.rs)
            "ident" => file(crate::ident::text()),
            // what only this machine's TPM knows, for the same program and as closed (efi/idkey.rs)
            "ident_key" => file(crate::efi::idkey::text()),
            "anzeige" => file(crate::grafik::text()),
            "firewall" => file(crate::firewall::text()),
            // resource groups: the tree with use and limits, the dynamic rules, leak counters
            "gruppen" => file(crate::groups::files::table()?),
            "rechenzeit" => file(rechenzeit()?),
            // who every process is and what it may do: ids and kernel rights
            "rechte" => file(rechte()?),
            // the start as a timeline: kernel stages and the first program starts (ms since the kernel started)
            "zeitplan" => file(crate::kernspeed::timeline_text()),
            "ext4" => file(crate::ext4::cache_text()),
            // DMA protection: every device's domain and what it maps (OFFEN-PLAN 7.12)
            "iommu" => file(crate::iommu::text()),
            "pcie" => file(crate::pcie::text()),
            // the firmware's tables and the devices they describe
            "acpi" => file(crate::devices::acpi::text()),
            // devices driven by driver processes (svcdev/pci.rs)
            "pci-griffe" => file(crate::svcdev::pci::text()),
            // ejected drives that are still put in (fs_late.rs)
            "ausgeworfen" => file(crate::fs::ejected_text()),
            "wlan" => file(crate::drivers::gen_iwl::text()),
            // what the sound nodes are; with the right `sound` only
            "ton" => file(crate::svcdev::tonliste::text()?),
            // USB4/Thunderbolt: domains, routers, port states, tunnels, recent events
            "usb4" => file(crate::drivers::usb4_cmd::text()),
            "sicherheit" => file(crate::sicherheit_text()),
            "cpu-schutz" => file(crate::cpuschutz::text()),
            // KPTI: Zustand und Selbstprüfung der Benutzer-Sicht des lesenden Prozesses (kpti.rs)
            "kpti" => file(crate::kpti::text()),
            "sysfilter" => file(crate::isolation::sysfilter::text()),
            "integritaet" => file(crate::crypt::integritaet_text()),
            // A/B start: the running slot (a, b, or - without the A/B loader)
            "boot_slot" => file(crate::bootslot::proc_text()),
            // trial start: unconfirmed (with its deadline) or confirmed (OFFEN-PLAN 7.5)
            "boot_trial" => file(crate::bootslot::trial_text()),
            // verified start: geprueft / ungeprueft / verweigert, counters (OFFEN-PLAN 7.3)
            "verity" => file(crate::verity::proc_text()),
            // time the GPU's engines worked so far (ns, all queues): the desktop's GPU load
            "gpu_busy_ns" => file(format!("{}\n", crate::drivers::intel_display::gt_exec::busy_ns())),
            // memory in the buffers of the programs that use the GPU (it has none of its own)
            "gpu_bytes" if crate::svcdev::dri::present() => file(format!("{}\n", crate::memfd::gpu_bytes())),
            // the record of the last kernel stop, kept by the firmware (panik.rs; root 0400, perm.rs)
            "absturz" => file(crate::panik::text()),
            // energy used by the processor so far (root 0400, perm.rs)
            "energie" => file(crate::kernspeed::energy_text()),
            // Kernprotokoll (Ringpuffer) – für den Entwickler-Zugang (`ssh ultar kernlog`) und Fehlersuche
            "protokoll" => Some(Node::File(Arc::new(crate::klog::text()?))),
            _ => None,
        },
        // kernel settings in the Linux layout: the largest pipe size (pipe.rs) and the bounds of inotify (notify.rs)
        "sys" => match sub {
            "" => Some(Node::Dir(alloc::vec![DirEnt::new("fs", Kind::Dir)])),
            "fs" => Some(Node::Dir(alloc::vec![DirEnt::new("pipe-max-size", Kind::File), DirEnt::new("inotify", Kind::Dir)])),
            "fs/pipe-max-size" => file(format!("{}\n", crate::pipe::max_size())),
            "fs/inotify" => Some(Node::Dir(NOTIFY_BOUNDS.iter().map(|(name, _)| DirEnt::new(*name, Kind::File)).collect())),
            _ => {
                let bound = NOTIFY_BOUNDS.iter().find(|(name, _)| sub.strip_prefix("fs/inotify/") == Some(name))?;
                file(format!("{}\n", bound.1))
            }
        },
        "meminfo" => {
            // an app in its cell sees its group's memory limit, not the machine; a system
            // service keeps the machine's view although its own group is bounded (the desktop's
            // load display showed "128 MB" on a 96 GB machine)
            let g = crate::syscall::with(|p| p.g.res).unwrap_or(crate::groups::ROOT);
            let path = crate::groups::files::path_of(g);
            let cell = ["/apps", "/cells"].iter().any(|r| path == *r || path.strip_prefix(r).is_some_and(|x| x.starts_with('/')));
            let (total, free) = if cell { crate::groups::memory_view(g, total, free) } else { (total, free) };
            file(format!(
            "MemTotal:       {:>8} kB\nMemFree:        {:>8} kB\nMemAvailable:   {:>8} kB\nBuffers:               0 kB\nCached:                0 kB\nSwapCached:            0 kB\nSwapTotal:             0 kB\nSwapFree:              0 kB\nShmem:                 0 kB\n",
            total >> 10,
            free >> 10,
            free >> 10
            ))
        }
        // kernel arguments for user space: the installer session names its profile (ultar-init)
        "cmdline" if sub.is_empty() => file(format!("{}\n", if crate::install::sitzung_aktiv() { "ultar.profile=installer" } else { "" })),
        "uptime" => file(format!("{}.{:02} {}.{:02}\n", up / 1000, up % 1000 / 10, up / 1000, up % 1000 / 10)),
        "loadavg" => {
            file(format!("0.00 0.00 0.00 1/{} {}\n", list::count(), list::one(Which::Own).map_or(0, |p| p.pid)))
        }
        // room below 2 GiB for `MAP_32BIT` (paging.rs): the Android runtime's start program reads it
        "ultar_low_mb" if sub.is_empty() => file(format!("{}\n", crate::paging::low_room_mb())),
        "version" => file(String::from(concat!("Linux version 6.8.0-ultar-kern (Ultar-Kern 0.4, ", ultar_brand::vendor!(), ") #1\n"))),
        "mounts" => mounts(),
        "stat" => {
            // busy time as user time, idle time: the load of all cores (Linux layout)
            let mut s = Text::new();
            let _ = write!(s, "cpu  ");
            for core in core::iter::once(None).chain((0..crate::apic::cpu_count().0).map(Some)) {
                let (busy, idle) = core.map_or_else(crate::apic::cpu_times, |c| crate::apic::core_times(c as usize));
                if let Some(c) = core {
                    let _ = write!(s, "cpu{c} ");
                }
                let _ = writeln!(s, "{busy} 0 0 {idle} 0 0 0 0 0 0");
            }
            let _ = write!(s, "btime 0\nprocesses {}\n", list::count());
            file(s.done()?)
        }
        // what the disks did so far (the machine's: an app in its cell does not see them)
        "diskstats" if host_reader => file(crate::diskstat::text()?),
        // traffic of the active network interface in the Linux layout
        "net" => {
            // the network cards and the routes belong to the host's network namespace: a reader
            // in another one sees its loopback only (isolation/net.rs)
            let ns = crate::isolation::net::NetView::current().ns;
            match sub {
                "" => Some(Node::Dir(alloc::vec![
                    DirEnt::new("dev", Kind::File),
                    DirEnt::new("tcp", Kind::File),
                ])),
                "dev" => file(crate::net::dev_text(ns)),
                // TCP sockets of the reader's namespace with their owners (Linux layout)
                "tcp" => file(crate::socket::tcp_text(ns)?),
                "tcp6" if crate::ip6::on() => file(crate::socket::tcp6_text(ns)?),
                "ultar_routes" if ns == crate::isolation::net::HOST => file(crate::route::text()),
                _ => None,
            }
        }
        "cpuinfo" => {
            let mut nb = [0u8; 48];
            let name = String::from(crate::arch::cpu_name(&mut nb));
            let (on, _) = crate::apic::cpu_count();
            let mut s = String::new();
            for i in 0..on {
                s += &format!("processor\t: {i}\nvendor_id\t: x86_64\nmodel name\t: {name}\ncpu MHz\t\t: {}\n\n", crate::arch::tsc_khz() / 1000);
            }
            file(s)
        }
        pid => {
            // numbers are those of the reader's pid namespace; processes outside it do not exist here
            let p = list::one(which(pid)?)?;
            match sub {
                "ns" => Some(Node::Dir(["mnt", "pid", "user"].iter().map(|n| DirEnt::new(*n, Kind::Link)).collect())),
                "ns/mnt" | "ns/pid" | "ns/user" => file(ns_name(p.global, &sub[3..])?),
                "auxv" => Some(Node::File(Arc::new(list::auxv(p.global)?))),
                // resource group in the Linux form; a reader inside a pid namespace (a cell) only learns
                // that it is in "its" group, not where that lies in the machine's tree
                "cgroup" => file(if host_reader { format!("0::{}\n", crate::groups::files::path_of(p.res)) } else { String::from("0::/\n") }),
                "" => Some(Node::Dir(["stat", "schedstat", "io", "cmdline", "status", "comm", "exe", "auxv", "cgroup", "ns", "fd", "cwd", "root", "maps", "uid_map", "gid_map", "setgroups"].iter().map(|n| DirEnt::new(*n, if is_link(n) { Kind::Link } else { Kind::of(matches!(*n, "ns" | "fd")) })).collect())),
                // the own group's descriptors and address space; other processes keep theirs
                "fd" if p.global == proc::current_group() => {
                    let room = crate::syscall::with(|q| q.g.fds.len())?;
                    let mut n = crate::mem::try_with_capacity(room)?;
                    crate::syscall::with(|q| n.extend(q.g.fds.iter().take(room).enumerate().filter(|(_, d)| d.is_some()).map(|(i, _)| i as u64)));
                    numbers(Vec::new(), n.into_iter(), Kind::Link)
                }
                "maps" if p.global == proc::current_group() => file(maps()?),
                "maps" => file(String::new()),
                // a user namespace's maps (isolation/userns.rs); the identity map of the initial one
                "uid_map" | "gid_map" | "setgroups" => file(crate::isolation::idmaps::map_text(p.global, sub)?),
                // utime stime cutime cstime in 1/100 s (fields 14–17), threads (20)
                "stat" => file(format!(
                    "{} ({}) {} {} {} {} 0 0 0 0 0 0 0 {} {} {} {} 20 0 {} 0 0 {} {} 0\n",
                    p.pid,
                    &*p.name,
                    state_char(&p),
                    p.ppid,
                    p.pgid,
                    p.sid,
                    p.acct.0.times().0 / 10_000_000,
                    p.acct.0.times().1 / 10_000_000,
                    p.acct.1.times().0 / 10_000_000,
                    p.acct.1.times().1 / 10_000_000,
                    p.threads,
                    p.size.0,
                    p.pages
                )),
                // time on a processor (ns), time ready but waiting for one (ns), times put on one
                "schedstat" => file(format!("{} {} {}\n", crate::acct::ns(p.acct.0.run), crate::acct::ns(p.acct.0.delay), p.acct.0.runs)),
                // what the disks read and wrote for it (diskstat.rs); what it asked for by `read` and `write` is
                // not counted, so those lines of Linux are left out
                "io" => file(format!("read_bytes: {}\nwrite_bytes: {}\ncancelled_write_bytes: 0\n", p.acct.0.io[0], p.acct.0.io[1])),
                "cmdline" => Some(Node::File(Arc::new(list::cmdline(p.global)?))),
                // the name the program gave itself (`PR_SET_NAME` of its first thread), else the program's; the
                // kernel's own lists and messages keep the program's name - nobody hides there
                "comm" => file(format!("{}\n", chosen_name(p.global).as_deref().unwrap_or(&p.name))),
                // the program's file. Never a path below /proc again: a process started through
                // `/proc/self/exe` had that path recorded as its program, and opening it led back here
                // without end – the kernel stack ran over by megabytes into whatever lay below it
                "exe" => exe_file(&list::exe(p.global)?).and_then(|f| crate::fs::open(&f)),
                "status" => file(format!(
                    "Name:\t{}\nState:\t{}\nPid:\t{}\nPPid:\t{}\n{}VmPeak:\t{:8} kB\nVmSize:\t{:8} kB\nVmHWM:\t{:8} kB\nVmRSS:\t{:8} kB\nThreads:\t{}\nvoluntary_ctxt_switches:\t{}\nnonvoluntary_ctxt_switches:\t{}\n",
                    &*p.name,
                    state_char(&p),
                    p.pid,
                    p.ppid,
                    status_ids(p.global),
                    p.size.1 / 1024,
                    p.size.0 / 1024,
                    p.most * 4,
                    p.pages * 4,
                    p.threads,
                    p.acct.0.waits,
                    p.acct.0.runs.saturating_sub(p.acct.0.waits)
                )),
                _ => None,
            }
        }
    }
}

/// `/proc/ultar/rechenzeit`: every process the reader sees, the busiest first – time on a
/// processor since it started (the part inside the kernel apart), how often it was put on one
/// and how often it went to sleep and was woken: what tells which program keeps the machine busy.
fn rechenzeit() -> Option<String> {
    let mut all = list::all()?;
    all.sort_unstable_by_key(|p| core::cmp::Reverse(p.acct.0.run));
    let ms = |t: u64| crate::acct::ns(t) / 1_000_000;
    let mut s = Text::new();
    let _ = writeln!(s, "laufzeit {} ms, aufgegebene Seiten {}\n     pid  rechnen_ms    kern_ms     laeufe    wecken faeden gruppe name", crate::arch::uptime_ms(), crate::paging::mark::lost());
    for p in all.iter() {
        let a = p.acct.0;
        let _ = writeln!(s, "{:>8} {:>11} {:>10} {:>10} {:>9} {:>6} {:>6} {}", p.pid, ms(a.run), ms(a.sys), a.runs, a.waits, p.threads, p.res, &*p.name);
    }
    s.done()
}

/// Ids, rights (raw mask) and the number of system calls the filter allows (`None`: unfiltered,
/// `isolation/sysfilter.rs`), whether it takes no new privileges (`PR_SET_NO_NEW_PRIVS`) and whether it has
/// no network at all (`PR_ULTAR_NET_OFF`), of the thread with kernel-wide id `global`; `None` once it is gone.
fn identity(global: u64) -> Option<(crate::cred::Cred, u64, Option<u32>, bool, bool)> {
    proc::PROCS.lock().iter().find(|p| p.pid == global).map(|p| (p.g.iso.cred, p.g.iso.rights.bits(), p.sysfilter.as_ref().map(|f| f.anzahl()), p.prctl.keine_neuen_rechte, p.g.iso.netz_aus))
}

/// The name the first thread of process `global` set with `PR_SET_NAME`.
fn chosen_name(global: u64) -> Option<String> {
    let name = proc::PROCS.lock().iter().find(|p| p.pid == global)?.prctl.name?;
    let end = name.iter().position(|b| *b == 0).unwrap_or(name.len());
    Some(String::from_utf8_lossy(&name[..end]).into_owned())
}

/// Owner of `/proc/<pid>` and everything below it, as Linux shows it: the effective user and group
/// id of that process (`ps` takes the user column from there; it named every process "root",
/// OFFEN-PLAN 3.27). `None` for other paths and for a process the reader does not see (another pid
/// namespace, gone). Lock order: takes `PROCS` like every other look at `/proc` (`open` takes it
/// for the same path before `perm::of` gets here) – no caller of `perm::of` holds it.
pub fn owner(path: &str) -> Option<(u32, u32)> {
    let which = crate::devnum::proc_pid(path)?;
    let ps = proc::PROCS.lock();
    let me = proc::current();
    let reader = ps.iter().find(|p| p.pid == me);
    let tgid = match which {
        crate::devnum::ProcPid::Own => reader?.tgid,
        crate::devnum::ProcPid::Num(n) => {
            let ns = reader.map(|p| p.link.ns().clone()).unwrap_or_else(crate::isolation::pid::PidNs::initial);
            ps.iter().find(|p| p.pid == p.tgid && ns.local(p.pid) == Some(n))?.pid
        }
    };
    let c = ps.iter().find(|p| p.pid == tgid)?.g.iso.cred;
    Some((c.euid(), c.egid()))
}

/// The lines `Uid:`, `Gid:` of `/proc/<pid>/status` as on Linux (real, effective, saved, file-system
/// id), `UltarRights:`, the kernel rights the process holds (hexadecimal mask, `isolation/rights.rs`),
/// and `Seccomp:` as Linux shows it (0 = no system call filter, 2 = a filter).
fn status_ids(global: u64) -> String {
    let Some((mut c, rights, filter, nnp, _)) = identity(global) else { return String::new() };
    crate::isolation::idmaps::show_all(crate::isolation::userns::Kind::User, &mut c.uid);
    crate::isolation::idmaps::show_all(crate::isolation::userns::Kind::Group, &mut c.gid);
    format!(
        "Uid:\t{}\t{}\t{}\t{}\nGid:\t{}\t{}\t{}\t{}\nUltarRights:\t{rights:05x}\nNoNewPrivs:\t{}\nSeccomp:\t{}\n",
        c.uid[0], c.uid[1], c.uid[2], c.uid[1], c.gid[0], c.gid[1], c.gid[2], c.gid[1],
        nnp as u8,
        if filter.is_some() { 2 } else { 0 }
    )
}

/// `/proc/ultar/rechte`: every process the reader sees with its effective user and group id, its
/// kernel rights (hexadecimal mask; `3ffff` = all), its resource group and its system call filter
/// (number of allowed calls; `-` = none) – who still runs as root, with rights or unfiltered, at one look.
fn rechte() -> Option<String> {
    let mut s = Text::new();
    let _ = s.write_str("     pid    uid    gid rechte gruppe filter netz name\n");
    for p in list::all()? {
        let Some((c, rights, filter, _, netz_aus)) = identity(p.global) else { continue };
        let filter = filter.map_or(String::from("-"), |n| format!("{n}"));
        let _ = writeln!(s, "{:>8} {:>6} {:>6} {:>6x} {:>6} {:>6} {:>4} {}", p.pid, c.euid(), c.egid(), rights, p.res, filter, if netz_aus { "aus" } else { "an" }, &*p.name);
    }
    s.done()
}

/// Number of a kernel object as `pipe:[N]`/`socket:[N]` show it (no kernel address leaves the kernel).
fn obj_id<T: ?Sized>(a: &Arc<T>) -> u64 {
    (Arc::as_ptr(a) as *const u8 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40
}

/// Where the open file `node` is in `view`, as Linux shows it: the name it has now, or the last one it had.
fn file_link(node: &crate::ofile::Node, view: &crate::isolation::path::View) -> String {
    let last = node.last();
    let shown = view.view_of(&last).unwrap_or(last);
    if node.path().is_some() { shown } else { format!("{shown} (deleted)") }
}

/// What `readlink("/proc/self/fd/N")` shows for a descriptor, in the view `view` of the reader.
pub fn fd_link(d: &crate::proc::Fd, view: &crate::isolation::path::View) -> String {
    use crate::proc::FdKind as K;
    match &d.kind {
        K::File { of, .. } => file_link(of.node(), view),
        K::Dir(d) => d.shown(view),
        K::PipeR(p) | K::PipeW(p) => format!("pipe:[{}]", obj_id(p)),
        K::UnixConn(r, _) => format!("socket:[{}]", obj_id(r)),
        K::UnixSock(u) => format!("socket:[{}]", obj_id(u)),
        K::Sock(h) => format!("socket:[{}]", obj_id(h)),
        K::Console => String::from("/dev/console"),
        K::Null => String::from("/dev/null"),
        K::Zero => String::from("/dev/zero"),
        K::Random => String::from("/dev/urandom"),
        K::Pty(_, _, e) if e.master => String::from("/dev/ptmx"),
        K::Pty(_, _, e) => format!("/dev/pts/{}", e.pty.num),
        K::EventFd(..) => String::from("anon_inode:[eventfd]"),
        K::Epoll(..) => String::from("anon_inode:[eventpoll]"),
        K::Inotify(..) => String::from("anon_inode:inotify"),
        K::TimerFd(..) => String::from("anon_inode:[timerfd]"),
        K::SigFd(..) => String::from("anon_inode:[signalfd]"),
        K::Mem(_, d) => d.file.as_ref().map_or_else(|| String::from("/memfd: (deleted)"), |n| file_link(n, view)),
        K::Ns(..) => String::from("anon_inode:[ns]"),
        K::Fb(f) => alloc::format!("/dev/fb{}", f.1),
        _ => String::from("anon_inode:[ultar]"),
    }
}

/// `/proc/<pid>/maps` of the own group: every range of its address space in the Linux layout
/// (`start-end perms offset dev inode name`) – reserved ranges, mapped pages, shared mappings,
/// the stack (`[stack]`) and the heap (`[heap]`). glibc's `pthread_getattr_np` (ART: the thread's
/// stack) finds the main stack here.
fn maps() -> Option<String> {
    crate::syscall::with(|p| {
        let sp = p.g.space.as_ref()?;
        let mut v = sp.ranges()?;
        let (stack_lo, stack_top) = (p.g.vm.stack_top - p.g.vm.stack_room, p.g.vm.stack_top);
        let (brk0, brk) = (p.g.brk.start, p.g.brk.end);
        v.sort_unstable_by_key(|r| r.0);
        let mut s = Text::new();
        for (a, b, w, x, shared) in v {
            let name = if a >= stack_lo && b <= stack_top {
                "[stack]"
            } else if brk > brk0 && a >= brk0 && b <= brk.next_multiple_of(4096) {
                "[heap]"
            } else {
                ""
            };
            let perms = format!("r{}{}{}", if w { 'w' } else { '-' }, if x { 'x' } else { '-' }, if shared { 's' } else { 'p' });
            let gap = if name.is_empty() { "" } else { "                          " };
            if writeln!(s, "{a:08x}-{b:08x} {perms} 00000000 00:00 0 {gap}{name}").is_err() || s.len() > 4 << 20 {
                break;
            }
        }
        s.done()
    })
    .flatten()
}

/// Name of a namespace as Linux prints it (`mnt:[4]`), for the group with the kernel-wide number `tgid`.
pub fn ns_name(tgid: u64, kind: &str) -> Option<String> {
    Some(match proc::ns_ref(tgid, kind)? {
        crate::isolation::NsRef::Mnt(m) => format!("mnt:[{}]", m.id()),
        crate::isolation::NsRef::Pid(n) => format!("pid:[{}]", n.id()),
        crate::isolation::NsRef::User(n) => format!("user:[{}]", n.map_or(0, |n| n.id)),
    })
}

/// The file behind a recorded program path: the path itself, or – for `/proc/<pid>/exe` – the program
/// of that process, followed for a few steps at most; `None` when it still names an entry of /proc
/// (a loop, or a process that is gone).
pub fn exe_file(path: &str) -> Option<String> {
    let mut at = String::from(path);
    for _ in 0..4 {
        if !at.starts_with("/proc/") {
            return Some(at);
        }
        let (tgid, entry) = pid_entry(&at)?;
        if entry != "exe" {
            return None;
        }
        let next = list::exe(tgid)?;
        if next == at {
            return None;
        }
        at = next;
    }
    None
}

/// Whether the entry `entry` of `/proc/<pid>` is a link: its program, its places, what is behind a
/// descriptor or a namespace handle.
pub fn is_link(entry: &str) -> bool {
    matches!(entry, "exe" | "cwd" | "root") || ["fd/", "ns/"].iter().any(|d| entry.strip_prefix(d).is_some_and(|n| !n.is_empty() && !n.contains('/')))
}

/// If the host path is `/proc/<pid>/ns/<kind>` or `/proc/<pid>/exe` of a process the reader can see:
/// (kernel-wide group number, entry name).
pub fn pid_entry(path: &str) -> Option<(u64, &str)> {
    let rest = path.strip_prefix("/proc/")?;
    let (pid, entry) = rest.split_once('/')?;
    Some((list::one(which(pid)?)?.global, entry))
}

/// The process a name below `/proc` means.
fn which(pid: &str) -> Option<Which> {
    if pid == "self" { Some(Which::Own) } else { pid.parse().ok().map(Which::Seen) }
}
