//! Treiberschnittstelle des Ultar-Kerns. Jeder Treiber (handgeschrieben oder von der Treiber-Werkstatt erzeugt)
//! meldet sich mit `Driver` an und stellt seine Geräte über die Klassen-Schnittstellen (Block, Netz …) bereit.
//! Der Kern kennt keine Linux-Treiber: alles hier ist eigener Rust-Code.

use crate::pci::PciDev;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use spin::Mutex;

pub type Result<T> = core::result::Result<T, String>;

pub trait Driver: Sync {
    /// kurzer Name, z. B. "virtio-blk"
    fn name(&self) -> &'static str;
    /// Herkunft: "hand" (geschrieben) oder "werkstatt" (erzeugt)
    fn origin(&self) -> &'static str {
        "hand"
    }
    fn matches(&self, d: &PciDev) -> bool;
    /// Gerät einrichten und in die passende Klasse eintragen
    fn probe(&self, d: &PciDev) -> Result<()>;
    /// Whether this driver has a teardown path (`remove`); `Err` names why not. A driver without
    /// one is never unbound: the device stays as it is (see `devices/`).
    fn can_remove(&self) -> core::result::Result<(), &'static str> {
        Err("no teardown path in this driver")
    }
    /// Whether a program uses the device right now (an open sound card): it is not unbound then.
    fn in_use(&self, _d: &PciDev) -> bool {
        false
    }
    /// Whether the bound device reports that it gave up and works again only after a reset: the kernel then takes
    /// the driver off it and binds it anew (`devices::recover`). Called about once a second, so it must not wait.
    fn failed(&self, _d: &PciDev) -> bool {
        false
    }
    /// Quiesce the device after its class entries were detached: stop DMA and every activity of
    /// the hardware (reset it). The device layer then turns off bus mastering and decoding. A device that was
    /// pulled out reads all ones: that confirms as well (it reaches no memory), without waiting for the time limit.
    fn remove(&self, _d: &PciDev) -> Result<()> {
        Err(String::from("no teardown path in this driver"))
    }
}

pub trait BlockDev: Send {
    fn name(&self) -> String;
    /// The block device beneath this one (an encrypted, joined or checked view of it), by its number.
    fn beneath(&self) -> Option<usize> {
        self.mapping().map(|m| m.disk()).or_else(|| self.runs().map(|r| r.disk())).or_else(|| self.verity().map(|v| v.disk()))
    }
    fn sectors(&self) -> u64;
    fn sector_size(&self) -> usize {
        512
    }
    /// `buf.len()` muss ein Vielfaches der Sektorgröße sein
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> Result<()>;
    /// Schreiben (Länge Vielfaches der Sektorgröße); Standard: nur lesbar
    fn write(&mut self, _lba: u64, _buf: &[u8]) -> Result<()> {
        Err("Datenträger nur lesbar".into())
    }
    /// Writes several runs of whole sectors (each with its first sector counted from `base`, none over another) in
    /// any order: a device that works on several commands at once gets them together.
    fn write_many(&mut self, base: u64, parts: &[(u64, &[u8])]) -> Result<()> {
        parts.iter().try_for_each(|(at, data)| self.write(base + at, data))
    }
    /// Makes every completed write durable (the device's write cache is emptied). A driver
    /// that cannot guarantee that keeps this default, and `fsync` on its raw nodes fails.
    fn flush(&mut self) -> Result<()> {
        Err("no cache flush".into())
    }
    /// Most sectors one [`discard`](BlockDev::discard) names; 0: the device has no such command. May ask the device.
    fn discards(&mut self) -> u64 {
        0
    }
    /// Tells the device that the `count` sectors from `lba` on hold nothing any more (a stick: UNMAP, a card:
    /// erase): it may use them as it likes, and what is read there afterwards is anything. A hint - who needs the
    /// old content gone writes over it as well.
    fn discard(&mut self, _lba: u64, _count: u64) -> Result<()> {
        Err("no discard".into())
    }
    /// An encrypted view of a partition of another device (`crypt.rs`): its sectors are read
    /// and written only through [`read_dev`], [`write_dev`] and [`flush_dev`].
    fn mapping(&self) -> Option<alloc::sync::Arc<crate::crypt::Mapping>> {
        None
    }
    /// A logical volume that lies in several runs on another device (`lvm.rs`): its sectors
    /// are read only through [`read_dev`]; it is never written.
    fn runs(&self) -> Option<alloc::sync::Arc<crate::lvm::Runs>> {
        None
    }
    /// The checked view of a system partition (`verity.rs`): its sectors are read only through
    /// [`read_dev`], each 4 KiB block checked against the hash tree; it is never written.
    fn verity(&self) -> Option<alloc::sync::Arc<crate::verity::Mapping>> {
        None
    }
    /// The decrypted view of an encrypted drive (`crypt_laufwerk.rs`): its sectors are read and written only
    /// through [`read_dev`], [`write_dev`] and [`flush_dev`].
    fn laufwerk(&self) -> Option<alloc::sync::Arc<crate::crypt_laufwerk::View>> {
        None
    }
    /// A disk that is [`gone`](BlockDev::gone) gives its buffers back (its place in the list stays).
    fn release(&mut self) {}
    /// Whether the device was pulled out for good (a USB stick): the file systems on it go
    /// (`fs_late.rs`). It answers nothing any more; its place in the list stays.
    fn gone(&self) -> bool {
        false
    }
    /// Answers one of the few maintenance commands of `rawpart/platte.rs` – what the drive says about itself, erasing
    /// itself – into `data` (4096 bytes); the bytes put there. `None`: this kind of drive or driver has none.
    fn pflege(&mut self, _what: crate::rawpart::platte::Pflege, _data: &mut [u8]) -> Option<Result<usize>> {
        None
    }
    /// Serial number of a disk built into this machine, as it reported it at its start (NVMe
    /// Identify Controller, ATA IDENTIFY), for `/proc/ultar/ident`. `None` on purpose for USB and
    /// SD, which move from one machine to another, and for virtio-blk, whose number the host makes
    /// up: none of them says which machine this is.
    fn serial(&self) -> Option<String> {
        None
    }
}

