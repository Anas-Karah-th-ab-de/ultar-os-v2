//! `/proc/mounts` and `/proc/<pid>/mountinfo` in the Linux layout: what is mounted where, for the mount namespace of that
//! process. Where nothing can be written both say "ro", as `statfs` does (syscall/statfs.rs). (HW-8d7b36cb ZB6: every place
//! was "ro", the writable /data too, and "(nur lesen)" stood in the type field.)

use crate::fs::{fs_late, Node};
use crate::isolation::mount::{below, MountNs, Opts};
use crate::isolation::NsRef;
use crate::proc;
use crate::trybuf::Text;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt::{Display, Formatter, Result, Write};

/// One line of the tables.
struct Line {
    source: &'static str,
    /// The mount point, as the process sees it.
    at: String,
    kind: &'static str,
    opts: Opts,
    /// What it shows, in the kernel's tree.
    host: String,
}

impl Line {
    fn options(&self) -> &'static str {
        match (self.opts.read_only, self.opts.no_exec) {
            (false, false) => "rw",
            (false, true) => "rw,noexec",
            (true, false) => "ro",
            (true, true) => "ro,noexec",
        }
    }
}

/// A path in these tables: what separates the fields and lines stands there as its number.
struct Field<'a>(&'a str);

impl Display for Field<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        self.0.chars().try_for_each(|c| match c {
            ' ' | '\t' | '\n' | '\\' => write!(f, "\\{:03o}", c as u32),
            c => f.write_char(c),
        })
    }
}

/// What is mounted for the process with the kernel-wide number `tgid`: the disks, or its namespace's table and after it the
/// disks it sees through a bind of a folder above them.
fn lines(tgid: u64) -> Vec<Line> {
    let own = match proc::ns_ref(tgid, "mnt") {
        Some(NsRef::Mnt(ns)) => Some(ns).filter(|ns| !ns.is_initial()),
        _ => None,
    };
    let disks = crate::fs::mounts().into_iter().map(|(p, kind, rw)| (p, kind, Opts { read_only: !rw, no_exec: false }));
    let Some(ns) = own else {
        let line = |source, at: &str, kind| Line { source, at: String::from(at), kind, opts: Opts::default(), host: String::from(at) };
        let disks = disks.map(|(p, kind, opts)| Line { opts, ..line("ultar", &p, kind) });
        // (over "/" lies the layer in memory)
        return disks.chain([line("proc", "/proc", "proc"), line("ram", "/", "ramfs")]).collect();
    };
    let shut = |host: &str| Opts { read_only: fs_late::only_read(host), no_exec: false };
    let own = ns.table().into_iter().map(|(at, kind, opts, host)| Line { source: kind, at, kind, opts: opts.union(shut(&host)), host });
    own.chain(disks.flat_map(|disk| through(&ns, disk))).collect()
}

/// The places at which the disk `(place, type, flags)` is seen in `ns` through a mount above it.
fn through(ns: &Arc<MountNs>, (place, kind, opts): (String, &'static str, Opts)) -> Vec<Line> {
    let seen = |at: String| {
        // (not where a later mount covers the path, and not a mount point: that has its line)
        let t = ns.translate(&at);
        (t.host == place && !t.mount_point).then(|| Line { source: "ultar", at, kind, opts: opts.union(t.opts), host: place.clone() })
    };
    ns.paths_of(&place).into_iter().filter_map(seen).collect()
}

/// `/proc/mounts`, `/proc/<pid>/mounts` of the process `tgid`.
pub fn mounts(tgid: u64) -> Option<Node> {
    let mut s = Text::new();
    for l in lines(tgid) {
        let _ = writeln!(s, "{} {} {} {} 0 0", l.source, Field(&l.at), l.kind, l.options());
    }
    super::file(s.done()?)
}

/// `/proc/<pid>/mountinfo` of the process `tgid`: number, the mount it lies on, device as `stat` names it, the folder of the
/// file system that is shown, mount point, options, `-`, type, source, options of the file system. Which folder of the host
/// it is a cell does not learn: "/" (Linux names it to a container).
pub fn mountinfo(tgid: u64) -> Option<Node> {
    const FIRST: usize = 20;
    let all = lines(tgid);
    let confined = crate::syscall::with(|p| p.g.iso.confined()).unwrap_or(true);
    let mut s = Text::new();
    for (n, l) in all.iter().enumerate() {
        // (the topmost at the longest place above it: the last of those that were there before)
        let above = all[..n].iter().enumerate().filter(|(_, o)| below(&l.at, &o.at).is_some()).max_by_key(|(i, o)| (o.at.len(), *i));
        let on = above.map_or(1, |(i, _)| FIRST + i);
        let (major, minor) = device(crate::fs::device_of(&l.host));
        let root = if confined { String::from("/") } else { crate::fs::on_its_disk(&l.host) };
        let of_disk = if l.opts.read_only && fs_late::only_read(&l.host) { "ro" } else { "rw" };
        let _ = writeln!(s, "{} {on} {major}:{minor} {} {} {} - {} {} {of_disk}", FIRST + n, Field(&root), Field(&l.at), l.options(), l.kind, l.source);
    }
    super::file(s.done()?)
}

/// Major and minor number in `st_dev`, as the C library takes it apart.
fn device(dev: u64) -> (u64, u64) {
    (((dev >> 8) & 0xfff) | ((dev >> 32) & 0xffff_f000), (dev & 0xff) | ((dev >> 12) & 0xffff_ff00))
}
