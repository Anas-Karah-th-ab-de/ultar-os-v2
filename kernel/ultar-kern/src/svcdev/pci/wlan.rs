//! WLAN bridge of a device handle: the Intel Wi-Fi card's driver runs as a process
//! (`ultar-wlantreiber`, the same code as the kernel driver `gen-iwl`: crate `ultar-iwl-pcie`),
//! nl80211 and the network stack stay in the kernel. The frames cross the frame bridge
//! (`netz.rs`) under the name `wlan0`; the station's management – scan, connect, keys – crosses
//! here: nl80211 (`genl.rs`, through `drivers/wlan.rs`) puts a request in the queue, the process
//! fetches it (`UPCI_WLAN_NEXT`), carries it out on the card and answers (`UPCI_WLAN_DONE`); what
//! the card reports without being asked (scan done, disconnected, EAPOL, SAE frames) it hands over
//! with `UPCI_WLAN_EVENT`. Bit 58 of the handle's `read` mask: a request waits.
//!
//! The caller waits for the answer in place and lends its core to the driver's thread
//! (`proc::lend`, as the block bridge). The answer is decoded by `ultar_iwl_pcie::wire`, which
//! refuses anything that does not parse to the end; a driver that does not answer in time, ends or
//! lets go of its handle fails the request – nl80211 sees "no wifi" and `netd` tries again.

use super::super::{EAGAIN, EFAULT, EINVAL, ENODEV};
use super::{key, Bound, EACCES, PENDING};
use crate::proc;
use crate::syscall::with;
use alloc::collections::{BTreeMap, VecDeque};
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use spin::Mutex;
use ultar_iwl_pcie::dev::Event;
use ultar_iwl_pcie::wire::{self, Answer, Request, MAX_RECORD};

/// Announce the card; argument: user address of the 6 bytes of its MAC. Returns the interface
/// number of `wlan0`.
pub const UPCI_WLAN_ATTACH: u64 = 0x5550_4323;
/// Fetch the request that waits; argument `buffer | capacity << 48`. Returns its length,
/// `-EAGAIN` while none waits, `-EINVAL` if it does not fit (it stays).
pub const UPCI_WLAN_NEXT: u64 = 0x5550_4324;
/// The answer to a request; argument `buffer | length << 48`.
pub const UPCI_WLAN_DONE: u64 = 0x5550_4325;
/// Something the card reported; argument `buffer | length << 48`.
pub const UPCI_WLAN_EVENT: u64 = 0x5550_4326;
/// Bit of the `read` mask: a request waits.
pub const WLAN_BIT: u64 = 1 << 58;

/// Number of a request whose answer nobody waits for.
const NOBODY: u32 = 0;
/// Events nl80211 has not taken yet (older ones are dropped and counted).
const EVENTS: usize = 64;
/// How long an ordinary request waits for its answer.
const ANSWER_MS: u64 = 3000;
/// Connecting and associating wait for the access point too (the kernel driver blocks as long).
const LONG_MS: u64 = 12_000;

struct Shared {
    /// Slot of the handle that drives the card, plus one; 0: nobody.
    holder: AtomicUsize,
    /// Process of that handle (for `proc::lend`).
    pid: AtomicU64,
    mac: AtomicU64,
    next_id: AtomicU32,
    requests: Mutex<VecDeque<Vec<u8>>>,
    /// Whoever waits for an answer has a place here, empty until it comes.
    answers: Mutex<BTreeMap<u32, Option<Result<Answer, String>>>>,
    events: Mutex<VecDeque<Event>>,
    dropped: AtomicU64,
}

static BRIDGE: Mutex<Option<Arc<Shared>>> = Mutex::new(None);

fn shared() -> Option<Arc<Shared>> {
    BRIDGE.lock().clone().filter(|s| s.holder.load(Ordering::Acquire) != 0)
}

/// Whether a driver process drives a Wi-Fi card.
pub fn present() -> bool {
    shared().is_some()
}

/// The card's address.
pub fn mac() -> Option<[u8; 6]> {
    let m = shared()?.mac.load(Ordering::Relaxed).to_le_bytes();
    Some([m[0], m[1], m[2], m[3], m[4], m[5]])
}

