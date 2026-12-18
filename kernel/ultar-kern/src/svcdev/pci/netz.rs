//! Frame bridge of a device handle: the network card's driver runs as a process, the network
//! stack stays in the kernel. The process announces the interface (`UPCI_NET_ATTACH`), hands
//! over the frames its device received (`UPCI_NET_RX`) and fetches the ones the stack wants sent
//! (`UPCI_NET_TX`); bit 63 of the handle's `read` mask says that frames wait to be sent.
//!
//! What the process hands over is treated like frames from the wire: only the length is checked
//! here, everything else is the stack's own parsing. The interface outlives its process – it
//! shows "no link" while nobody drives it and takes the next process of the same device, so the
//! interface numbers the rest of the kernel holds never move.

use super::super::{EAGAIN, EFAULT, EINVAL, ENODEV};
use super::{key, Bound, EACCES, PENDING};
use crate::driver::{NetDev, NET};
use crate::proc;
use crate::syscall::with;
use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use spin::Mutex;

/// Announce the interface; argument: user address of the 6 bytes of its MAC. Returns the
/// interface number.
pub const UPCI_NET_ATTACH: u64 = 0x5550_4308;
/// Fetch one frame to send; argument `buffer | capacity << 48`. Returns its length, `-EAGAIN`
/// while none waits.
pub const UPCI_NET_TX: u64 = 0x5550_4309;
/// Hand over one received frame; argument `buffer | length << 48`, bit 63 set while more frames
/// of the same batch follow (the stack looks at them after the last one).
pub const UPCI_NET_RX: u64 = 0x5550_430a;
/// Link state; argument bit 0 = up, bits 8..40 = speed in Mbit/s (0: unknown).
pub const UPCI_NET_LINK: u64 = 0x5550_430b;
/// Bit of the `read` mask: frames wait in the send queue.
pub const NET_BIT: u64 = 1 << 63;

/// Frames either queue holds at most; more are dropped like on a full ring. 1024: a Wi-Fi card
/// hands over a whole aggregate (A-MPDU, up to 64 frames per TID) per round of its process; with 256 the
/// WLAN process lost 123 frames of 211 000 at full load on G1 (18.12.2026). At most 2 MiB per queue.
const QUEUE: usize = 1024;
/// Smallest and largest frame taken from a process (Ethernet header .. the stack's buffer).
const MIN_FRAME: usize = 14;
const MAX_FRAME: usize = 2048;


/// State shared by the interface (network stack) and the handle (driver process).
struct Shared {
    /// `bus << 8 | device << 3 | function` of the card.
    addr: u16,
    nic: usize,
    name: String,
    mac: AtomicU64,
    /// Slot of the handle that drives the interface, plus one; 0: nobody.
    holder: AtomicUsize,
    up: AtomicBool,
    speed: AtomicU32,
    tx: Mutex<VecDeque<Vec<u8>>>,
    rx: Mutex<VecDeque<Vec<u8>>>,
    dropped: AtomicU64,
}

static BRIDGES: Mutex<Vec<Arc<Shared>>> = Mutex::new(Vec::new());

struct Bruecke(Arc<Shared>);

impl Bruecke {
    /// The Wi-Fi card of the WLAN bridge (`wlan.rs`).
    fn wifi(&self) -> bool {
        self.0.name.starts_with("wlan")
    }
}

