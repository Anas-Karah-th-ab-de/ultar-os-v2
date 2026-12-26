//! The host: one state machine over HCI without I/O. The runner feeds it H4 packets from
//! the controller ([`Host::packet`]), the person's wishes ([`Host::command`]) and the time
//! ([`Host::tick`]); it answers with packets for the controller ([`Host::take_out`]) and
//! news for the service ([`Host::take_up`]).
//!
//! Default deny: nothing pairs unless the person asked for that device ([`Cmd::Pair`]) and
//! confirmed it in the system dialog; incoming connections are accepted only from bonded
//! devices, and only those are waited for (`back.rs`); incoming L2CAP channels only for HID of
//! bonded devices; legacy pairing (PIN, LE legacy) is refused; every step has a time limit.

use super::back::Back;
use super::bonds::{Bond, Bonds, Kind};
use super::hci::{self, op, Addr};
use super::hid::{InputEvent, InputKind};
use super::link::Link;
use super::smp::{Ask, Io};
use std::collections::{BTreeMap, VecDeque};

/// Devices remembered from scans at most.
pub const MAX_DEVICES: usize = 64;
/// A scan ends by itself after this.
pub const SCAN_MS: u64 = 20_000;
/// Connecting gives up after this.
pub const CONNECT_MS: u64 = 15_000;
/// A pairing (with the person's answer, ≤ 55 s in the dialog) ends after this.
pub const PAIR_MS: u64 = 60_000;
/// Queued outgoing ACL packets at most (beyond: the link is dropped).
pub const MAX_ACL_QUEUE: usize = 64;
/// Inquiry length in units of 1.28 s (8: 10.24 s, then the names are asked for).
pub const INQUIRY_LENGTH: u8 = 8;
/// A remote name request is given up after this.
pub const NAME_MS: u64 = 12_000;
/// A command the controller does not answer is given up after this (the next one goes out;
/// without it one lost answer would hold every later command back, a scan included).
pub const CMD_MS: u64 = 4_000;
/// When the controller refuses an inquiry while its LE scan runs (Command Disallowed: it
/// cannot do both at once), the scan is done in turns: the LE scan until this time after
/// the start, then the inquiry for [`INQUIRY_LENGTH_LATE`].
pub const TURN_MS: u64 = 10_000;
/// Inquiry length of the second turn in units of 1.28 s (6: 7.68 s, inside [`SCAN_MS`]).
pub const INQUIRY_LENGTH_LATE: u8 = 6;
/// Remote name requests waiting at most.
pub const MAX_NAME_QUEUE: usize = 16;

/// How the host is set up.
#[derive(Clone, Debug)]
pub struct Config {
    /// Our IO capability (Ultar: display, yes/no and typing a number through the system
    /// dialog; BR/EDR knows no keyboard+display and gets display + yes/no).
    pub io: Io,
    /// Accept LE pairing requests from centrals (only the test peripheral).
    pub pairable_le: bool,
    /// Advertise (connectable) under this name (only the test peripheral).
    pub advertise: Option<String>,
    /// LE scan: active (scan requests, names from scan responses) or passive (listen only).
    pub le_active: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            io: Io::KeyboardDisplay,
            pairable_le: false,
            advertise: None,
            le_active: true,
        }
    }
}

/// A device as scans and connections showed it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// Address (the one to connect to).
    pub addr: Addr,
    /// Name (data).
    pub name: String,
    /// Class of device (BR/EDR).
    pub class: u32,
    /// LE appearance.
    pub appearance: Option<u16>,
    /// Last RSSI.
    pub rssi: Option<i8>,
    /// RSSI when it was found: the lists go by it, so they stay as they are while a person aims.
    pub found: Option<i8>,
    /// LE.
    pub le: bool,
    /// Lists the HID service (LE).
    pub hid: bool,
    /// Lists an audio service (extended inquiry result or advertisement).
    pub audio: bool,
    /// Also reachable over BR/EDR: its advertisement does not say "BR/EDR not supported",
    /// or an inquiry found the same address.
    pub dual: bool,
}

