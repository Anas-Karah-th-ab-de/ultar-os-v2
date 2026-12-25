//! Devices and drivers for user space: the device list, the driver register, binding control,
//! per-device probe and health results and hot-plug events (what `ultar-devd` needs).
//!
//! Interfaces (Linux layout where Linux has one, see `docs/archiv/integration/kernel-device-interfaces.md`):
//! * `/sys/bus/{pci,usb,platform}/devices`, `/sys/bus/*/drivers` ([`sysfs`]),
//! * `bind`/`unbind` of a PCI driver, `drivers_probe`, device `enable`, driver `ultar_enabled`
//!   (writing needs the right `LOAD_DRIVER`),
//! * uevents on an `AF_NETLINK`/`NETLINK_KOBJECT_UEVENT` socket with `SEQNUM` ([`events`]),
//! * `/sys/kernel/ultar/driver_abi`: the kernel driver ABI number ([`DRIVER_ABI`]).
//!
//! The PCI device table is `driver::DEVICES`; this module changes it only under [`CONTROL`].

pub mod acpi;
pub mod events;
pub mod hotplug;
pub mod platform;
pub mod recover;
pub mod rueckfall;
pub mod sysfs;
mod sysfs_char;
pub mod usb;

use crate::driver::{BlockDev, Driver, NetDev, Result as DrvResult, BLOCK, DEVICES, NET};
use crate::pci::PciDev;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};
use spin::Mutex;

/// Number of the driver interface between this kernel and its built-in drivers (`driver.rs`).
/// It changes whenever a driver package built for the old one could no longer work.
pub const DRIVER_ABI: u32 = 1;

const EPERM: i64 = 1;
const EIO: i64 = 5;
const EBUSY: i64 = 16;
const ENODEV: i64 = 19;
const EINVAL: i64 = 22;
const EOPNOTSUPP: i64 = 95;

/// Class entries a driver created for one device: indices into `NET` and `BLOCK`. After an
/// unbind they stay reserved (a detached placeholder sits there), so the next bind gets the same
/// numbers and nobody else's index moves.
#[derive(Clone, Default, Debug)]
pub struct Slots {
    pub net: Vec<usize>,
    pub block: Vec<usize>,
}

/// One control operation at a time (bind, unbind, enable, hot-plug attach): the class entries a
/// probe creates are told apart by the length of the lists before and after it.
pub static CONTROL: Mutex<()> = Mutex::new(());

/// Drivers turned off through `ultar_enabled`: they bind nothing until turned on again.
static OFF: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

/// The place of a block device whose driver was unbound: every access fails. `pulled`: it was plugged out, what is
/// mounted from it goes ([`BlockDev::gone`]), and nothing takes its place again.
struct DetachedDisk {
    name: String,
    pulled: bool,
}

impl BlockDev for DetachedDisk {
    fn name(&self) -> String {
        self.name.clone()
    }
    fn gone(&self) -> bool {
        self.pulled
    }
    fn sectors(&self) -> u64 {
        0
    }
    fn read(&mut self, _lba: u64, _buf: &mut [u8]) -> DrvResult<()> {
        Err(String::from("device detached"))
    }
}

/// The place of a network interface whose driver was unbound: nothing goes in or out.
struct Detached(String);

impl NetDev for Detached {
    fn name(&self) -> String {
        self.0.clone()
    }
    fn mac(&self) -> [u8; 6] {
        [0; 6]
    }
    fn send(&mut self, _frame: &[u8]) -> DrvResult<()> {
        Err(String::from("device detached"))
    }
    fn recv(&mut self, _buf: &mut [u8]) -> Option<usize> {
        None
    }
    fn link(&self) -> Option<bool> {
        Some(false)
    }
    fn detached(&self) -> bool {
        true
    }
}

/// Run a driver's probe and note which class entries it created.
pub fn probe_with_slots(drv: &dyn Driver, d: &PciDev) -> (DrvResult<()>, Slots) {
    let (n0, b0) = (NET.lock().len(), BLOCK.lock().len());
    // the device's IOMMU domain (own DMA buffers only), and the entry that names it is right
    if !crate::iommu::ready(crate::iommu::DmaDev::of(d)) {
        return (Err(String::from("its IOMMU domain is not confirmed (locked, fail-closed)")), Slots::default());
    }
    crate::iommu::attach(d, drv.name());
    let r = drv.probe(d);
    let (n1, b1) = (NET.lock().len(), BLOCK.lock().len());
    (r, Slots { net: (n0..n1).collect(), block: (b0..b1).collect() })
}