/// Why block device `disk` cannot leave now: a file system of it is mounted, another block device lies on it, or its
/// partitions are the running system's; `None`: nothing holds it.
pub fn block_holder(disk: usize) -> Option<&'static str> {
    if crate::rawpart::boot_disk() == Some(disk) || crate::rawpart::offered(disk) {
        return Some("block device of the running system");
    }
    if crate::fs::mounted(disk) {
        return Some("block device with a mounted file system");
    }
    BLOCK.lock().iter().any(|b| b.beneath() == Some(disk)).then_some("block device beneath another one")
}

/// Reads sectors of device `disk` (a mapped device decrypts from the device beneath).
pub fn read_dev(bl: &mut [Box<dyn BlockDev>], disk: usize, lba: u64, buf: &mut [u8]) -> Result<()> {
    let dev = bl.get_mut(disk).ok_or_else(|| String::from("no such device"))?;
    if let Some(runs) = dev.runs() {
        return runs.read(bl, lba, buf);
    }
    if let Some(v) = dev.verity() {
        return v.read(bl, lba, buf);
    }
    if let Some(v) = dev.laufwerk() {
        return v.read(bl, lba, buf);
    }
    match dev.mapping() {
        None => crate::diskstat::read(dev.as_mut(), disk, lba, buf),
        Some(m) => m.read(bl, lba, buf),
    }
}

/// [`read_dev`] of sectors that were written with [`write_new`] and that nobody may have waited for: `Ok(false)` when
/// the checksums of an encrypted partition do not match there – the power went while they were written. That is no
/// damage, and it is not told as one.
pub fn read_torn(bl: &mut [Box<dyn BlockDev>], disk: usize, lba: u64, buf: &mut [u8]) -> Result<bool> {
    let dev = bl.get_mut(disk).ok_or_else(|| String::from("no such device"))?;
    match dev.mapping() {
        Some(m) => m.read_torn(bl, lba, buf),
        None => read_dev(bl, disk, lba, buf).map(|()| true),
    }
}

/// Writes sectors of device `disk` (a mapped device encrypts to the device beneath).
pub fn write_dev(bl: &mut [Box<dyn BlockDev>], disk: usize, lba: u64, data: &[u8]) -> Result<()> {
    write_as(bl, disk, lba, data, false)
}

/// [`write_dev`] for sectors that nothing on the disk names, and nothing will before the next [`flush_dev`]: after a
/// power cut until then each of them may be unreadable, so the checksums of an encrypted partition need no flush
/// of their own for them (`ultar_integritaet::Integritaet::schreiben_neu`). Whoever looks there all the same uses
/// [`read_torn`].
pub fn write_new(bl: &mut [Box<dyn BlockDev>], disk: usize, lba: u64, data: &[u8]) -> Result<()> {
    write_as(bl, disk, lba, data, true)
}

/// [`write_dev`] or [`write_new`].
pub type Way = fn(&mut [Box<dyn BlockDev>], usize, u64, &[u8]) -> Result<()>;