impl Device {
    /// The kind, from class of device or appearance.
    pub fn kind(&self) -> Kind {
        let major = (self.class >> 8) & 0x1f;
        // A headset that speaks both BR/EDR and LE is found by either first; over LE it
        // often names nothing but itself. Its class of device says what it is.
        if major == 4 {
            return Kind::Audio;
        }
        if let Some(a) = self.appearance {
            return match a {
                0x03C1 => Kind::Keyboard,
                0x03C2..=0x03C4 => Kind::Mouse,
                0x03C0 => Kind::Combo,
                0x0040..=0x007F => Kind::Phone,
                0x0080..=0x00BF => Kind::Computer,
                // audio sink / source, wearable audio, hearing aid
                0x0840..=0x08BF | 0x0940..=0x097F | 0x0A40..=0x0A7F => Kind::Audio,
                _ if self.hid => Kind::Combo,
                _ if self.audio => Kind::Audio,
                _ => Kind::Other,
            };
        }
        match (major, (self.class >> 6) & 3) {
            (5, 1) => Kind::Keyboard,
            (5, 2) => Kind::Mouse,
            (5, _) => Kind::Combo,
            (2, _) => Kind::Phone,
            (1, _) => Kind::Computer,
            _ if self.hid => Kind::Combo,
            _ if self.audio => Kind::Audio,
            _ => Kind::Other,
        }
    }

    /// Whether this host has a use for the device: keyboards and mice (HID). Audio has no
    /// profile here yet (no SDP, AVDTP / A2DP, AVRCP, RFCOMM / HFP). A device that is also
    /// reachable over BR/EDR and offers no HID over LE keeps what it does on BR/EDR: an LE
    /// bond with it would connect and then do nothing.
    pub fn usable(&self) -> bool {
        match self.kind() {
            Kind::Audio => false,
            Kind::Keyboard | Kind::Mouse | Kind::Combo => true,
            _ => !(self.le && self.dual),
        }
    }
}

/// The person's wishes.
#[allow(missing_docs)] // the fields are described by their variant
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cmd {
    /// Start / stop looking for devices.
    Scan(bool),
    /// Pair with a device (then keep it connected).
    Pair(Addr),
    /// Connect a bonded device.
    Connect(Addr),
    /// Disconnect.
    Disconnect(Addr),
    /// Forget a bond (disconnects).
    Forget(Addr),
    /// The answer to [`Up::Ask`].
    Answer { token: u32, accept: bool },
    /// The number the person typed for [`Ask::Type`] (six digits; more is no answer).
    Typed { token: u32, passkey: u32 },
}

/// Pairings and connections asked for while one runs, kept in turn at most.
pub const MAX_WANTS: usize = 4;

/// Why a command was not taken.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusal {
    /// The controller is not (yet) usable.
    NotReady,
    /// Unknown device (not seen, not bonded).
    Unknown,
    /// Another connection attempt is running.
    Busy,
    /// Nothing this host can use the device for (audio; see [`Device::usable`]).
    Unsupported,
}

