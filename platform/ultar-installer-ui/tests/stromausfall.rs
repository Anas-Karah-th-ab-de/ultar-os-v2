//! Power cut during installation and repair on a disk with a volatile write cache: after every write, and
//! with any part of the writes since the last flush lost or torn, the disk holds the old system untouched,
//! no system, or the complete new one – never a half written one that starts.
mod common;
use common::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use ultar_installer_ui::engine::{
    existing, partition_names, read_gpt, repair, write, BlockDevice, EngineError,
    EraseConfirmation, FileDevice, PartRole, Plan,
};
use ultar_installer_ui::wizard::{DiskMode, Step, Wizard};
use ultar_slots::install::{Fill, Target};
use ultar_slots::{Slot, SlotTable};

const SECTOR: usize = 512;
type Sector = [u8; SECTOR];

enum Event {
    Write(u64, Vec<u8>),
    Flush,
}

/// An image file that is never changed: writes go into memory and into the log of the disk's cache.
struct Disk {
    file: FileDevice,
    now: HashMap<u64, Sector>,
    log: Vec<Event>,
    /// Writes until the disk reports an error (`None`: never).
    good_for: Option<usize>,
}

impl Disk {
    fn new(path: &Path) -> Disk {
        Disk {
            file: FileDevice::open_read(path).unwrap(),
            now: HashMap::new(),
            log: Vec::new(),
            good_for: None,
        }
    }
    fn sector(&mut self, n: u64) -> Sector {
        self.now.get(&n).copied().unwrap_or_else(|| {
            let mut b = [0u8; SECTOR];
            self.file.read_at(n * SECTOR as u64, &mut b).unwrap();
            b
        })
    }
}

impl BlockDevice for Disk {
    fn len(&self) -> u64 {
        self.file.len()
    }
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<(), EngineError> {
        self.file.read_at(offset, buf)?;
        let end = offset + buf.len() as u64;
        for n in offset / 512..=(end - 1) / 512 {
            let Some(s) = self.now.get(&n) else { continue };
            for (at, b) in (n * 512..).zip(s) {
                if at >= offset && at < end {
                    buf[(at - offset) as usize] = *b;
                }
            }
        }
        Ok(())
    }
    fn write_at(&mut self, offset: u64, data: &[u8]) -> Result<(), EngineError> {
        if let Some(left) = &mut self.good_for {
            if *left == 0 {
                return Err(EngineError::Io("write", std::io::ErrorKind::Other));
            }
            *left -= 1;
        }
        let (first, last) = (offset / 512, (offset + data.len() as u64 - 1) / 512);
        let mut whole = Vec::with_capacity(((last - first + 1) * 512) as usize);
        for n in first..=last {
            whole.extend_from_slice(&self.sector(n));
        }
        let at = (offset - first * 512) as usize;
        whole[at..at + data.len()].copy_from_slice(data);
        put(&mut self.now, first, &whole, usize::MAX);
        self.log.push(Event::Write(first, whole));
        Ok(())
    }
    fn flush(&mut self) -> Result<(), EngineError> {
        self.log.push(Event::Flush);
        Ok(())
    }
}

