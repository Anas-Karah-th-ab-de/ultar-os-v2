//! Verified start (OFFEN-PLAN 7.3a/b): the running slot's system partition is mounted through a
//! checking block device.
//!
//! At start [`crate::fs::mount`] asks [`open_root`]: the verity area behind the slot's ext4
//! (`ultar_verity::area`) is read, its `verity.conf` checked against the signature and the keys
//! built into this kernel, against the root the updater recorded in the slot record
//! (`ULTAR-BOOTCTL`) and against the updater's rollback floor on `ultar-data`
//! (`/ultar/update/state/rollback.a|b`), raised to the loader's floor (`ultar.floor=`, B-04); the decision itself is `ultar_verity::policy`
//! (host-tested). A verified slot is mounted from a [`VerityDev`]: every 4 KiB block read from
//! it is hashed and checked against the tree, lazily, with the proved hash blocks cached. A block
//! that does not match is an I/O error (`EIO` for the file, a line in the log, a counter in
//! `/proc/ultar/verity`); during a trial start it restarts the machine (the loader then spends the
//! attempt and falls back).
//!
//! Release kernel: without a signed verity area the slot is not mounted (clear message on the
//! console and in `/proc/ultar/verity`). Laboratory kernel (cargo feature `verity-labor`): such a
//! slot starts unverified ("ungeprueft"), and the development key is trusted as well.
//! `tools/release/check-kern-verity.sh` refuses a laboratory kernel for a release.

use crate::driver::{BlockDev, Result, BLOCK};
use alloc::boxed::Box;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};
use spin::Mutex;
use ultar_verity::area::{self, HEADER};
use ultar_verity::policy::{self, Decision, Facts};
use ultar_verity::tree::{Geometry, Verifier, VerifyError, BLOCK as VB};

/// Laboratory build: unverified start allowed, development key trusted.
pub const LABOR: bool = cfg!(feature = "verity-labor");

/// Mark of the build in the kernel file, read by `tools/release/check-kern-verity.sh`.
#[cfg(not(feature = "verity-labor"))]
pub static KENNUNG: [u8; 28] = *b"ULTAR-KENNUNG:VERITY=PFLICHT";
/// Mark of the build in the kernel file, read by `tools/release/check-kern-verity.sh`.
#[cfg(feature = "verity-labor")]
pub static KENNUNG: [u8; 26] = *b"ULTAR-KENNUNG:VERITY=LABOR";

/// Keeps [`KENNUNG`] in the kernel file (the linker drops what no code uses).
pub fn kennung() {
    core::hint::black_box(&KENNUNG);
}

/// Proved hash blocks kept (4 KiB each: 2 MiB; one level-0 block covers 512 KiB of data).
const CACHE_BLOCKS: usize = 512;
/// Checked data blocks kept (4 KiB each: 32 MiB, taken only as blocks are read). Every `execve`
/// reads the whole program and every service start executes the launcher (`/sbin/ultar-init`,
/// 2 MiB) once more: without this cache each of those reads was hashed again (under QEMU without
/// KVM some 15 MB/s, while the lock of the block devices is held).
const DATA_CACHE_BLOCKS: usize = 8192;
const SECTOR: u64 = 512;