/// News for the service.
#[allow(missing_docs)] // the fields are described by their variant
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Up {
    /// The controller is set up (`true`) or unusable (`false`).
    Ready(bool),
    /// Ask the person (system dialog); answer with [`Cmd::Answer`].
    Ask {
        token: u32,
        addr: Addr,
        name: String,
        ask: Ask,
    },
    /// A pairing ended (`reason` 0 = paired).
    Paired { addr: Addr, reason: u8 },
    /// The bond table changed (save it).
    BondsChanged,
    /// The device list or a connection changed.
    Changed,
    /// An input device appeared.
    InputAdded {
        id: u32,
        kind: InputKind,
        name: String,
    },
    /// Input events.
    Input { id: u32, events: Vec<InputEvent> },
    /// An input device left.
    InputRemoved { id: u32 },
    /// The controller refused a command (for the log: what is not supported).
    Failed { opcode: u16, status: u8 },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Want {
    Pair,
    Connect,
}

/// What goes to the controller: commands one at a time, ACL within its buffers.
pub(crate) struct Tx {
    cmds: VecDeque<Vec<u8>>,
    cmd_busy: bool,
    /// The command in flight (opcode) and when it went out.
    cmd_sent: Option<(u16, u64)>,
    pub(crate) acl_mtu: usize,
    pub(crate) acl_free: u16,
    acl_queue: VecDeque<Vec<u8>>,
    out: Vec<Vec<u8>>,
}

impl Tx {
    /// Opcode of the command waiting for its answer.
    pub(crate) fn in_flight(&self) -> Option<u16> {
        self.cmd_sent.map(|c| c.0)
    }
}

/// The host.
pub struct Host {
    pub(crate) cfg: Config,
    pub(crate) now: u64,
    /// Our address (zero until read).
    pub addr: Addr,
    pub(crate) ready: Option<bool>,
    pub(crate) init_left: usize,
    pub(crate) tx: Tx,
    pub(crate) up: Vec<Up>,
    /// Devices seen.
    pub devices: BTreeMap<Addr, Device>,
    pub(crate) links: Vec<Link>,
    /// Bonds.
    pub bonds: Bonds,
    pub(crate) scanning: Option<u64>,
    /// Discovery under way: (inquiry runs, LE scan runs); both false while scanning = it failed.
    pub(crate) discovery: (bool, bool),
    /// The controller refused the inquiry beside its LE scan: it follows the LE scan.
    pub(crate) inquiry_later: bool,
    /// Remote name requests waiting (address, page scan repetition mode, clock offset).
    pub(crate) names: VecDeque<(Addr, u8, u16)>,
    /// The remote name request in flight and since when.
    pub(crate) name_busy: Option<(Addr, u64)>,
    /// Controller version (HCI version, manufacturer), once read.
    pub version: Option<(u8, u16)>,
    pub(crate) want: Option<(Addr, Want, u64)>,
    /// BR/EDR: a device that only shows a number, so the person types it here: our IO
    /// capability for it is "keyboard"; `true`: the pairing is started again with it.
    pub(crate) type_for: Option<(Addr, bool)>,
    /// Wishes that wait for the running one (several devices paired one after the other).
    pub(crate) queued: VecDeque<(Addr, Want)>,
    /// The paired LE devices that come back by themselves.
    pub(crate) back: Back,
    pub(crate) next_token: u32,
}

impl Host {
    /// A host; the controller is set up from the first [`Host::take_out`] on.
    pub fn new(cfg: Config, bonds: Bonds) -> Self {
        let mut h = Self {
            cfg,
            now: 0,
            addr: Addr::public([0; 6]),
            ready: None,
            init_left: 0,
            tx: Tx {
                cmds: VecDeque::new(),
                cmd_busy: false,
                cmd_sent: None,
                acl_mtu: 27,
                acl_free: 1,
                acl_queue: VecDeque::new(),
                out: Vec::new(),
            },
            up: Vec::new(),
            devices: BTreeMap::new(),
            links: Vec::new(),
            bonds,
            scanning: None,
            discovery: (false, false),
            inquiry_later: false,
            names: VecDeque::new(),
            name_busy: None,
            version: None,
            want: None,
            type_for: None,
            queued: VecDeque::new(),
            back: Back::default(),
            next_token: 0,
        };
        h.init();
        h
    }

    fn init(&mut self) {
        let classic_bonds = self.bonds.list.iter().any(|b| !b.le);
        let mut seq: Vec<(u16, Vec<u8>)> = vec![
            (op::RESET, vec![]),
            (op::READ_BD_ADDR, vec![]),
            (op::READ_LOCAL_VERSION, vec![]),
            (op::READ_BUFFER_SIZE, vec![]),
            (op::LE_READ_BUFFER_SIZE, vec![]),
            (
                op::SET_EVENT_MASK,
                0x3DBF_F807_FFFB_FFFFu64.to_le_bytes().to_vec(),
            ),
            (op::LE_SET_EVENT_MASK, 0x1Fu64.to_le_bytes().to_vec()),
            (op::WRITE_SSP_MODE, vec![1]),
            (op::WRITE_SC_HOST_SUPPORT, vec![1]),
            (op::WRITE_LE_HOST_SUPPORTED, vec![1, 0]),
            (op::WRITE_INQUIRY_MODE, vec![2]),
            // Page scan only while bonded classic devices may reconnect; never discoverable.
            (
                op::WRITE_SCAN_ENABLE,
                vec![if classic_bonds { 2 } else { 0 }],
            ),
        ];
        if let Some(name) = self.cfg.advertise.clone() {
            seq.extend(advertising(&name));
        }
        self.init_left = seq.len();
        for (o, p) in seq {
            self.cmd(o, &p);
        }
    }

    /// Queues a command (one at a time in flight).
    pub(crate) fn cmd(&mut self, opcode: u16, params: &[u8]) {
        self.tx.cmds.push_back(hci::command(opcode, params));
        self.pump();
    }

    pub(crate) fn command_done(&mut self) {
        self.tx.cmd_busy = false;
        self.tx.cmd_sent = None;
        self.pump();
    }

    fn pump(&mut self) {
        if !self.tx.cmd_busy {
            if let Some(c) = self.tx.cmds.pop_front() {
                self.tx.cmd_busy = true;
                let opcode = u16::from_le_bytes([c[1], c[2]]);
                self.tx.cmd_sent = Some((opcode, self.now));
                self.tx.out.push(c);
            }
        }
        while self.tx.acl_free > 0 {
            let Some(p) = self.tx.acl_queue.pop_front() else {
                break;
            };
            self.tx.acl_free -= 1;
            self.tx.out.push(p);
        }
    }

    /// Sends an L2CAP frame on a link.
    pub(crate) fn l2cap(&mut self, handle: u16, cid: u16, payload: &[u8]) {
        for p in super::l2cap::send(handle, cid, payload, self.tx.acl_mtu) {
            if self.tx.acl_queue.len() >= MAX_ACL_QUEUE {
                self.tx.acl_queue.clear();
                self.cmd(op::DISCONNECT, &[handle as u8, (handle >> 8) as u8, 0x13]);
                return;
            }
            self.tx.acl_queue.push_back(p);
        }
        self.pump();
    }

    pub(crate) fn credits(&mut self, n: u16) {
        self.tx.acl_free = self.tx.acl_free.saturating_add(n).min(64);
        self.pump();
    }

    /// Packets for the controller.
    pub fn take_out(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.tx.out)
    }

    /// News for the service.
    pub fn take_up(&mut self) -> Vec<Up> {
        std::mem::take(&mut self.up)
    }

    /// Set up and usable.
    pub fn is_ready(&self) -> bool {
        self.ready == Some(true)
    }

    /// Scanning.
    pub fn is_scanning(&self) -> bool {
        self.scanning.is_some()
    }

    /// The link of a device (by address or bond identity).
    pub fn connected(&self, addr: &Addr) -> bool {
        self.links
            .iter()
            .any(|l| l.addr == *addr || l.id_addr == *addr)
    }

    /// Number of connected devices.
    pub fn connections(&self) -> usize {
        self.links.len()
    }

    pub(crate) fn token(&mut self) -> u32 {
        self.next_token = self.next_token.wrapping_add(1).max(1);
        self.next_token
    }

    pub(crate) fn name_of(&self, addr: &Addr) -> String {
        self.devices
            .get(addr)
            .map(|d| d.name.clone())
            .or_else(|| self.bonds.find(addr).map(|b| b.name.clone()))
            .unwrap_or_default()
    }

    pub(crate) fn kind_of(&self, addr: &Addr) -> Kind {
        match self.devices.get(addr) {
            Some(d) => d.kind(),
            None => self.bonds.find(addr).map(|b| b.kind).unwrap_or(Kind::Other),
        }
    }

    /// A wish of the person.
    pub fn command(&mut self, c: Cmd) -> Result<(), Refusal> {
        if c != Cmd::Scan(false) && !self.is_ready() {
            return Err(Refusal::NotReady);
        }
        match c {
            Cmd::Scan(on) => self.scan(on),
            Cmd::Pair(a) => self.begin(a, Want::Pair)?,
            Cmd::Connect(a) => {
                if self.bonds.find(&a).is_none() {
                    return Err(Refusal::Unknown);
                }
                self.begin(a, Want::Connect)?
            }
            Cmd::Disconnect(a) => self.disconnect(&a).ok_or(Refusal::Unknown)?,
            Cmd::Forget(a) => {
                let _ = self.disconnect(&a);
                let bond = self.bonds.find(&a);
                if bond.is_some_and(|b| b.irk.is_some()) {
                    // without its key nobody finds it under this address: the next scan does
                    self.devices.remove(&a);
                    self.keys_changed();
                }
                if !self.bonds.remove(&a) {
                    return Err(Refusal::Unknown);
                }
                self.up.push(Up::BondsChanged);
                self.up.push(Up::Changed);
            }
            Cmd::Answer { token, accept } => self.answer(token, accept),
            Cmd::Typed { token, passkey } => self.typed(token, passkey),
        }
        Ok(())
    }

    pub(crate) fn scan(&mut self, on: bool) {
        if on == self.scanning.is_some() {
            return;
        }
        if on {
            self.stop_waiting();
            // A fresh list: what is not paired or connected is found again (or not).
            let keep: Vec<Addr> = self
                .devices
                .keys()
                .filter(|a| self.bonds.find(a).is_some() || self.connected(a))
                .copied()
                .collect();
            self.devices.retain(|a, _| keep.contains(a));
            self.names.clear();
            // LE: active or passive, interval 60 ms, window 30 ms, public address, all
            // advertisers, duplicates reported (the RSSI follows the device).
            let active = u8::from(self.cfg.le_active);
            self.cmd(op::LE_SET_SCAN_PARAMS, &[active, 0x60, 0, 0x30, 0, 0, 0]);
            self.cmd(op::LE_SET_SCAN_ENABLE, &[1, 0]);
            // BR/EDR: general inquiry (GIAC), unlimited responses.
            self.cmd(op::INQUIRY, &[0x33, 0x8b, 0x9e, INQUIRY_LENGTH, 0]);
            self.discovery = (true, true);
            self.inquiry_later = false;
            self.scanning = Some(self.now);
        } else {
            self.cmd(op::LE_SET_SCAN_ENABLE, &[0, 0]);
            if self.discovery.0 {
                self.cmd(op::INQUIRY_CANCEL, &[]);
            }
            self.discovery = (false, false);
            self.inquiry_later = false;
            self.names.clear();
            self.scanning = None;
        }
        self.up.push(Up::Changed);
    }

    /// Part of the discovery ended (`inquiry`: the inquiry, else the LE scan; `failed`: refused).
    /// Both refused: the scan ends at once (nothing can be found).
    pub(crate) fn discovery_ended(&mut self, inquiry: bool, failed: bool) {
        if self.scanning.is_none() {
            return;
        }
        if inquiry {
            self.discovery.0 = false;
            self.next_name();
        } else {
            self.discovery.1 = false;
        }
        if failed && self.discovery == (false, false) {
            self.scan(false);
        }
    }

    /// Asks for a name (after the inquiry: a name request pages the device, which would
    /// interrupt the inquiry).
    pub(crate) fn want_name(&mut self, addr: Addr, page: (u8, u16)) {
        let queued = self.names.iter().any(|n| n.0 == addr)
            || self.name_busy.is_some_and(|(a, _)| a == addr);
        if !queued && self.names.len() < MAX_NAME_QUEUE {
            self.names.push_back((addr, page.0, page.1));
            self.next_name();
        }
    }

    /// Sends the next remote name request when none is in flight and no inquiry runs.
    pub(crate) fn next_name(&mut self) {
        if self.name_busy.is_some() || self.discovery.0 {
            return;
        }
        while let Some((a, psrm, clock)) = self.names.pop_front() {
            if self.devices.get(&a).is_some_and(|d| d.name.is_empty()) {
                let mut p = a.bytes.to_vec();
                p.extend_from_slice(&[psrm.min(2), 0]);
                // clock offset with its "valid" bit (bit 15)
                p.extend_from_slice(&(clock | if clock != 0 { 0x8000 } else { 0 }).to_le_bytes());
                self.cmd(op::REMOTE_NAME_REQUEST, &p);
                self.name_busy = Some((a, self.now));
                return;
            }
        }
    }

    /// The remote name request for `addr` ended (answered or refused).
    pub(crate) fn name_done(&mut self, addr: Option<Addr>) {
        if addr.is_none() || self.name_busy.map(|b| b.0) == addr {
            self.name_busy = None;
            self.next_name();
        }
    }

    pub(crate) fn begin(&mut self, a: Addr, want: Want) -> Result<(), Refusal> {
        // No bond and no link that would end in nothing (the person would see "paired" or
        // "connected" and hear no sound).
        let usable = match self.devices.get(&a) {
            Some(d) => d.usable(),
            None => self.bonds.find(&a).is_none_or(|b| b.kind != Kind::Audio),
        };
        if !usable {
            return Err(Refusal::Unsupported);
        }
        let le = match (self.devices.get(&a), self.bonds.find(&a)) {
            (Some(d), _) => d.le,
            (None, Some(b)) => b.le,
            (None, None) => return Err(Refusal::Unknown),
        };
        self.welcome(&self.bonds.find(&a).map_or(a, |b| b.addr));
        if let Some((now, _, _)) = self.want {
            // another one runs: this one waits its turn (the person paired a keyboard and,
            // meanwhile, asks for the mouse)
            let known = now == a || self.queued.iter().any(|q| q.0 == a);
            if known || self.queued.len() >= MAX_WANTS {
                return Err(Refusal::Busy);
            }
            self.queued.push_back((a, want));
            return Ok(());
        }
        if let Some(l) = self
            .links
            .iter()
            .position(|l| l.addr == a || l.id_addr == a)
        {
            // Already connected: pair on the existing link.
            if want == Want::Pair {
                self.want = Some((a, want, self.now));
                self.pair_on(l);
            }
            return Ok(());
        }
        self.scan(false);
        self.stop_waiting();
        self.want = Some((a, want, self.now));
        if le {
            let mut p = vec![0x60, 0, 0x30, 0, 0, u8::from(a.random)];
            p.extend_from_slice(&a.bytes);
            p.extend_from_slice(&[0, 0x18, 0, 0x28, 0, 0, 0, 0xF4, 0x01, 0, 0, 0, 0]);
            self.cmd(op::LE_CREATE_CONNECTION, &p);
        } else {
            let mut p = a.bytes.to_vec();
            p.extend_from_slice(&[0x18, 0xCC, 0x01, 0, 0, 0, 1]);
            self.cmd(op::CREATE_CONNECTION, &p);
        }
        Ok(())
    }

    /// It is `now` (milliseconds since an arbitrary start, never going back): what comes in or is
    /// asked for from here on begins at this time. Whoever slept says so before it hands on what
    /// woke it.
    pub fn at(&mut self, now: u64) {
        self.now = self.now.max(now);
    }

    /// [`Host::at`], and what is due by then is done.
    pub fn tick(&mut self, now: u64) {
        self.at(now);
        if let Some((opcode, t)) = self.tx.cmd_sent {
            if self.now - t >= CMD_MS {
                self.unanswered(opcode);
            }
        }
        if self.inquiry_later && self.scanning.is_some_and(|t| self.now - t >= TURN_MS) {
            // second turn: the LE scan ends, the inquiry runs alone
            self.inquiry_later = false;
            self.cmd(op::LE_SET_SCAN_ENABLE, &[0, 0]);
            self.cmd(op::INQUIRY, &[0x33, 0x8b, 0x9e, INQUIRY_LENGTH_LATE, 0]);
            self.discovery = (true, false);
        }
        if self.scanning.is_some_and(|t| self.now - t >= SCAN_MS) {
            self.scan(false);
        }
        if let Some((a, t)) = self.name_busy {
            if self.now - t >= NAME_MS {
                self.cmd(op::REMOTE_NAME_REQUEST_CANCEL, &a.bytes);
                self.name_done(Some(a));
            }
        }
        if let Some((a, w, t)) = self.want {
            let linked = self.connected(&a);
            if self.now - t >= CONNECT_MS && !linked {
                self.want = None;
                if w == Want::Pair || w == Want::Connect {
                    self.take_back();
                    self.up.push(Up::Paired {
                        addr: a,
                        reason: super::smp::reason::TIMEOUT,
                    });
                }
            }
        }
        self.link_timeouts();
        self.next_want();
        self.wait_for_paired();
    }

    /// The next waiting wish, once none runs; one that cannot start ends as a failed pairing.
    fn next_want(&mut self) {
        while self.want.is_none() {
            let Some((a, w)) = self.queued.pop_front() else {
                return;
            };
            if self.begin(a, w).is_err() && w == Want::Pair {
                let reason = super::smp::reason::UNSPECIFIED;
                self.up.push(Up::Paired { addr: a, reason });
            }
        }
    }

    /// When [`Host::tick`] has something to do next (ms on the clock it is given): an
    /// unanswered command, the turns of a scan, a name request, a connection or pairing that
    /// may time out, a controller to ask again. `None`: nothing is due - the stack thread can
    /// sleep until a packet or a wish comes (4.2b). What is due and past is done by a tick: a
    /// time that stayed would keep the thread running.
    pub fn next_due(&self) -> Option<u64> {
        let mut due: Vec<u64> = Vec::new();
        if let Some((_, t)) = self.tx.cmd_sent {
            due.push(t + CMD_MS);
        }
        if let Some(t) = self.scanning {
            if self.inquiry_later {
                due.push(t + TURN_MS);
            }
            due.push(t + SCAN_MS);
        }
        if let Some((_, t)) = self.name_busy {
            due.push(t + NAME_MS);
        }
        match self.want {
            // (one that has its link ends with the link or its pairing)
            Some((a, _, t)) if !self.connected(&a) => due.push(t + CONNECT_MS),
            None if !self.queued.is_empty() => due.push(self.now),
            _ => {}
        }
        due.extend(self.pause_ends());
        due.extend(
            self.links
                .iter()
                .filter_map(|l| l.pairing.map(|(_, since)| since + PAIR_MS)),
        );
        due.into_iter().min()
    }

    pub(crate) fn finish_want(&mut self, a: &Addr, reason: u8) {
        self.type_for = self.type_for.filter(|t| t.0 != *a);
        if let Some((w, kind, _)) = self.want {
            if w == *a {
                self.want = None;
                if kind == Want::Pair {
                    self.up.push(Up::Paired { addr: *a, reason });
                }
            }
        }
    }

    pub(crate) fn wants(&self, a: &Addr) -> Option<Want> {
        self.want.filter(|(w, _, _)| w == a).map(|(_, k, _)| k)
    }

    pub(crate) fn store_bond(&mut self, bond: Bond) {
        self.keys_changed();
        self.bonds.put(bond);
        self.up.push(Up::BondsChanged);
    }
}

fn advertising(name: &str) -> Vec<(u16, Vec<u8>)> {
    let n = &name.as_bytes()[..name.len().min(26)];
    let mut data = vec![0u8; 32];
    let rec = [&[2, 0x01, 0x06][..], &[n.len() as u8 + 1, 0x09], n].concat();
    data[0] = rec.len() as u8;
    data[1..1 + rec.len()].copy_from_slice(&rec);
    vec![
        (
            op::LE_SET_ADV_PARAMS,
            vec![0xA0, 0, 0xA0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 7, 0],
        ),
        (op::LE_SET_ADV_DATA, data),
        (op::LE_SET_ADV_ENABLE, vec![1]),
    ]
}