/// Name of a PCI function as in Linux sysfs (`0000:00:03.0`).
pub fn pci_name(d: &PciDev) -> String {
    format!("0000:{:02x}:{:02x}.{}", d.bus, d.dev, d.func)
}

/// Driver by name.
pub fn driver(name: &str) -> Option<&'static dyn Driver> {
    crate::drivers::ALL.iter().copied().find(|d| d.name() == name)
}

/// Whether the driver is turned on.
pub fn driver_on(name: &str) -> bool {
    !OFF.lock().contains(&name)
}

/// Why a device cannot be unbound now; `None`: it can.
pub fn unbind_refusal(drv: &dyn Driver, dev: &PciDev, slots: &Slots) -> Option<&'static str> {
    if let Err(why) = drv.can_remove() {
        return Some(why);
    }
    // file systems and mappings hold a block device by its index; nothing tells them to let go
    slots.block.iter().find_map(|&k| crate::driver::block_holder(k)).or_else(|| drv.in_use(dev).then_some("device in use"))
}

/// State word of a PCI function: `bound`, `unbound`, `failed` or `disabled`.
pub fn state(b: &crate::driver::Bound) -> &'static str {
    match (b.disabled, b.driver, &b.error) {
        (true, _, _) => "disabled",
        (false, Some(_), _) => "bound",
        (false, None, Some(_)) => "failed",
        (false, None, None) => "unbound",
    }
}

/// Index of the PCI function called `name` in `DEVICES`.
fn find(name: &str) -> Option<usize> {
    DEVICES.lock().iter().position(|b| !b.gone && pci_name(&b.dev) == name)
}

/// Put the entries a new probe appended (`fresh`) into the places the device had before
/// (`reserved`), so indices stay stable; returns the device's slots.
fn settle(fresh: Slots, reserved: &Slots) -> Slots {
    Slots { net: settle_in(&mut NET.lock(), &fresh.net, &reserved.net), block: settle_in(&mut BLOCK.lock(), &fresh.block, &reserved.block) }
}

fn settle_in<T>(list: &mut Vec<T>, fresh: &[usize], reserved: &[usize]) -> Vec<usize> {
    let k = fresh.len().min(reserved.len());
    for i in 0..k {
        list.swap(reserved[i], fresh[i]);
    }
    // the placeholders now sit where the fresh entries were: at the end of the list
    if let Some(&first) = fresh.first() {
        list.drain(first..first + k);
    }
    let mut at: Vec<usize> = reserved[..k].to_vec();
    at.extend(fresh.iter().skip(k).map(|i| i - k));
    at
}

/// Bind `driver` to the PCI function `name` (`/sys/bus/pci/drivers/<driver>/bind`).
pub fn bind(drv_name: &str, name: &str) -> Result<(), i64> {
    let _g = CONTROL.lock();
    bind_locked(drv_name, name)
}