/// What `/proc/ultar/verity` says.
enum Zustand {
    /// Not an A/B start: nothing to check.
    Aus,
    Geprueft { root: [u8; 32], version: u64 },
    Ungeprueft(&'static str),
    Verweigert(&'static str),
}

static ZUSTAND: Mutex<Zustand> = Mutex::new(Zustand::Aus);
/// TSC ticks spent hashing and comparing.
static TICKS: AtomicU64 = AtomicU64::new(0);
/// Bytes read and checked.
static BYTES: AtomicU64 = AtomicU64::new(0);
static MAPPINGS: Mutex<Vec<Arc<Mapping>>> = Mutex::new(Vec::new());

/// The checked view of a system partition: sector `lba` (512 bytes) of the mapping is byte
/// `lba * 512` of the partition, readable only within the protected data blocks.
pub struct Mapping {
    inner: usize,
    /// first sector of the partition on `inner` (in its sectors)
    first: u64,
    ss: u64,
    data_blocks: u64,
    hash_offset: u64,
    verifier: Mutex<Verifier>,
    /// Data blocks already checked (`ultar_verity::cache`).
    data: Mutex<ultar_verity::cache::DataCache>,
}

impl Mapping {
    /// The device the partition lies on.
    pub fn disk(&self) -> usize {
        self.inner
    }
    fn read_inner(&self, bl: &mut [Box<dyn BlockDev>], byte: u64, buf: &mut [u8]) -> Result<()> {
        crate::driver::read_dev(bl, self.inner, self.first + byte / self.ss, buf)
    }

    /// Reads the blocks from `first` on into `data` (whole blocks) and checks them; keeps them in the
    /// data cache when all passed. `Some((block, error))`: the first block that did not.
    fn check_run(&self, bl: &mut [Box<dyn BlockDev>], first: u64, data: &mut [u8]) -> Result<Option<(u64, VerifyError)>> {
        self.read_inner(bl, first * VB as u64, data)?;
        let t0 = crate::arch::rdtsc();
        let mut bad = None;
        // The proved blocks kept here and below outlive the reader: they are the kernel's, not those of the process
        // that happened to read first. (Until 25.12.2026 they stayed with its group: the removed groups of 14
        // services held 13 MiB, each the blocks of its program.)
        crate::heap::kernel(|| {
            let mut v = self.verifier.lock();
            for (j, block) in data.chunks(VB).enumerate() {
                let hash_offset = self.hash_offset;
                let mut read_hash = |pos: u64, out: &mut [u8]| self.read_inner(bl, hash_offset + pos * VB as u64, out).is_ok();
                if let Err(e) = v.verify(first + j as u64, block, &mut read_hash) {
                    bad = Some((first + j as u64, e));
                    break;
                }
            }
        });
        TICKS.fetch_add(crate::arch::rdtsc().wrapping_sub(t0), Ordering::Relaxed);
        if bad.is_none() {
            // only blocks that passed the check are kept
            crate::heap::kernel(|| {
                let mut c = self.data.lock();
                for (j, block) in data.chunks(VB).enumerate() {
                    c.insert(first + j as u64, block, || crate::mem::try_vec(VB));
                }
            });
            BYTES.fetch_add(data.len() as u64, Ordering::Relaxed);
        }
        Ok(bad)
    }

    /// Reads sectors of the mapping: whole 4 KiB blocks from the partition, each checked.
    pub fn read(&self, bl: &mut [Box<dyn BlockDev>], lba: u64, buf: &mut [u8]) -> Result<()> {
        let start = lba * SECTOR;
        let end = start + buf.len() as u64;
        let (b0, b1) = (start / VB as u64, end.div_ceil(VB as u64));
        if !(buf.len() as u64).is_multiple_of(SECTOR) || b1 > self.data_blocks {
            return Err(String::from("outside the verified area"));
        }
        let n = (b1 - b0) as usize;
        let mut data = crate::mem::try_vec(n * VB).ok_or_else(|| String::from("no memory"))?;
        // blocks checked before come from the cache; the others are read in runs and checked
        let mut missing = alloc::vec![false; n];
        {
            let mut c = self.data.lock();
            for (k, miss) in missing.iter_mut().enumerate() {
                *miss = !c.get(b0 + k as u64, &mut data[k * VB..][..VB]);
            }
        }
        let mut bad = None;
        let mut k = 0;
        while k < n && bad.is_none() {
            if !missing[k] {
                k += 1;
                continue;
            }
            let run = missing[k..].iter().take_while(|m| **m).count();
            bad = self.check_run(bl, b0 + k as u64, &mut data[k * VB..][..run * VB])?;
            k += run;
        }
        if let Some((block, e)) = bad {
            crate::kprintln!("[verity] Block {block} der Systempartition passt nicht zum Hash-Baum ({e:?}) - E/A-Fehler");
            if crate::bootslot::trial() {
                crate::bootslot::start_failed("verity: veraenderter Block der Systempartition");
            }
            return Err(String::from("verity: block does not match"));
        }
        let skip = (start - b0 * VB as u64) as usize;
        let len = buf.len();
        buf.copy_from_slice(&data[skip..skip + len]);
        Ok(())
    }
}

/// The mapping in the list of block devices (read only).
struct VerityDev(Arc<Mapping>);

impl BlockDev for VerityDev {
    fn name(&self) -> String {
        String::from("ultar-system-verity")
    }
    fn sectors(&self) -> u64 {
        self.0.data_blocks * VB as u64 / SECTOR
    }
    fn read(&mut self, _lba: u64, _buf: &mut [u8]) -> Result<()> {
        // reached only through `driver::read_dev`, which routes to `Mapping::read`
        Err(String::from("verity device: read through read_dev"))
    }
    fn verity(&self) -> Option<Arc<Mapping>> {
        Some(self.0.clone())
    }
}

fn read_bytes(disk: usize, first: u64, ss: u64, off: u64, len: usize) -> Option<Vec<u8>> {
    let lba = off / ss;
    let skip = (off % ss) as usize;
    let count = (skip + len).div_ceil(ss as usize);
    let mut b = crate::mem::try_vec(count * ss as usize)?;
    let mut bl = BLOCK.lock();
    crate::driver::read_dev(&mut bl, disk, first + lba, &mut b).ok()?;
    drop(bl);
    Some(b[skip..skip + len].to_vec())
}

/// Whether the ext4 at sector `first` of `disk` carries a verity area (such a file system is
/// mounted read only also outside an A/B start: the installer copies it unchanged).
pub fn has_area(disk: usize, first: u64) -> bool {
    let ss = BLOCK.lock().get(disk).map_or(512, |d| d.sector_size() as u64);
    let Some(sb) = read_bytes(disk, first, ss, area::EXT4_SB_OFFSET, area::EXT4_SB_LEN) else { return false };
    let Some(d) = area::data_bytes(&sb) else { return false };
    read_bytes(disk, first, ss, d, 4).is_some_and(|m| m[..] == area::MAGIC)
}

/// How the slot's system is to be mounted.
pub enum Root {
    /// through the checking device with this index in the block device list
    Verified(usize),
    /// directly (laboratory build only)
    Unverified,
    /// not at all
    Refused(&'static str),
}

/// The start decision for the system partition (`disk`, `first`, `sectors` in the disk's
/// sectors) of `slot`; `floor_files` are the two copies of the updater's rollback floor.
pub fn open_root(disk: usize, first: u64, sectors: u64, slot: ultar_slots::Slot, floor_files: [Option<Vec<u8>>; 2]) -> Root {
    let r = crate::heap::kernel(|| decide(disk, first, sectors, slot, floor_files));
    match &r {
        Root::Verified(_) => {}
        Root::Unverified => {}
        Root::Refused(why) => {
            *ZUSTAND.lock() = Zustand::Verweigert(why);
            crate::kprintln!("[verity] START VERWEIGERT: {why}");
            crate::kprintln!("[verity] Die Systempartition von Slot {} wird nicht eingehaengt (start refused: system partition not verified).", slot.letter());
        }
    }
    r
}

fn decide(disk: usize, first: u64, sectors: u64, slot: ultar_slots::Slot, floor_files: [Option<Vec<u8>>; 2]) -> Root {
    let ss = BLOCK.lock().get(disk).map_or(512, |d| d.sector_size() as u64);
    let part_bytes = sectors * ss;
    let data_bytes = read_bytes(disk, first, ss, area::EXT4_SB_OFFSET, area::EXT4_SB_LEN).and_then(|sb| area::data_bytes(&sb));
    let region = data_bytes.filter(|d| d + HEADER <= part_bytes).and_then(|d| read_bytes(disk, first, ss, d, HEADER as usize)).unwrap_or_else(|| alloc::vec![0u8; HEADER as usize]);
    // the record the updater wrote for this slot (the loader started it, so the table is valid)
    let record_root = crate::rawpart::read_part(ultar_slots::layout::BOOTCTL_PART, ultar_slots::layout::META_OFFSETS[slot.index()], ultar_slots::meta::META_LEN)
        .and_then(|b| ultar_slots::meta::SlotRecord::decode(&b, slot).ok())
        .and_then(|r| r.verity_root);
    // the larger of the updater's copies and the loader's floor (B-04): deleting the copies does not lower it
    let files = ultar_verity::floor::read(floor_files[0].as_deref(), floor_files[1].as_deref());
    let loader = crate::bootslot::loader_floor();
    let floor = ultar_verity::floor::effective(files, loader);
    if let (Ok(f), Ok(l)) = (files, floor) {
        if l > f {
            crate::kprintln!("[verity] Untergrenze {l} vom Lader (Dateien auf ultar-data: {f})");
        }
    }
    let keys = ultar_verity::sign::trusted_keys(LABOR);
    let roots = ultar_verity::kernsig::Keys::builtin(LABOR);
    let t0 = crate::arch::rdtsc();
    let decision = policy::decide(&Facts { lab: LABOR, data_bytes, part_bytes, header: area::parse(&region), record_root, floor, keys: &keys, roots: roots.as_slice() });
    let us = crate::arch::rdtsc().wrapping_sub(t0).saturating_mul(1000) / crate::arch::tsc_khz().max(1);
    let c = match decision {
        Decision::Refused(r) => return Root::Refused(r.text()),
        Decision::Unverified(why) => {
            *ZUSTAND.lock() = Zustand::Ungeprueft(why);
            crate::kprintln!("[verity] UNGEPRUEFT: Slot {} startet ohne Pruefung ({why}) - Laborkern (verity-labor)", slot.letter());
            return Root::Unverified;
        }
        Decision::Verified(c) => c,
    };
    let Some(geo) = Geometry::new(c.data_blocks) else { return Root::Refused("Geometrie") };
    let map = Arc::new(Mapping {
        inner: disk,
        first,
        ss,
        data_blocks: c.data_blocks,
        hash_offset: c.hash_offset,
        verifier: Mutex::new(Verifier::new(geo, &c.salt, c.root, CACHE_BLOCKS)),
        data: Mutex::new(ultar_verity::cache::DataCache::new(DATA_CACHE_BLOCKS)),
    });
    let index = {
        let mut bl = BLOCK.lock();
        bl.push(Box::new(VerityDev(map.clone())));
        bl.len() - 1
    };
    MAPPINGS.lock().push(map);
    *ZUSTAND.lock() = Zustand::Geprueft { root: c.root, version: c.rollback_index };
    crate::kprintln!(
        "[verity] Slot {} geprueft: Signatur gueltig, Fassung {}, Wurzel {}, {} Bloecke ({} us)",
        slot.letter(),
        c.rollback_index,
        &ultar_verity::hex::encode(&c.root)[..16],
        c.data_blocks,
        us
    );
    Root::Verified(index)
}

/// `/proc/ultar/verity`: state, and while verified the counters (blocks, hash blocks read,
/// cache hits, failures, time spent checking).
pub fn proc_text() -> String {
    let head = match &*ZUSTAND.lock() {
        Zustand::Aus => String::from("zustand aus (kein A/B-Start)\n"),
        Zustand::Geprueft { root, version } => alloc::format!("zustand geprueft\nfassung {version}\nwurzel {}\n", ultar_verity::hex::encode(root)),
        Zustand::Ungeprueft(why) => alloc::format!("zustand ungeprueft\ngrund {why}\n"),
        Zustand::Verweigert(why) => alloc::format!("zustand verweigert\ngrund {why}\n"),
    };
    let mut s = head;
    s.push_str(if LABOR { "bau labor\n" } else { "bau release\n" });
    for m in MAPPINGS.lock().iter() {
        let st = m.verifier.lock().stats();
        let dc = m.data.lock().stats();
        let us = TICKS.load(Ordering::Relaxed).saturating_mul(1000) / crate::arch::tsc_khz().max(1);
        let bytes = BYTES.load(Ordering::Relaxed);
        s.push_str(&alloc::format!(
            "bloecke {} hashbloecke_gelesen {} zwischenspeicher_treffer {} fehler {} datenspeicher_treffer {} datenspeicher_bloecke {} pruefzeit_us {} mb_s {}\n",
            st.blocks,
            st.hash_reads,
            st.cache_hits,
            st.failures,
            dc.hits,
            dc.held,
            us,
            bytes.checked_div(us).unwrap_or(0)
        ));
    }
    s
}