/// Small deterministic generator (which writes of the cache survive the cut).
struct Dice(u64);
impl Dice {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

fn put(on: &mut HashMap<u64, Sector>, first: u64, data: &[u8], upto: usize) {
    for (n, s) in (first..).zip(data.chunks_exact(SECTOR)).take(upto) {
        on.insert(n, s.try_into().unwrap());
    }
}

/// Every state a cut can leave: `judge` hears the disk after it and a name for the message.
fn cuts(path: &Path, log: &[Event], mut judge: impl FnMut(&mut Disk, &str)) {
    let mut safe: HashMap<u64, Sector> = HashMap::new();
    let mut cache: Vec<(u64, &[u8])> = Vec::new();
    let mut dice = Dice(0x9E37_79B9_7F4A_7C15);
    for (step, event) in log.iter().enumerate() {
        match event {
            Event::Flush => {
                for (first, data) in cache.drain(..) {
                    put(&mut safe, first, data, usize::MAX);
                }
            }
            Event::Write(first, data) => cache.push((*first, data)),
        }
        // 0: nothing of the cache, 1: only the newest write, 2: all, then random parts (the last torn)
        for kind in 0..5 {
            let mut disk = Disk::new(path);
            disk.now.clone_from(&safe);
            for (i, (first, data)) in cache.iter().enumerate() {
                let newest = i + 1 == cache.len();
                let keep = match kind {
                    0 => false,
                    1 => newest,
                    2 => true,
                    _ => dice.next().is_multiple_of(2),
                };
                let sectors = data.len() / SECTOR;
                let upto = if kind > 2 && newest {
                    dice.next() as usize % (sectors + 1)
                } else {
                    sectors
                };
                if keep {
                    put(&mut disk.now, *first, data, upto);
                }
            }
            judge(&mut disk, &format!("cut after event {step}, kind {kind}"));
            if cache.is_empty() {
                break;
            }
        }
    }
}

fn confirmed(mut w: Wizard) -> (EraseConfirmation, Plan) {
    w.step = Step::Summary;
    let pass = || ultar_installer_ui::secret::Secret::new("km-secret-1");
    w.secrets.password = [pass(), pass()];
    w.erase_confirmed = true;
    w.confirm_install().expect("confirm")
}

fn same(a: &mut dyn BlockDevice, b: &mut dyn BlockDevice, first: u64, last: u64) -> bool {
    let (mut x, mut y) = (vec![0u8; 1 << 20], vec![0u8; 1 << 20]);
    let (mut at, end) = (first * 512, (last + 1) * 512);
    while at < end {
        let n = (end - at).min(1 << 20) as usize;
        a.read_at(at, &mut x[..n]).unwrap();
        b.read_at(at, &mut y[..n]).unwrap();
        if x[..n] != y[..n] {
            return false;
        }
        at += n as u64;
    }
    true
}

/// The sectors of a planned partition the installation writes.
fn written(t: &Target) -> (u64, u64) {
    let n = match t.fill {
        Fill::Copy((f, l)) => l - f + 1,
        Fill::Zero | Fill::BootCtl => t.sectors.min(2048),
    };
    (t.first, t.first + n - 1)
}

/// Installs onto `tgt` in memory and judges every cut; how often the old system was untouched, no system
/// was there, the new one was complete.
fn install_cuts(src: &Path, tgt: &Path, w: Wizard) -> (usize, usize, usize) {
    let (confirm, plan) = confirmed(w);
    let mut done = Disk::new(tgt);
    let mut medium = FileDevice::open_read(src).unwrap();
    let mut quiet = |_: u64, _: u64| {};
    write::execute_on(&plan, &confirm, &mut medium, &mut done, &mut quiet).unwrap();
    let old = disk_info(tgt, "Disk").table.unwrap_or_default();
    let kept = plan.keep.clone().unwrap_or_default();
    let log = std::mem::take(&mut done.log);
    let mut before = FileDevice::open_read(tgt).unwrap();
    let (mut untouched, mut none, mut complete) = (0, 0, 0);
    cuts(tgt, &log, |disk, cut| {
        let Some((h, e)) = read_gpt(disk) else {
            assert!(kept.is_empty(), "{cut}: table of the other systems lost");
            none += 1;
            return;
        };
        let table = existing(&h, &e);
        for k in &kept {
            assert!(table.contains(k), "{cut}: {} left the table", k.name);
            assert!(
                same(disk, &mut before, k.first, k.last),
                "{cut}: {}",
                k.name
            );
        }
        if table == old {
            for o in &old {
                assert!(
                    same(disk, &mut before, o.first, o.last),
                    "{cut}: old {}",
                    o.name
                );
            }
            untouched += 1;
        } else if table == kept {
            none += 1;
        } else {
            for t in plan.layout.iter().filter(|t| t.sectors > 0) {
                let (f, l) = written(t);
                assert!(same(disk, &mut done, f, l), "{cut}: {} incomplete", t.name);
            }
            complete += 1;
        }
    });
    (untouched, none, complete)
}

#[test]
fn whole_disk_old_system_no_system_or_the_complete_new_one() {
    let dir = scratch("strom-ganz");
    let src = medium(&dir);
    let tgt = used_target(&dir, 300 * MIB);
    let w = wizard_at(&src, vec![disk_info(&tgt, "Disk")], Step::Summary);
    let (u, n, c) = install_cuts(&src, &tgt, w);
    assert!(u > 0 && n > 0 && c > 0, "{u} {n} {c}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn beside_another_system_it_always_keeps_starting() {
    let dir = scratch("strom-neben");
    let src = medium(&dir);
    let tgt = used_target(&dir, 600 * MIB);
    let mut w = wizard_at(&src, vec![disk_info(&tgt, "Disk")], Step::Disk);
    w.layout.mode = DiskMode::Beside;
    w.replan();
    let (u, n, c) = install_cuts(&src, &tgt, w);
    assert!(u > 0 && n == 0 && c > 0, "{u} {n} {c}");
    std::fs::remove_dir_all(dir).unwrap();
}

/// An installed disk image.
fn installed(dir: &Path, src: &Path, bytes: u64) -> PathBuf {
    let tgt = used_target(dir, bytes);
    let (confirm, plan) = confirmed(wizard_at(src, vec![disk_info(&tgt, "Disk")], Step::Summary));
    write::execute(&plan, &confirm, &mut |_: u64, _: u64| {}).unwrap();
    tgt
}

#[test]
fn an_old_installation_reused_in_place_never_half_starts() {
    let dir = scratch("strom-manuell");
    let src = medium(&dir);
    let tgt = installed(&dir, &src, 700 * MIB);
    let mut w = wizard_at(&src, vec![disk_info(&tgt, "Disk")], Step::Disk);
    w.layout.mode = DiskMode::Manual;
    w.replan();
    for i in (0..w.layout.manual.len()).rev() {
        w.manual_delete(i);
    }
    let roles = [
        PartRole::Esp,
        PartRole::SlotA,
        PartRole::SlotB,
        PartRole::Data,
    ];
    for (role, sectors) in roles.into_iter().zip(Plan::minimum(&src).unwrap()) {
        assert!(w.manual_create(sectors.div_ceil(2048) + 8), "{role:?}");
        let mut parts = w.layout.manual.iter();
        let new = parts.position(|p| p.existing.is_none() && p.role == PartRole::Keep);
        w.manual_assign(new.unwrap(), role);
    }
    let (u, n, c) = install_cuts(&src, &tgt, w);
    assert!(u > 0 && n > 0 && c > 0, "{u} {n} {c}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_repair_cut_off_leaves_no_slot_to_start() {
    let dir = scratch("strom-reparatur");
    let src = medium(&dir);
    let tgt = installed(&dir, &src, 300 * MIB);
    let plan = repair::plan(&src, &disk_info(&tgt, "Disk"), None).unwrap();
    // damage in every copied part, so that "old" and "new" differ
    let f = std::fs::OpenOptions::new().write(true).open(&tgt).unwrap();
    for (t, e) in &plan.parts {
        if matches!(t.fill, Fill::Copy(_)) {
            use std::os::unix::fs::FileExt;
            f.write_all_at(&[0xEE; 4096], e.first * 512 + 8192).unwrap();
        }
    }
    let confirm = plan.confirm("Disk", "Disk").unwrap();
    let mut done = Disk::new(&tgt);
    let mut medium = FileDevice::open_read(&src).unwrap();
    let mut quiet = |_: u64, _: u64| {};
    repair::execute_on(&plan, &confirm, &mut medium, &mut done, &mut quiet).unwrap();
    let log = std::mem::take(&mut done.log);
    let mut before = FileDevice::open_read(&tgt).unwrap();
    let is_boot = |t: &Target| t.fill == Fill::BootCtl;
    let boot = plan.parts.iter().find(|(t, _)| is_boot(t)).unwrap().1.first;
    let copied: Vec<(u64, u64, &str)> = plan
        .parts
        .iter()
        .filter(|(t, _)| matches!(t.fill, Fill::Copy(_)))
        .map(|(t, e)| (e.first, e.first + written(t).1 - written(t).0, t.name))
        .collect();
    let (mut old, mut none, mut new) = (0, 0, 0);
    cuts(&tgt, &log, |disk, cut| {
        assert!(same(disk, &mut before, 0, 33), "{cut}: partition table");
        let (f, l) = (plan.data.first, plan.data.last);
        assert!(same(disk, &mut before, f, l), "{cut}: data");
        let table = SlotTable::newest([0u64, 64].map(|copy| {
            let mut b = [0u8; 64];
            disk.read_at((boot + copy) * 512, &mut b).unwrap();
            SlotTable::decode(&b).ok()
        }));
        let Some(table) = table else {
            none += 1;
            return;
        };
        if copied
            .iter()
            .all(|(f, l, _)| same(disk, &mut before, *f, *l))
        {
            old += 1;
            return;
        }
        assert!(table.slot(Slot::A).bootable, "{cut}");
        for (f, l, name) in &copied {
            assert!(same(disk, &mut done, *f, *l), "{cut}: {name} half written");
        }
        new += 1;
    });
    assert!(old > 0 && none > 0 && new > 0, "{old} {none} {new}");
    std::fs::remove_dir_all(dir).unwrap();
}

/// A medium that can be read up to a byte only, as one that was pulled out.
struct Pulled(FileDevice, u64);
impl BlockDevice for Pulled {
    fn len(&self) -> u64 {
        self.0.len()
    }
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<(), EngineError> {
        if offset + buf.len() as u64 > self.1 {
            return Err(EngineError::Io("read", std::io::ErrorKind::Other));
        }
        self.0.read_at(offset, buf)
    }
    fn write_at(&mut self, _: u64, _: &[u8]) -> Result<(), EngineError> {
        unreachable!("the medium is never written")
    }
    fn flush(&mut self) -> Result<(), EngineError> {
        Ok(())
    }
}

#[test]
fn a_pulled_medium_and_a_failing_disk_are_told_apart_and_leave_no_system() {
    let dir = scratch("strom-fehler");
    let src = medium(&dir);
    let tgt = used_target(&dir, 300 * MIB);
    let w = wizard_at(&src, vec![disk_info(&tgt, "Disk")], Step::Summary);
    let (confirm, plan) = confirmed(w);
    let mut quiet = |_: u64, _: u64| {};
    let mut disk = Disk::new(&tgt);
    let mut pulled = Pulled(FileDevice::open_read(&src).unwrap(), 3 * MIB);
    let r = write::execute_on(&plan, &confirm, &mut pulled, &mut disk, &mut quiet);
    assert!(matches!(r, Err(EngineError::Medium(_))), "{r:?}");
    assert!(read_gpt(&mut disk).is_none());
    // the disk fails at every single write in turn
    let mut medium = FileDevice::open_read(&src).unwrap();
    for n in 0..200 {
        let mut disk = Disk::new(&tgt);
        disk.good_for = Some(n);
        let r = write::execute_on(&plan, &confirm, &mut medium, &mut disk, &mut quiet);
        if r.is_ok() {
            assert!(n > 10, "{n}");
            std::fs::remove_dir_all(dir).unwrap();
            return;
        }
        assert_eq!(r, Err(EngineError::Io("write", std::io::ErrorKind::Other)));
        if let Some((h, e)) = read_gpt(&mut disk) {
            // the old table before the first step was done, or the complete new one from its backup copy
            let names = partition_names(&h, &e);
            assert!(n <= 1 || names.iter().any(|x| x == "ultar-data"), "{n}");
        }
    }
    panic!("never finished");
}