impl NetDev for Bruecke {
    fn name(&self) -> String {
        self.0.name.clone()
    }
    fn mac(&self) -> [u8; 6] {
        let m = self.0.mac.load(Ordering::Relaxed).to_le_bytes();
        [m[0], m[1], m[2], m[3], m[4], m[5]]
    }
    fn link(&self) -> Option<bool> {
        Some(self.0.holder.load(Ordering::Acquire) != 0 && self.0.up.load(Ordering::Relaxed))
    }
    fn speed_mbit(&self) -> Option<u32> {
        let s = self.0.speed.load(Ordering::Relaxed);
        (s != 0 && self.link() == Some(true)).then_some(s)
    }
    fn driver(&self) -> &'static str {
        if self.wifi() {
            "wlantreiber"
        } else {
            "treiberprozess"
        }
    }
    /// As the kernel's Wi-Fi interface (`iwl_net.rs`): what goes through without aggregation counts
    /// for the choice of the default route, not the rate on the air.
    fn metric_mbit(&self) -> Option<u32> {
        let m = self.speed_mbit()?;
        Some(if self.wifi() { m.min(54) } else { m })
    }
    fn wifi_text(&self) -> Option<String> {
        // from what the process reported (no question to it: the caller holds the card list)
        self.wifi().then(|| self.speed_mbit().map(|m| alloc::format!("rate={m}\n")).unwrap_or_default())
    }
    fn send(&mut self, frame: &[u8]) -> crate::driver::Result<()> {
        let holder = self.0.holder.load(Ordering::Acquire);
        if holder == 0 {
            return Err("treiberprozess laeuft nicht".into());
        }
        if frame.len() > MAX_FRAME {
            return Err("rahmen zu lang".into());
        }
        let mut q = self.0.tx.lock();
        if q.len() >= QUEUE {
            self.0.dropped.fetch_add(1, Ordering::Relaxed);
            return Err("sendeschlange voll".into());
        }
        q.push_back(frame.to_vec());
        drop(q);
        PENDING[holder - 1].fetch_or(NET_BIT, Ordering::AcqRel);
        key(holder - 1).changed(crate::kernspeed::Src::Geraet);
        Ok(())
    }
    fn recv(&mut self, buf: &mut [u8]) -> Option<usize> {
        let f = self.0.rx.lock().pop_front()?;
        let n = f.len().min(buf.len());
        buf[..n].copy_from_slice(&f[..n]);
        Some(n)
    }
    fn tx_full(&self) -> bool {
        self.0.holder.load(Ordering::Acquire) != 0 && self.0.tx.lock().len() >= QUEUE
    }
}

/// The interface the handle `b` drives.
fn of(b: &Bound) -> Option<Arc<Shared>> {
    BRIDGES.lock().iter().find(|s| s.holder.load(Ordering::Acquire) == b.slot + 1).cloned()
}

fn attach(b: &Bound, arg: u64) -> i64 {
    attach_named(b, arg, "")
}

/// Announces the interface of the handle `b` under `name` (empty: `eth<number>`); the WLAN bridge
/// names its card `wlan0`.
pub(super) fn attach_named(b: &Bound, arg: u64, name: &str) -> i64 {
    // a network card (class 02) or a USB host controller (0c/03) whose driver found a network
    // adapter behind it: no other device becomes an interface of the stack
    if b.dev.class != 0x02 && (b.dev.class, b.dev.subclass) != (0x0c, 0x03) {
        return -EACCES;
    }
    let Some(mac) = with(|p| proc::read_user(p.space(), arg, 6)).flatten() else { return -EFAULT };
    // a group address is nobody's own address
    if mac[0] & 1 != 0 || mac.iter().all(|&x| x == 0) {
        return -EINVAL;
    }
    let mut m = [0u8; 8];
    m[..6].copy_from_slice(&mac);
    let addr = (b.dev.bus as u16) << 8 | (b.dev.dev as u16) << 3 | b.dev.func as u16;
    let mut list = BRIDGES.lock();
    let s = match list.iter().find(|s| s.addr == addr) {
        Some(s) => s.clone(),
        None => {
            let mut nl = NET.lock();
            let nic = nl.len();
            let s = Arc::new(Shared {
                addr,
                nic,
                // a Wi-Fi card announced before does not shift the cards' numbers (`eth0` stays the first)
                name: if name.is_empty() { alloc::format!("eth{}", nl.iter().filter(|d| !d.name().starts_with("wlan")).count()) } else { String::from(name) },
                mac: AtomicU64::new(0),
                holder: AtomicUsize::new(0),
                up: AtomicBool::new(false),
                speed: AtomicU32::new(0),
                tx: Mutex::new(VecDeque::new()),
                rx: Mutex::new(VecDeque::new()),
                dropped: AtomicU64::new(0),
            });
            nl.push(Box::new(Bruecke(s.clone())));
            list.push(s.clone());
            s
        }
    };
    drop(list);
    s.mac.store(u64::from_le_bytes(m), Ordering::Relaxed);
    s.up.store(false, Ordering::Relaxed);
    s.holder.store(b.slot + 1, Ordering::Release);
    crate::kprintln!(
        "[pci-griff] {} -> {}: MAC {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x} (treiberprozess, rahmenbruecke)",
        b.dev.id(), s.name, mac[0], mac[1], mac[2], mac[3], mac[4], mac[5]
    );
    s.nic as i64
}