fn bind_locked(drv_name: &str, name: &str) -> Result<(), i64> {
    let drv = driver(drv_name).ok_or(-ENODEV)?;
    let i = find(name).ok_or(-ENODEV)?;
    let (dev, reserved) = {
        let devs = DEVICES.lock();
        let b = &devs[i];
        if b.driver.is_some() {
            return Err(-EBUSY);
        }
        if b.disabled || !driver_on(drv_name) {
            return Err(-EPERM);
        }
        // the same DMA lock as at start (fail-closed): a bind through sysfs must not bypass it
        if crate::iommu::dma_blocked(b.dev.bus, b.dev.dev, b.dev.func).is_some() {
            return Err(-EPERM);
        }
        if !drv.matches(&b.dev) {
            return Err(-ENODEV);
        }
        (b.dev.clone(), b.slots.clone())
    };
    // a disk and a network card keep their names as they keep their index
    let disks = |i: &usize| BLOCK.lock().get(*i).map(|b| b.name());
    let cards = |i: &usize| NET.lock().get(*i).map(|b| b.name());
    *crate::driver::OLD_NAMES.lock() = crate::heap::kernel(|| reserved.block.iter().filter_map(disks).collect());
    *crate::driver::OLD_NET.lock() = crate::heap::kernel(|| reserved.net.iter().filter_map(cards).collect());
    let (r, fresh) = crate::heap::kernel(|| probe_with_slots(drv, &dev));
    crate::driver::OLD_NAMES.lock().clear();
    crate::driver::OLD_NET.lock().clear();
    let slots = crate::heap::kernel(|| settle(fresh, &reserved));
    let ok = r.is_ok();
    {
        let mut devs = DEVICES.lock();
        let b = &mut devs[i];
        b.slots = slots;
        b.driver = ok.then_some(drv.name());
        b.tried = (!ok).then_some(drv.name());
        b.error = r.err();
    }
    if ok {
        crate::kprintln!("[devices] {name} -> {drv_name} bound");
        events::pci("bind", i);
        return Ok(());
    }
    crate::kprintln!("[devices] {name} -> {drv_name} probe failed");
    events::pci("change", i);
    Err(-EIO)
}

/// Bind the first matching, turned-on driver (`/sys/bus/pci/drivers_probe`).
pub fn probe_any(name: &str) -> Result<(), i64> {
    let dev = {
        let i = find(name).ok_or(-ENODEV)?;
        DEVICES.lock()[i].dev.clone()
    };
    let drv = crate::drivers::ALL.iter().find(|d| driver_on(d.name()) && d.matches(&dev)).ok_or(-ENODEV)?;
    bind(drv.name(), name)
}

/// Detach the network entries of a device: placeholders take their places (under the list's lock,
/// so no other CPU is inside the driver's code when it is dropped).
fn detach(slots: &Slots) -> Vec<Box<dyn NetDev>> {
    let mut nl = NET.lock();
    let mut gone = Vec::new();
    for &s in &slots.net {
        if let Some(e) = nl.get_mut(s) {
            let name = e.name();
            gone.push(core::mem::replace(e, Box::new(Detached(name))));
        }
    }
    gone
}

/// How a driver loses its device.
#[derive(Clone, Copy, PartialEq, Eq)]
enum How {
    /// Taken off it (sysfs, a restart): its disks may come back to their places.
    Unbound,
    /// The device leaves for good and still answers.
    Leaves,
    /// The device is gone: it confirms nothing any more, and reaches no memory either.
    Gone,
}

/// The same for the block devices of a device ([`crate::driver::block_holder`] said that nothing holds them).
fn detach_disks(slots: &Slots, pulled: bool) -> Vec<Box<dyn BlockDev>> {
    let mut bl = BLOCK.lock();
    let mut gone: Vec<Box<dyn BlockDev>> = Vec::new();
    for &s in &slots.block {
        if let Some(e) = bl.get_mut(s) {
            let name = e.name();
            if pulled {
                hotplug::outside_left(&name);
            }
            gone.push(core::mem::replace(e, Box::new(DetachedDisk { name, pulled })));
        }
    }
    drop(bl);
    if pulled && !gone.is_empty() {
        crate::driver::LEFT.fetch_add(gone.len(), Ordering::AcqRel);
    }
    gone
}

/// Unbind the driver of the PCI function `name`. The device is quiesced by its driver (DMA
/// stopped, device reset), then bus mastering and decoding are turned off. A driver without a
/// teardown path is not touched: `EOPNOTSUPP`; a disk that something holds or a device a program uses: `EBUSY`.
pub fn unbind(name: &str) -> Result<(), i64> {
    let _g = CONTROL.lock();
    unbind_locked(name)
}

fn unbind_locked(name: &str) -> Result<(), i64> {
    let i = find(name).ok_or(-ENODEV)?;
    let (dev, drv, slots) = {
        let devs = DEVICES.lock();
        let b = &devs[i];
        (b.dev.clone(), b.driver.and_then(driver).ok_or(-ENODEV)?, b.slots.clone())
    };
    // (without the list's lock: the look at the disks takes the locks of the file systems)
    match unbind_refusal(drv, &dev, &slots) {
        Some(why) if why.starts_with("block") || why.starts_with("device") => return Err(-EBUSY),
        Some(_) => return Err(-EOPNOTSUPP),
        None => {}
    }
    take_off(name, i, (&dev, drv, &slots), How::Unbound)
}