/// Asks the driver process and waits for its answer.
pub fn call(req: Request) -> Result<Answer, String> {
    let s = shared().ok_or_else(|| String::from("no wifi"))?;
    let ms = if matches!(req, Request::Connect { .. } | Request::Associate { .. }) { LONG_MS } else { ANSWER_MS };
    let id = s.next_id.fetch_add(1, Ordering::Relaxed).max(NOBODY + 1);
    s.answers.lock().insert(id, None);
    s.requests.lock().push_back(wire::encode_request(id, &req));
    let holder = s.holder.load(Ordering::Acquire);
    let here = || s.answers.lock().get(&id).is_some_and(Option::is_some);
    let poke = || {
        if holder != 0 {
            PENDING[holder - 1].fetch_or(WLAN_BIT, Ordering::AcqRel);
            key(holder - 1).changed(crate::kernspeed::Src::Geraet);
        }
    };
    poke();
    let pid = s.pid.load(Ordering::Acquire);
    let end = crate::arch::uptime_ms() + ms;
    let mut answered = false;
    while !answered && crate::arch::uptime_ms() < end {
        // lend this core to the driver where that works; a driver the loan refuses (several
        // threads) runs on another core meanwhile
        answered = proc::lend::until(pid, 5, &mut || here() || s.holder.load(Ordering::Acquire) != holder, &poke)
            || here()
            || s.holder.load(Ordering::Acquire) != holder;
        if !answered {
            crate::arch::sleep_us(200);
        }
    }
    let a = s.answers.lock().remove(&id).flatten();
    match a {
        Some(a) => a,
        None => {
            // not answered: the request must not be carried out later
            s.requests.lock().retain(|r| r.get(..4) != Some(&id.to_le_bytes()[..]));
            let why = if answered { "wifi driver gone" } else { "wifi driver did not answer" };
            crate::kprintln!("[wlan-bruecke] auftrag {id}: {why}");
            Err(String::from(why))
        }
    }
}

/// Hands a request to the driver process without waiting for its answer (from the network poll,
/// which must not wait: the owner of the connection is gone, disconnect).
pub fn send(req: Request) {
    let Some(s) = shared() else { return };
    s.requests.lock().push_back(wire::encode_request(NOBODY, &req));
    let holder = s.holder.load(Ordering::Acquire);
    if holder != 0 {
        PENDING[holder - 1].fetch_or(WLAN_BIT, Ordering::AcqRel);
        key(holder - 1).changed(crate::kernspeed::Src::Geraet);
    }
}

/// The next event for nl80211 – also after the driver ended: the `Disconnected` that [`detach`]
/// queued must still reach netd, or it keeps a link that is gone (G1, 18.12.2026).
pub fn next_event() -> Option<Event> {
    BRIDGE.lock().clone()?.events.lock().pop_front()
}

/// Whether events wait (also without a driver).
pub fn events_waiting() -> bool {
    BRIDGE.lock().as_ref().is_some_and(|s| !s.events.lock().is_empty())
}

fn attach(b: &Bound, arg: u64) -> i64 {
    // only a network controller (class 02) is a Wi-Fi card
    if b.dev.class != 0x02 {
        return -EACCES;
    }
    let Some(mac) = with(|p| proc::read_user(p.space(), arg, 6)).flatten() else { return -EFAULT };
    let nic = super::netz::attach_named(b, arg, "wlan0");
    if nic < 0 {
        return nic;
    }
    let mut m = [0u8; 8];
    m[..6].copy_from_slice(&mac);
    // a new process knows nothing of what `netd` wished of the card
    let wish = Request::Wish(crate::drivers::wlan::wished());
    // a driver that starts again takes over the events its predecessor left (its `Disconnected`)
    let left = BRIDGE.lock().take().map(|old| core::mem::take(&mut *old.events.lock())).unwrap_or_default();
    let s = Arc::new(Shared {
        holder: AtomicUsize::new(b.slot + 1),
        pid: AtomicU64::new(proc::current()),
        mac: AtomicU64::new(u64::from_le_bytes(m)),
        next_id: AtomicU32::new(1),
        requests: Mutex::new(VecDeque::from([wire::encode_request(NOBODY, &wish)])),
        answers: Mutex::new(BTreeMap::new()),
        events: Mutex::new(left),
        dropped: AtomicU64::new(0),
    });
    *BRIDGE.lock() = Some(s);
    crate::kprintln!("[pci-griff] {} -> wlan0: verwaltung ueber die wlan-bruecke", b.dev.id());
    nic
}