fn write_as(bl: &mut [Box<dyn BlockDev>], disk: usize, lba: u64, data: &[u8], new: bool) -> Result<()> {
    let dev = bl.get_mut(disk).ok_or_else(|| String::from("no such device"))?;
    // the ext4 metadata cache drops what this write changes (before it, under this lock: a
    // reader cannot put the old content back in between, `ext4::CACHE`)
    crate::ext4::disk_written(disk, lba, data.len(), dev.sector_size());
    if let Some(v) = dev.laufwerk() {
        return v.write(bl, lba, data);
    }
    match dev.mapping() {
        None => crate::diskstat::write(dev.as_mut(), disk, lba, data),
        Some(m) => m.write(bl, lba, data, new),
    }
}

/// Flushes device `disk` (a mapped device flushes the device beneath).
pub fn flush_dev(bl: &mut [Box<dyn BlockDev>], disk: usize) -> Result<()> {
    let dev = bl.get_mut(disk).ok_or_else(|| String::from("no such device"))?;
    if let Some(v) = dev.laufwerk() {
        return v.flush(bl);
    }
    match dev.mapping() {
        None => crate::diskstat::flush(dev.as_mut(), disk),
        Some(m) => m.flush(bl),
    }
}

pub trait NetDev: Send {
    fn name(&self) -> String;
    fn mac(&self) -> [u8; 6];
    fn send(&mut self, frame: &[u8]) -> Result<()>;
    fn recv(&mut self, buf: &mut [u8]) -> Option<usize>;
    /// Link state as the hardware reports it; `None`: the driver cannot tell.
    fn link(&self) -> Option<bool> {
        None
    }
    /// Link speed in Mbit/s while the link is up; `None`: the driver cannot tell.
    fn speed_mbit(&self) -> Option<u32> {
        None
    }
    /// The speed the automatic route metric goes by; a driver whose link rate says more than it
    /// carries (Wi-Fi without aggregation) answers less than [`NetDev::speed_mbit`].
    fn metric_mbit(&self) -> Option<u32> {
        self.speed_mbit()
    }
    /// A Wi-Fi interface: the connection as `/sys/class/net/<if>/ultar_wifi` shows it
    /// (`standard=`, `width=`, `channel=`, `rate=`; empty while not connected). `None`: not Wi-Fi.
    fn wifi_text(&self) -> Option<String> {
        None
    }
    /// Name of the driver behind the interface (`/sys/class/net/<if>/ultar_driver`).
    fn driver(&self) -> &'static str {
        "-"
    }
    /// A placeholder of an unbound device: not listed as an interface.
    fn detached(&self) -> bool {
        false
    }
    /// A place whose card was pulled out ([`NetGone`]): the card's hardware address, and when it left (`uptime_ms`).
    fn left(&self) -> Option<([u8; 6], u64)> {
        None
    }
    /// The send ring is full right now: a frame handed over would be refused. The network layer
    /// keeps its packets for the next round (`socket::flush`) instead of losing them. A driver
    /// that waits for a free slot itself answers `false`.
    fn tx_full(&self) -> bool {
        false
    }
    /// An interface without an Ethernet behind it (a tunnel, svcdev/tun.rs): no neighbours, no DHCP, no
    /// IPv6 autoconfiguration.
    fn tunnel(&self) -> bool {
        false
    }
    /// The interface got its address (a tunnel has a link from then on).
    fn set_up(&mut self) {}
    /// Whether the card stopped working and needs a reset: it finishes no frame any more although its link is up
    /// (`ultar_ringe::wache`), or it does not answer. The kernel then takes its driver off and binds it anew
    /// (`devices/recover.rs`). Called about once a second at `now` (ms); it must not wait.
    fn stuck(&mut self, _now: u64) -> bool {
        false
    }
}

/// The disks. Whoever writes a long time gives way between two pieces ([`crate::fs::Turns::give_way`]).
pub static BLOCK: crate::fs::Turns<Vec<Box<dyn BlockDev>>> = crate::fs::Turns::new(Vec::new());
/// How many disks were pulled out since the start ([`BlockDev::gone`]).
pub static LEFT: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
/// Names the disks of a device had before it was unbound, in the order of their probe (`devices::bind` sets them).
pub static OLD_NAMES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The name of a disk its driver is about to register: the one it had before its device was unbound, that of a disk from
/// outside when its device was just plugged in, else `new`.
pub fn disk_name(new: String) -> String {
    let mut old = OLD_NAMES.lock();
    if old.is_empty() { crate::devices::hotplug::outside_name().unwrap_or(new) } else { old.remove(0) }
}
pub static NET: Mutex<Vec<Box<dyn NetDev>>> = Mutex::new(Vec::new());
/// Names the network cards of a device had before it was unbound or plugged out (as [`OLD_NAMES`]).
pub static OLD_NET: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The name of a network card its driver is about to add to `list`: the one it had before – its address and its
/// settings hang on it –, else the next `eth` number nobody has.
pub fn net_name(list: &[Box<dyn NetDev>]) -> String {
    let mut old = OLD_NET.lock();
    if !old.is_empty() {
        return old.remove(0);
    }
    let name = |n: usize| alloc::format!("eth{n}");
    (list.len()..).map(name).find(|n| list.iter().all(|d| d.name() != *n)).unwrap_or_default()
}

