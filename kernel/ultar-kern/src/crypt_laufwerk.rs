//! Encrypted drives of the person and encrypted partitions of other systems (LUKS1, LUKS2; OFFEN-PLAN 9.9b, 9.6a).
//!
//! A partition without a file system the kernel knows that begins with a LUKS header is noted ([`found`]) and listed in
//! [`CONTROL`]; nothing is mounted. The drive service reads the header through the partition's raw node
//! (`rawpart/wechsel.rs`), derives the key from the person's passphrase and writes `auf <name> <offset in bytes>
//! <bytes of an encryption block> <key in hex>` to the same file. As with the data partition (`crypt.rs`) the kernel
//! never sees the passphrase and parses no header. It lays a decrypted view over the data ([`View`]) and mounts the file
//! system in it at the partition's own place `/media/<name>` (or the logical volumes in it beside that): written on a
//! drive that can be pulled, read only on a disk built into the computer. The key is overwritten when the last of these
//! mounts is gone ([`settle`]), when the drive is pulled out ([`mark_pulled`]) and before the computer goes down.
//!
//! Cipher: `aes-xts-plain64` with 256 or 512 bits of key and blocks of 512 or 4096 bytes; the tweak is the number of
//! the block's first 512-byte sector, as dm-crypt counts. RustCrypto `aes` and `xts-mode`, like `crypt.rs`.

use crate::crypt::{buffer, wipe};
use crate::driver::{BlockDev, Result, BLOCK};
use crate::rawpart::wechsel::{held, VOLUMED_ID};
use aes::cipher::{generic_array::GenericArray, KeyInit};
use aes::{Aes128, Aes256};
use alloc::boxed::Box;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};
use spin::Mutex;
use xts_mode::{get_tweak_default, Xts128};

const SECTOR: u64 = 512;
const ENOENT: i64 = 2;
const EIO: i64 = 5;
const EACCES: i64 = 13;
const EBUSY: i64 = 16;
const ENODEV: i64 = 19;
const EINVAL: i64 = 22;
/// The control file: the list when read, the opening when written.
pub const CONTROL: &str = "/sys/kernel/ultar/laufwerke";
/// Most encrypted partitions noted at once.
const MAX_DRIVES: usize = 32;

#[allow(clippy::large_enum_variant)] // one per opened partition; a box would only move the round keys to another place
enum Xts {
    Long(Xts128<Aes256>),
    Short(Xts128<Aes128>),
}

impl Xts {
    fn new(key: &[u8]) -> Option<Xts> {
        let half = |i: usize| &key[i * key.len() / 2..(i + 1) * key.len() / 2];
        match key.len() {
            64 => Some(Xts::Long(Xts128::new(Aes256::new(GenericArray::from_slice(half(0))), Aes256::new(GenericArray::from_slice(half(1)))))),
            32 => Some(Xts::Short(Xts128::new(Aes128::new(GenericArray::from_slice(half(0))), Aes128::new(GenericArray::from_slice(half(1)))))),
            _ => None,
        }
    }

    /// `buf` (whole blocks of `step` sectors) from sector `first` on.
    fn run(&self, seal: bool, first: u64, step: u64, buf: &mut [u8]) {
        let (size, at) = ((step * SECTOR) as usize, u128::from(first / step));
        let tweak = |n: u128| get_tweak_default(n * u128::from(step));
        match (self, seal) {
            (Xts::Long(x), true) => x.encrypt_area(buf, size, at, tweak),
            (Xts::Long(x), false) => x.decrypt_area(buf, size, at, tweak),
            (Xts::Short(x), true) => x.encrypt_area(buf, size, at, tweak),
            (Xts::Short(x), false) => x.decrypt_area(buf, size, at, tweak),
        }
    }
}

/// The data of an opened volume, decrypted: sector `lba` is sector `first + lba` of device `inner`.
pub struct View {
    inner: usize,
    first: u64,
    /// Whole encryption blocks only.
    sectors: u64,
    /// Sectors of one encryption block (1 or 8).
    step: u64,
    write: bool,
    /// The key schedule; `None` once the volume is closed: every access fails.
    xts: Mutex<Option<Xts>>,
    /// The disk beneath was pulled out.
    gone: AtomicBool,
}

impl View {
    /// Whether the volume may be written (it lies on a drive that can be pulled).
    pub fn writable(&self) -> bool {
        self.write
    }

    fn close(&self) {
        // (`aes` clears the round keys when it is dropped: feature `zeroize`)
        self.xts.lock().take();
    }