/// `(buffer, length)` of an argument `buffer | length << 48`, within [`MAX_RECORD`].
fn record(arg: u64) -> Option<(u64, usize)> {
    let (buf, len) = (arg & ((1 << 48) - 1), (arg >> 48) as usize);
    (1..=MAX_RECORD).contains(&len).then_some((buf, len))
}

fn next(s: &Shared, arg: u64) -> i64 {
    let (buf, cap) = (arg & ((1 << 48) - 1), (arg >> 48) as usize);
    let mut q = s.requests.lock();
    let Some(len) = q.front().map(|r| r.len()) else { return -EAGAIN };
    if cap < len {
        return -EINVAL;
    }
    let r = q.pop_front().unwrap_or_default();
    drop(q);
    if with(|p| proc::write_user(p.space(), buf, &r)).unwrap_or(false) {
        len as i64
    } else {
        -EFAULT
    }
}

fn done(s: &Shared, arg: u64) -> i64 {
    let Some((buf, len)) = record(arg) else { return -EINVAL };
    let Some(b) = with(|p| proc::read_user(p.space(), buf, len)).flatten() else { return -EFAULT };
    let Some((id, a)) = wire::decode_answer(&b) else { return -EINVAL };
    if id >= s.next_id.load(Ordering::Relaxed) {
        return -EINVAL;
    }
    // only an answer somebody still waits for; any other is dropped
    if let Some(place) = s.answers.lock().get_mut(&id) {
        *place = Some(a);
    }
    0
}

fn event(s: &Shared, arg: u64) -> i64 {
    let Some((buf, len)) = record(arg) else { return -EINVAL };
    let Some(b) = with(|p| proc::read_user(p.space(), buf, len)).flatten() else { return -EFAULT };
    let Some(e) = wire::decode_event(&b) else { return -EINVAL };
    let mut q = s.events.lock();
    if q.len() >= EVENTS {
        q.pop_front();
        s.dropped.fetch_add(1, Ordering::Relaxed);
    }
    q.push_back(e);
    drop(q);
    // nl80211 hands it on from the network poll
    crate::socket::poll();
    0
}

/// The bridge's `ioctl`s of a bound handle; `None` for any other request.
pub fn ioctl(b: &Bound, req: u64, arg: u64) -> Option<i64> {
    if req == UPCI_WLAN_ATTACH {
        return Some(attach(b, arg));
    }
    if !matches!(req, UPCI_WLAN_NEXT | UPCI_WLAN_DONE | UPCI_WLAN_EVENT) {
        return None;
    }
    let Some(s) = BRIDGE.lock().clone().filter(|s| s.holder.load(Ordering::Acquire) == b.slot + 1) else { return Some(-ENODEV) };
    Some(match req {
        UPCI_WLAN_NEXT => next(&s, arg),
        UPCI_WLAN_DONE => done(&s, arg),
        _ => event(&s, arg),
    })
}

/// The handle in `slot` is gone: the card is away until the next process announces it; nl80211
/// hears that the connection is lost.
pub fn detach(slot: usize) {
    let g = BRIDGE.lock();
    let Some(s) = g.as_ref() else { return };
    if s.holder.compare_exchange(slot + 1, 0, Ordering::AcqRel, Ordering::Acquire).is_ok() {
        s.requests.lock().clear();
        s.events.lock().push_back(Event::Disconnected { reason: 1, by_ap: false });
    }
}

/// Line of `/proc/ultar/pci-griffe` for the bridge.
pub fn text(out: &mut String) {
    use core::fmt::Write;
    if let Some(s) = BRIDGE.lock().as_ref() {
        let state = if s.holder.load(Ordering::Acquire) == 0 { "ohne-treiber" } else { "aktiv" };
        let _ = writeln!(out, "wlan wlan0 {state} auftraege-wartend:{} ereignisse:{} verworfen:{}", s.requests.lock().len(), s.events.lock().len(), s.dropped.load(Ordering::Relaxed));
    }
}