/// Platzhalter einer Netzkarte, deren Gerät abgezogen wurde: nichts geht mehr rein oder raus. Er
/// hält den Listenplatz (und damit den Index der aktiven Karte und des DHCP-Zustands) stabil.
pub struct NetGone {
    name: String,
    mac: [u8; 6],
    since: u64,
}

impl NetDev for NetGone {
    fn name(&self) -> String {
        self.name.clone()
    }
    fn mac(&self) -> [u8; 6] {
        [0; 6]
    }
    fn left(&self) -> Option<([u8; 6], u64)> {
        Some((self.mac, self.since))
    }
    fn send(&mut self, _frame: &[u8]) -> Result<()> {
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

/// The network interface `name` lost its device: a placeholder takes its place under the list's
/// lock (so no other CPU is inside the driver's code when it is dropped); the old entry is returned
/// for the caller to drop. Call it only from a device-removal path, not from inside `NetDev`.
pub fn remove_net(name: &str) -> Option<Box<dyn NetDev>> {
    let mut nl = NET.lock();
    let i = nl.iter().position(|d| d.name() == name)?;
    let gone = NetGone { name: String::from(name), mac: nl[i].mac(), since: crate::arch::uptime_ms() };
    Some(core::mem::replace(&mut nl[i], Box::new(gone)))
}

/// Adds an interface in the place one of the same name left (its number stays), else at the end; its number.
pub fn add_net(dev: Box<dyn NetDev>) -> usize {
    let mut nl = NET.lock();
    let n = match nl.iter().position(|d| d.detached() && d.name() == dev.name()) {
        Some(i) => {
            nl[i] = dev;
            i
        }
        None => {
            nl.push(dev);
            nl.len() - 1
        }
    };
    drop(nl);
    crate::firewall::karten_neu(); // the rules that name it hold before it has an address
    n
}

/// The place of a USB card with the address `mac`: the one this card had, so its name, its fixed address and its rules
/// hold again; else (`None`) a new one as long as every card is counted; else that of the card that left longest ago.
fn usb_place(list: &[Box<dyn NetDev>], mac: [u8; 6]) -> Option<(usize, String)> {
    let left = |(n, d): (usize, &Box<dyn NetDev>)| d.left().map(|(mac, since)| (n, d.name(), mac, since));
    let free = || list.iter().enumerate().filter_map(left).filter(|f| f.1.starts_with("usb"));
    let oldest = || free().min_by_key(|f| f.3).filter(|_| list.len() >= crate::net::COUNTED);
    free().find(|f| f.2 == mac).or_else(oldest).map(|f| (f.0, f.1))
}

/// Adds a USB network card, which `make` builds from its name; the name. Until 26.12.2026 each plugging took a new place
/// for good: a fixed address or a rule for `usb0` did not hold for `usb1`, and from the ninth card on nothing was counted.
pub fn add_usb(mac: [u8; 6], make: impl FnOnce(&str) -> Box<dyn NetDev>) -> String {
    // (one device is set up at a time, `devices::CONTROL`: the place stays free until its card is in it)
    let place = usb_place(&NET.lock(), mac);
    if let Some((n, _)) = &place {
        crate::net::forget(*n);
    }
    let mut nl = NET.lock();
    let (n, name) = place.unwrap_or_else(|| (nl.len(), alloc::format!("usb{}", nl.len())));
    let dev = make(&name);
    match nl.get_mut(n) {
        Some(at) => *at = dev,
        None => nl.push(dev),
    }
    drop(nl);
    crate::firewall::karten_neu(); // the rules that name it hold before it has an address
    name
}

/// Ergebnis der Treibersuche je Gerät (für Anzeige und Werkstatt)
pub struct Bound {
    pub dev: PciDev,
    pub driver: Option<&'static str>,
    pub error: Option<String>,
    /// The driver whose probe gave `error`.
    pub tried: Option<&'static str>,
    /// Turned off through `/sys/bus/pci/devices/<d>/enable`: no driver may bind it.
    pub disabled: bool,
    /// Class entries the bound driver created (indices into `NET` / `BLOCK`), see `devices/`.
    pub slots: crate::devices::Slots,
    /// It was plugged out: its place in the list stays (whoever holds an index may use it), it is shown to nobody.
    pub gone: bool,
}

impl Bound {
    /// `dev` as the scan or a hot-plug slot found it: no driver yet.
    fn new(dev: PciDev) -> Bound {
        Bound { dev, driver: None, error: None, tried: None, disabled: false, slots: crate::devices::Slots::default(), gone: false }
    }

    /// `dev` without a driver, because `why`.
    pub fn refused(dev: PciDev, why: &str) -> Bound {
        crate::kprintln!("[treiber] {} GESPERRT: {why}", dev.id());
        Bound { error: Some(String::from(why)), ..Bound::new(dev) }
    }
}

pub static DEVICES: Mutex<Vec<Bound>> = Mutex::new(Vec::new());

/// Start of a probe's `Err` that means "recognised, started later" (after the file systems are
/// mounted), not a failure.
pub const DEFERRED: &str = "deferred: ";

/// The kernel's own driver for `b`, if it has one: probe and note the outcome.
fn bind_kernel(b: &mut Bound) {
    let d = b.dev.clone();
    if let Some(drv) = crate::drivers::ALL.iter().find(|x| x.matches(&d)) {
        let (r, slots) = crate::devices::probe_with_slots(*drv, &d);
        crate::kernspeed::mark(drv.name());
        b.slots = slots;
        match r {
            Ok(()) => {
                crate::kprintln!("[treiber] {} -> {} ({}) ok", d.id(), drv.name(), drv.origin());
                b.driver = Some(drv.name());
            }
            // recognised, started later (its firmware lies on a file system mounted after the
            // probe): not an error (OFFEN-PLAN 4.3g); the driver marks itself bound once it runs
            Err(e) if e.starts_with(DEFERRED) => {
                crate::kprintln!("[treiber] {} -> {} wartet: {}", d.id(), drv.name(), &e[DEFERRED.len()..]);
                b.error = Some(e);
                b.tried = Some(drv.name());
            }
            Err(e) => {
                crate::kprintln!("[treiber] {} -> {} FEHLER: {e}", d.id(), drv.name());
                b.error = Some(e);
                b.tried = Some(drv.name());
            }
        }
    }
}

/// A device that was held back for a driver process (`drivers::user_mode`) gets the kernel's
/// driver after all - its process did not come up (`proc/carried.rs`). `addr`:
/// `bus << 8 | device << 3 | function`. Returns the driver's name.
pub fn bind_late(addr: u16) -> Option<&'static str> {
    let at = |d: &PciDev| (d.bus as u16) << 8 | (d.dev as u16) << 3 | d.func as u16;
    let dev = DEVICES.lock().iter().find(|b| at(&b.dev) == addr && b.driver == Some(crate::drivers::USER_MODE_NAME))?.dev.clone();
    let mut b = Bound::new(dev);
    // (the probe runs without the list's lock: drivers look into it)
    bind_kernel(&mut b);
    let name = b.driver;
    let mut list = DEVICES.lock();
    if let Some(i) = list.iter().position(|x| at(&x.dev) == addr) {
        list[i] = b;
    }
    name
}

/// Gives `d` its driver: the kernel's, or none where a process drives it or nobody may.
pub fn bind_one(d: PciDev) -> Bound {
    let mut b = Bound::new(d.clone());
    // fail-closed: with VT-d present, a device whose unit does not translate gets no driver
    if let Some(why) = crate::iommu::dma_blocked(d.bus, d.dev, d.func) {
        if crate::drivers::ALL.iter().any(|x| x.matches(&d)) {
            crate::kprintln!("[treiber] {} GESPERRT: {why}", d.id());
        }
        crate::iommu::quiet_locked(&d);
        b.error = Some(String::from(why));
        return b;
    }
    // its driver runs as a process: no kernel driver, bus mastering off until that process binds it
    if crate::drivers::user_mode(&d) {
        let cmd = d.r32(0x04) & 0xffff;
        d.w32(0x04, cmd & !(1 << 2));
        crate::kprintln!("[treiber] {} -> {} (treiberprozess, /dev/ultar/pci)", d.id(), crate::drivers::USER_MODE_NAME);
        b.driver = Some(crate::drivers::USER_MODE_NAME);
        return b;
    }
    bind_kernel(&mut b);
    b
}

pub fn bind_all(devs: Vec<PciDev>) {
    let out = devs.into_iter().map(bind_one).collect();
    *DEVICES.lock() = out;
}