    /// The whole encryption blocks around `len` bytes at `lba`: first sector and sectors.
    fn around(&self, lba: u64, len: usize) -> Result<(u64, u64)> {
        let n = len as u64 / SECTOR;
        if !(len as u64).is_multiple_of(SECTOR) || lba.checked_add(n).is_none_or(|end| end > self.sectors) {
            return Err(String::from("outside the encrypted area"));
        }
        let from = lba - lba % self.step;
        Ok((from, (lba + n).next_multiple_of(self.step) - from))
    }

    fn crypt(&self, seal: bool, first: u64, buf: &mut [u8]) -> Result<()> {
        let xts = self.xts.lock();
        xts.as_ref().ok_or_else(|| String::from("volume closed"))?.run(seal, first, self.step, buf);
        Ok(())
    }

    pub fn read(&self, bl: &mut [Box<dyn BlockDev>], lba: u64, buf: &mut [u8]) -> Result<()> {
        let (from, n) = self.around(lba, buf.len())?;
        let dev = bl.get_mut(self.inner).ok_or_else(|| String::from("device gone"))?;
        if n * SECTOR == buf.len() as u64 {
            crate::diskstat::read(dev.as_mut(), self.inner, self.first + from, buf)?;
            return self.crypt(false, from, buf);
        }
        let mut whole = buffer((n * SECTOR) as usize).ok_or_else(|| String::from("no memory"))?;
        crate::diskstat::read(dev.as_mut(), self.inner, self.first + from, &mut whole)?;
        self.crypt(false, from, &mut whole)?;
        let skip = ((lba - from) * SECTOR) as usize;
        buf.copy_from_slice(&whole[skip..skip + buf.len()]);
        wipe(&mut whole);
        Ok(())
    }

    pub fn write(&self, bl: &mut [Box<dyn BlockDev>], lba: u64, data: &[u8]) -> Result<()> {
        if !self.write {
            return Err(String::from("read-only volume"));
        }
        let (from, n) = self.around(lba, data.len())?;
        let mut whole = buffer((n * SECTOR) as usize).ok_or_else(|| String::from("no memory"))?;
        let skip = ((lba - from) * SECTOR) as usize;
        if whole.len() != data.len() {
            // only a part of the first or last block changes: the rest of it stays as it is
            self.read(bl, from, &mut whole)?;
        }
        whole[skip..skip + data.len()].copy_from_slice(data);
        self.crypt(true, from, &mut whole)?;
        let dev = bl.get_mut(self.inner).ok_or_else(|| String::from("device gone"))?;
        crate::diskstat::write(dev.as_mut(), self.inner, self.first + from, &whole)
    }

    pub fn flush(&self, bl: &mut [Box<dyn BlockDev>]) -> Result<()> {
        let dev = bl.get_mut(self.inner).ok_or_else(|| String::from("device gone"))?;
        crate::diskstat::flush(dev.as_mut(), self.inner)
    }
}

/// The view in the block device list; without one: a free place (a closed volume's).
struct Device {
    name: String,
    view: Option<Arc<View>>,
}

impl BlockDev for Device {
    fn name(&self) -> String {
        self.name.clone()
    }
    fn beneath(&self) -> Option<usize> {
        self.view.as_ref().map(|v| v.inner)
    }
    fn sectors(&self) -> u64 {
        self.view.as_ref().map_or(0, |v| v.sectors)
    }
    fn read(&mut self, _lba: u64, _buf: &mut [u8]) -> Result<()> {
        Err(String::from("encrypted volume: read through driver::read_dev"))
    }
    fn laufwerk(&self) -> Option<Arc<View>> {
        self.view.clone()
    }
    fn gone(&self) -> bool {
        self.view.as_ref().is_none_or(|v| v.gone.load(Ordering::Acquire))
    }
}

/// An encrypted partition the kernel noted.
struct Drive {
    /// `<disk>-<first sector>`, the name of its place below `/media`.
    name: String,
    disk: usize,
    first: u64,
    sectors: u64,
    /// The version of LUKS (1 or 2).
    version: u8,
    /// Opened: the view's number in the block device list, and the view.
    open: Option<(usize, Arc<View>)>,
}

static DRIVES: Mutex<Vec<Drive>> = Mutex::new(Vec::new());
/// One volume is opened at a time.
static OPENING: Mutex<()> = Mutex::new(());

fn there(disk: usize) -> bool {
    BLOCK.lock().get(disk).is_some_and(|d| !d.gone())
}

/// The version of LUKS that begins with `head`.
fn version(head: &[u8]) -> Option<u8> {
    match head.strip_prefix(b"LUKS\xba\xbe")? {
        [0, v @ (1 | 2), ..] => Some(*v),
        _ => None,
    }
}