fn tx(s: &Shared, arg: u64) -> i64 {
    let (buf, cap) = (arg & ((1 << 48) - 1), (arg >> 48) as usize);
    let mut q = s.tx.lock();
    let Some(len) = q.front().map(|f| f.len()) else { return -EAGAIN };
    if cap < len {
        return -EINVAL;
    }
    let f = q.pop_front().unwrap_or_default();
    drop(q);
    if with(|p| proc::write_user(p.space(), buf, &f)).unwrap_or(false) {
        len as i64
    } else {
        -EFAULT
    }
}

fn rx(s: &Shared, arg: u64) -> i64 {
    let (buf, len, more) = (arg & ((1 << 48) - 1), (arg >> 48 & 0x7fff) as usize, arg >> 63 != 0);
    if !(MIN_FRAME..=MAX_FRAME).contains(&len) {
        return -EINVAL;
    }
    let Some(f) = with(|p| proc::read_user(p.space(), buf, len)).flatten() else { return -EFAULT };
    let mut q = s.rx.lock();
    if q.len() >= QUEUE {
        s.dropped.fetch_add(1, Ordering::Relaxed);
        return 0;
    }
    q.push_back(f);
    drop(q);
    if !more {
        crate::socket::poll();
    }
    len as i64
}

/// The bridge's `ioctl`s of a bound handle; `-ENOTTY` for any other request.
pub fn ioctl(b: &Bound, req: u64, arg: u64) -> i64 {
    if req == UPCI_NET_ATTACH {
        return attach(b, arg);
    }
    if !matches!(req, UPCI_NET_TX | UPCI_NET_RX | UPCI_NET_LINK) {
        return -super::super::ENOTTY;
    }
    let Some(s) = of(b) else { return -ENODEV };
    match req {
        UPCI_NET_TX => tx(&s, arg),
        UPCI_NET_RX => rx(&s, arg),
        _ => {
            s.speed.store((arg >> 8) as u32, Ordering::Relaxed);
            s.up.store(arg & 1 != 0, Ordering::Relaxed);
            0
        }
    }
}

/// The handle in `slot` is gone: its interface loses the link and what waited in its queues.
pub fn detach(slot: usize) {
    for s in BRIDGES.lock().iter() {
        if s.holder.compare_exchange(slot + 1, 0, Ordering::AcqRel, Ordering::Acquire).is_ok() {
            s.up.store(false, Ordering::Relaxed);
            s.tx.lock().clear();
            s.rx.lock().clear();
        }
    }
}

/// Lines of `/proc/ultar/pci-griffe`: one per interface behind a driver process.
pub fn text(out: &mut String) {
    use core::fmt::Write;
    for s in BRIDGES.lock().iter() {
        let state = if s.holder.load(Ordering::Acquire) == 0 { "ohne-treiber" } else if s.up.load(Ordering::Relaxed) { "verbunden" } else { "getrennt" };
        let _ = writeln!(out, "netz {} {state} senden-wartend:{} empfang-wartend:{} verworfen:{}", s.name, s.tx.lock().len(), s.rx.lock().len(), s.dropped.load(Ordering::Relaxed));
    }
}