/// Takes `drv` off device `i` (`name`), whose class entries are `slots`, whatever uses it.
fn take_off(name: &str, i: usize, (dev, drv, slots): (&PciDev, &'static dyn Driver, &Slots), how: How) -> Result<(), i64> {
    let gone = crate::heap::kernel(|| (detach(slots), detach_disks(slots, how != How::Unbound)));
    let r = match drv.remove(dev) {
        Err(e) if how != How::Gone && !crate::svcdev::pci::by_force(dev) => Err(e),
        _ => Ok(()),
    };
    // no more DMA, no more register decoding, whatever state the device is in
    let cmd = dev.r32(0x04);
    dev.w32(0x04, cmd & !0x7);
    crate::irqwait::unbind(dev);
    if r.is_ok() {
        drop(gone);
    } else {
        // the device did not confirm that it stopped: its buffers are not given to anybody else
        core::mem::forget(gone);
    }
    {
        let mut devs = DEVICES.lock();
        let b = &mut devs[i];
        b.driver = None;
        b.tried = r.is_err().then_some(drv.name());
        b.error = r.as_ref().err().map(|e| format!("teardown: {e}"));
    }
    crate::kprintln!("[devices] {name}: {} unbound", drv.name());
    events::pci("unbind", i);
    r.map_err(|_| -EIO)
}

/// Turn a PCI function off (unbinding its driver) or on again (`/sys/bus/pci/devices/<d>/enable`).
pub fn set_device_enabled(name: &str, on: bool) -> Result<(), i64> {
    let _g = CONTROL.lock();
    let i = find(name).ok_or(-ENODEV)?;
    if !on {
        let (bound, dev) = {
            let devs = DEVICES.lock();
            (devs[i].driver.is_some(), devs[i].dev.clone())
        };
        if bound {
            unbind_locked(name)?;
        }
        let cmd = dev.r32(0x04);
        dev.w32(0x04, cmd & !0x7);
    }
    DEVICES.lock()[i].disabled = !on;
    events::pci("change", i);
    Ok(())
}

/// Turn a driver off (unbinding it from every device first; nothing changes if one of them
/// cannot be unbound) or on (`/sys/bus/pci/drivers/<d>/ultar_enabled`).
pub fn set_driver_enabled(drv_name: &str, on: bool) -> Result<(), i64> {
    let drv = driver(drv_name).ok_or(-ENODEV)?;
    let _g = CONTROL.lock();
    if on {
        OFF.lock().retain(|n| *n != drv_name);
        return Ok(());
    }
    let mine: Vec<(String, PciDev, Slots)> =
        DEVICES.lock().iter().filter(|b| b.driver == Some(drv.name())).map(|b| (pci_name(&b.dev), b.dev.clone(), b.slots.clone())).collect();
    if mine.iter().any(|(_, dev, slots)| unbind_refusal(drv, dev, slots).is_some()) {
        return Err(-EOPNOTSUPP);
    }
    for (name, _, _) in mine {
        unbind_locked(&name)?;
    }
    let mut off = OFF.lock();
    if !off.contains(&drv.name()) {
        off.push(drv.name());
    }
    Ok(())
}

/// Parse a `0`/`1` control value.
pub fn flag(text: &str) -> Result<bool, i64> {
    match text {
        "1" => Ok(true),
        "0" => Ok(false),
        _ => Err(-EINVAL),
    }
}

/// Probe and health result of the PCI function at `DEVICES[i]`, as `key=value` lines:
/// `probe` (ok, failed, none), `error`, `link` per network interface, `media` per block device
/// (sector 0 read now), `bus_master`.
pub fn health(i: usize) -> Option<String> {
    let (probe, err, slots, cmd) = {
        let devs = DEVICES.lock();
        let b = devs.get(i)?;
        let probe = match (b.driver, &b.error) {
            (Some(_), _) => "ok",
            (None, Some(_)) => "failed",
            (None, None) => "none",
        };
        (probe, b.error.clone(), if b.driver.is_some() { b.slots.clone() } else { Slots::default() }, b.dev.r32(0x04))
    };
    let mut s = format!("probe={probe}\n");
    if let Some(e) = err {
        s += &format!("error={}\n", e.replace('\n', " "));
    }
    for n in &slots.net {
        let link = NET.lock().get(*n).and_then(|d| d.link());
        s += &format!("link={}\n", match link {
            Some(true) => "up",
            Some(false) => "down",
            None => "unknown",
        });
    }
    for k in &slots.block {
        s += &format!("media={}\n", media(*k));
    }
    s += &format!("bus_master={}\n", if cmd & 0x4 != 0 { "on" } else { "off" });
    Some(s)
}

/// Read the first sector of block device `k`.
fn media(k: usize) -> &'static str {
    let mut bl = BLOCK.lock();
    let Some(d) = bl.get_mut(k) else { return "missing" };
    let mut buf = alloc::vec![0u8; d.sector_size()];
    match d.read(0, &mut buf) {
        Ok(()) => "ok",
        Err(_) => "failed",
    }
}