/// The partition from sector `first` on (`sectors`; 0: the whole disk) of `disk` holds no file system the kernel knows:
/// when it is encrypted it is noted, once. The line for the log.
pub fn found(disk: usize, first: u64, sectors: u64) -> Option<String> {
    let (name, whole) = {
        let mut bl = BLOCK.lock();
        let dev = bl.get_mut(disk).filter(|d| d.sector_size() == SECTOR as usize && d.beneath().is_none())?;
        let mut head = [0u8; SECTOR as usize];
        dev.read(first, &mut head).ok()?;
        (alloc::format!("{}-{first}", crate::fs::fs_late::plain(&dev.name())), (version(&head)?, dev.sectors()))
    };
    let (version, end) = whole;
    let sectors = if sectors == 0 { end.checked_sub(first)? } else { sectors };
    crate::heap::kernel(|| {
        let mut all = DRIVES.lock();
        all.retain(|d| d.name != name || d.open.is_some());
        if all.len() >= MAX_DRIVES || all.iter().any(|d| d.name == name) {
            return None;
        }
        let line = alloc::format!("[crypt] {name}: encrypted (LUKS{version}), waits for its passphrase");
        all.push(Drive { name, disk, first, sectors, version, open: None });
        Some(line)
    })
}

/// The partition `name` has another content now (a new file system).
pub fn forget(name: &str) {
    DRIVES.lock().retain(|d| d.name != name || d.open.is_some());
}

/// The partition table of `disk` changed: what is still encrypted there is found anew ([`found`]).
pub fn forget_disk(disk: usize) {
    DRIVES.lock().retain(|d| d.disk != disk || d.open.is_some());
}

/// The encrypted partition `name` that is not open.
pub fn locked(name: &str) -> bool {
    DRIVES.lock().iter().any(|d| d.name == name && d.open.is_none())
}

/// Names of all of them.
pub fn locked_names() -> Vec<String> {
    DRIVES.lock().iter().filter(|d| d.open.is_none()).map(|d| d.name.clone()).collect()
}

/// [`CONTROL`]: one line for each encrypted partition whose disk is there – name, bytes, `luks1`/`luks2`, `zu`/`offen`
/// and whether it is written once it is open (`rw`, `ro`).
pub fn text() -> String {
    let all: Vec<_> = DRIVES.lock().iter().map(|d| (d.name.clone(), d.disk, d.first, d.sectors, d.version, d.open.is_some())).collect();
    all.into_iter().filter(|d| there(d.1)).fold(String::new(), |all, (name, disk, first, sectors, version, open)| {
        let how = if crate::fs::fs_rw::writable(disk, first) { "rw" } else { "ro" };
        all + &alloc::format!("{name} {} luks{version} {} {how}\n", sectors * SECTOR, if open { "offen" } else { "zu" })
    })
}

/// `auf <name> <offset> <block> <key in hex>`: opens the volume and mounts what is in it. `zu <name>`: closes it.
pub fn control(text: &str) -> core::result::Result<(), i64> {
    if crate::cred::current().euid() != VOLUMED_ID {
        return Err(-EACCES);
    }
    let words: Vec<&str> = text.split_ascii_whitespace().collect();
    if let ["zu", name] = words[..] {
        return crate::heap::kernel(|| shut(name));
    }
    let ["auf", name, off, block, hex] = words[..] else { return Err(-EINVAL) };
    let (off, block): (u64, u64) = (off.parse().map_err(|_| -EINVAL)?, block.parse().map_err(|_| -EINVAL)?);
    if off % SECTOR != 0 || !matches!(block, 512 | 4096) || !matches!(hex.len(), 64 | 128) {
        return Err(-EINVAL);
    }
    let mut key = [0u8; 64];
    let len = hex.len() / 2;
    let good = hex.as_bytes().chunks(2).zip(key.iter_mut()).all(|(pair, k)| match (crate::crypt::nibble(pair[0]), crate::crypt::nibble(pair[1])) {
        (Some(a), Some(b)) => {
            *k = a << 4 | b;
            true
        }
        _ => false,
    });
    let xts = Xts::new(&key[..len]).filter(|_| good);
    wipe(&mut key);
    let xts = xts.ok_or(-EINVAL)?;
    // the view, its place in the list and the mounts outlive the caller: kernel memory
    crate::heap::kernel(|| open(name, off / SECTOR, block / SECTOR, xts))
}

/// Whoever opened the volume leaves: everything mounted of it is unmounted as by `umount`, and with the last mount its
/// key is overwritten ([`settle`]). `EBUSY`: one of its files is open, and it stays open.
fn shut(name: &str) -> core::result::Result<(), i64> {
    let index = DRIVES.lock().iter().find(|d| d.name == name).ok_or(-ENOENT)?.open.as_ref().map(|o| o.0);
    for at in index.map(crate::fs::fs_late::places_on).unwrap_or_default() {
        crate::fs::fs_late::unmount(&at)?;
    }
    Ok(())
}

