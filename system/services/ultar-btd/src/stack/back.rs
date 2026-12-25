//! Paired LE keyboards and mice come back by themselves.
//!
//! A BR/EDR device calls its host; an LE device only advertises – woken by a key, switched on,
//! back in reach, after this system started – and the host has to connect. So while the radio
//! has nothing else to do, the controller waits for the advertisements of the paired devices that
//! are not connected: LE_Create_Connection with the filter accept list (Core Vol 4 Part E
//! §7.8.12), without a time limit. This service sleeps meanwhile; it hears of it when a device is
//! there.
//!
//! Not waited for: a device the person disconnected, until they connect it again, and one that has
//! lost its key, which would come and go without end (a new pairing helps). A device that shows
//! itself only under changing private addresses is not known to the accept list and still
//! needs the click.

use super::bonds::Kind;
use super::hci::{op, Addr};
use super::host::Host;

/// How the controller listens while it waits (units of 0.625 ms): 30 ms out of 160 ms, so that
/// Wi-Fi on the same antenna keeps its time. A keyboard that wants to be found advertises
/// every 20 to 50 ms for seconds.
const INTERVAL: [u8; 2] = [0x00, 0x01];
const WINDOW: [u8; 2] = [0x30, 0x00];
/// After a wait the controller refused, the next one begins no sooner.
const AGAIN_MS: u64 = 10_000;
/// Status codes of an encryption that fails because the device has no (or another) key:
/// authentication failure, key missing, wrong message check.
const NO_KEY: [u8; 3] = [0x05, 0x06, 0x3D];

/// What the controller waits for.
#[derive(Default)]
pub(crate) struct Back {
    /// The devices in its accept list (none: it does not wait).
    waiting: Vec<Addr>,
    /// LE_Create_Connection commands of a wait whose status is still to come.
    asked: u8,
    /// A connection attempt was taken back: its end is still reported.
    taken_back: bool,
    /// Devices not waited for.
    held: Vec<Addr>,
    /// No wait begins before this time.
    pause: u64,
}

impl Host {
    /// Waits for the paired devices that should come back, or stops where the radio is needed
    /// for something the person asked for.
    pub(crate) fn wait_for_paired(&mut self) {
        let idle = self.is_ready()
            && !self.is_scanning()
            && self.want.is_none()
            && self.queued.is_empty()
            && self.name_busy.is_none();
        let wanted = match idle {
            true => self.away(),
            false => Vec::new(),
        };
        if wanted == self.back.waiting {
            return;
        }
        self.stop_waiting();
        if wanted.is_empty() || self.now < self.back.pause {
            return;
        }
        self.cmd(op::LE_CLEAR_ACCEPT_LIST, &[]);
        for a in &wanted {
            let entry = [&[u8::from(a.random)][..], &a.bytes].concat();
            self.cmd(op::LE_ADD_TO_ACCEPT_LIST, &entry);
        }
        // whoever of the list advertises (filter 1; the address field says nothing), our public
        // address, an event every 30 to 50 ms, five seconds of silence end the connection
        let mut p = [INTERVAL, WINDOW, [1, 0]].concat();
        p.extend_from_slice(&[0; 7]);
        p.extend_from_slice(&[0x18, 0, 0x28, 0, 0, 0, 0xF4, 0x01, 0, 0, 0, 0]);
        self.cmd(op::LE_CREATE_CONNECTION, &p);
        self.back.asked += 1;
        self.back.waiting = wanted;
    }

    /// The paired LE input devices that are not connected and may come.
    fn away(&self) -> Vec<Addr> {
        let input = |k: Kind| matches!(k, Kind::Keyboard | Kind::Mouse | Kind::Combo);
        let bonds = self.bonds.list.iter().filter(|b| b.le && input(b.kind));
        let addrs = bonds.map(|b| b.addr);
        addrs
            .filter(|a| !self.back.held.contains(a) && !self.connected(a))
            .collect()
    }

    /// Ends the wait: the radio is needed.
    pub(crate) fn stop_waiting(&mut self) {
        if !self.back.waiting.is_empty() {
            self.back.waiting.clear();
            self.take_back();
        }
    }

    /// Takes back the connection attempt that runs, whoever asked for it.
    pub(crate) fn take_back(&mut self) {
        self.back.taken_back = true;
        self.cmd(op::LE_CREATE_CONNECTION_CANCEL, &[]);
    }

    /// The answer to a cancel: refused, there was no attempt any more and nothing more comes of it.
    pub(crate) fn taken_back(&mut self, status: u8) {
        self.back.taken_back &= status == 0;
    }

    /// The status of an LE_Create_Connection; whether it was the one of a wait.
    pub(crate) fn wait_answered(&mut self, status: u8) -> bool {
        if self.back.asked == 0 {
            return false;
        }
        self.back.asked -= 1;
        if status != 0 {
            self.back.waiting.clear();
            self.back.pause = self.now + AGAIN_MS;
        }
        true
    }

    /// An LE connection attempt ended without a connection; whether that was a wait or an
    /// attempt taken back (then nobody waits for the news).
    pub(crate) fn wait_failed(&mut self) -> bool {
        if std::mem::take(&mut self.back.taken_back) {
            return true;
        }
        let waited = !self.back.waiting.is_empty();
        if waited {
            self.back.waiting.clear();
            self.back.pause = self.now + AGAIN_MS;
        }
        waited
    }

    /// An LE device is there: no attempt runs any more. Whether it is one that comes back.
    pub(crate) fn came(&mut self, addr: &Addr) -> bool {
        self.back.waiting.clear();
        self.back.taken_back = false;
        self.bonds.find(addr).is_some_and(|b| b.le)
    }

    /// The person wants this device: it may come back by itself again.
    pub(crate) fn welcome(&mut self, a: &Addr) {
        self.back.held.retain(|h| h != a);
    }

    /// Encryption with a paired device ended with `status`: one that lost the key is not
    /// waited for.
    pub(crate) fn key_answered(&mut self, a: Addr, status: u8) {
        if status == 0 {
            self.welcome(&a);
        } else if NO_KEY.contains(&status) {
            self.hold(a);
        }
    }

    fn hold(&mut self, a: Addr) {
        if self.bonds.find(&a).is_some() && !self.back.held.contains(&a) {
            self.back.held.push(a);
        }
    }

    /// The person disconnects a device: it stays away until they connect it again.
    pub(crate) fn disconnect(&mut self, a: &Addr) -> Option<()> {
        let mut links = self.links.iter();
        let l = links.find(|l| l.addr == *a || l.id_addr == *a)?;
        let (h, id) = (l.handle, l.id_addr);
        self.cmd(op::DISCONNECT, &[h as u8, (h >> 8) as u8, 0x13]);
        self.hold(id);
        Some(())
    }
}