/// When somebody last began the looks that may wait ([`look`], ms since the start).
static LOOKED: AtomicU64 = AtomicU64::new(0);
/// A core that has nothing to do begins them at most this often (ms; each of them has its own, longer rhythm) …
const LOOK_MS: u64 = 10;
/// … core 0, which has the keyboard and the network to look after, only when no other one did for this long …
const FIRST_MS: u64 = 300;
/// … and a program or the tick of core 0 does them only when no core had nothing to do for this long.
const OVERDUE_MS: u64 = 1_000;

/// Called often from the kernel's polling paths: a program that looks at its sockets, core 0's tick and its loop.
/// Not on a thread that drives a disk: the timer runs this on whatever thread it met on core 0, and some of
/// these looks read a disk - the driver would wait for itself, and every request behind that one with it
/// (OFFEN-PLAN 7.28). The next look is another thread's.
pub fn poll() {
    if crate::svcdev::pci::block::on_driver() {
        return;
    }
    crate::testfehler::poll();
    crate::drivers::virtio_gpu::poll();
    // USB4 hot plug (docks, monitors), at most every 20 ms
    crate::drivers::usb4::poll();
    if !crate::proc::between::runs() || crate::arch::uptime_ms() >= LOOKED.load(Ordering::Relaxed) + OVERDUE_MS {
        look();
    }
}

/// From a core that has nothing to do (`proc::idle`): it does the looks that may wait. A USB device that does not answer
/// takes seconds, so does the first look at a slow stick; until 25.12.2026 that time was a program's that happened to
/// look at a socket, or the tick's of core 0 (OFFEN-PLAN 4.23).
pub fn idle() {
    let (now, last) = (crate::arch::uptime_ms(), LOOKED.load(Ordering::Relaxed));
    let alone = crate::apic::ONLINE.load(Ordering::Relaxed) == 1;
    let rhythm = if crate::percpu::id() == 0 && !alone { FIRST_MS } else { LOOK_MS };
    if now < last + rhythm || !crate::proc::between::runs() {
        return;
    }
    // (two cores at once: one of them)
    if LOOKED.compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed).is_ok() {
        look();
    }
}

/// Devices that came or left, those that gave up, new disks: some of these looks wait for a disk or for a device.
fn look() {
    LOOKED.store(crate::arch::uptime_ms(), Ordering::Relaxed);
    usb::poll();
    recover::poll();
    rueckfall::poll();
    // hot-plug slots and errors of PCI Express
    crate::pcie::poll();
    // file systems of a disk a driver process announced since (a USB stick behind ultar-usbtreiber)
    crate::fs::late_poll();
    // journals of file systems nothing changed on for a moment
    crate::fs::journal_poll();
    // the word for USB4 on the start partition, during the first minute
    crate::drivers::usb4::optin();
    // monitors plugged into the Intel display, their brightness and sound
    crate::drivers::intel_display::second::hotplug_poll();
    crate::drivers::intel_display::helligkeit::poll();
    crate::drivers::intel_display::ton::poll();
}