fn open(name: &str, skip: u64, step: u64, xts: Xts) -> core::result::Result<(), i64> {
    let _one = OPENING.try_lock().ok_or(-EBUSY)?;
    let (disk, first, sectors) = {
        let all = DRIVES.lock();
        let d = all.iter().find(|d| d.name == name).ok_or(-ENOENT)?;
        if d.open.is_some() {
            return Err(-EBUSY);
        }
        (d.disk, d.first, d.sectors)
    };
    // (its node is open: the drive is being given a new file system)
    if held(name) || crate::rawpart::platte::held(disk) || !there(disk) {
        return Err(if there(disk) { -EBUSY } else { -ENODEV });
    }
    let sectors = sectors.checked_sub(skip).map(|n| n - n % step).filter(|&n| n > 0).ok_or(-EINVAL)?;
    let write = crate::fs::fs_rw::writable(disk, first);
    let view = Arc::new(View { inner: disk, first: first + skip, sectors, step, write, xts: Mutex::new(Some(xts)), gone: AtomicBool::new(false) });
    let index = take_place(name, &view);
    if crate::fs::fs_late::mount_view(name, index, sectors) == 0 {
        give_back(index, &view);
        crate::kprintln!("[crypt] {name}: opened, but there is no file system in it that is known here");
        return Err(-ENODEV);
    }
    let kept = DRIVES.lock().iter_mut().find(|d| d.name == name).map(|d| d.open = Some((index, Arc::clone(&view)))).is_some();
    if kept {
        return Ok(());
    }
    // pulled out meanwhile
    crate::fs::fs_late::drop_view(index);
    give_back(index, &view);
    Err(-EIO)
}

/// Puts the view into the block device list: into a closed volume's place, else at the end.
fn take_place(name: &str, view: &Arc<View>) -> usize {
    let device: Box<dyn BlockDev> = Box::new(Device { name: alloc::format!("{PLACE}{name}"), view: Some(Arc::clone(view)) });
    let mut bl = BLOCK.lock();
    // (`gone`: closed, or its disk was pulled out and the mounts went with it)
    let free = bl.iter().position(|d| d.name().starts_with(PLACE) && d.gone());
    // what the metadata cache knows of the place belongs to the volume that was there
    crate::ext4::cache_clear();
    match free {
        Some(i) => {
            bl[i] = device;
            i
        }
        None => {
            bl.push(device);
            bl.len() - 1
        }
    }
}

/// What the names of the views in the block device list begin with.
const PLACE: &str = "krypt-";

/// Closes the volume: its key is overwritten and its place in the list is free.
fn give_back(index: usize, view: &View) {
    view.close();
    let mut bl = BLOCK.lock();
    if bl.get(index).and_then(|d| d.laufwerk()).is_some_and(|v| core::ptr::eq(&*v, view)) {
        bl[index] = Box::new(Device { name: String::from(PLACE), view: None });
    }
}

/// After something below `/media` was unmounted: volumes nothing is mounted of any more are closed.
pub fn settle() {
    // (one is being opened: its view has no mount yet)
    let Some(_one) = OPENING.try_lock() else { return };
    let idle: Vec<(usize, Arc<View>)> = {
        let mut all = DRIVES.lock();
        let idle = all.iter_mut().filter(|d| d.open.as_ref().is_some_and(|o| !crate::fs::fs_late::mounted_on(o.0)));
        idle.filter_map(|d| d.open.take()).collect()
    };
    for (index, view) in idle {
        give_back(index, &view);
    }
}

/// The volumes of disks that were pulled out: their keys go at once, their mounts with the disk's
/// (`fs_late::drop_pulled` holds the list `bl`). `false`: the volumes are being looked at elsewhere, ask again.
pub fn mark_pulled(bl: &[Box<dyn BlockDev>]) -> bool {
    let Some(mut all) = DRIVES.try_lock() else { return false };
    let closed = |d: &mut Drive| {
        if let Some((_, view)) = d.open.take() {
            view.gone.store(true, Ordering::Release);
            view.close();
        }
        false
    };
    all.retain_mut(|d| bl.get(d.disk).is_some_and(|b| !b.gone()) || closed(d));
    true
}

/// Power off and restart: every key is overwritten (`crypt::wipe_keys`); a lock held elsewhere is not waited for.
pub fn wipe_keys() {
    let Some(all) = DRIVES.try_lock() else { return };
    for (_, view) in all.iter().filter_map(|d| d.open.as_ref()) {
        if let Some(mut xts) = view.xts.try_lock() {
            xts.take();
        }
    }
}
