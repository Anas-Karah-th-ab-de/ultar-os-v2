//! The network side: devices announce themselves in the local network, connect to each
//! other and open the encrypted channel. Everything that happens is reported as a
//! [`NetEvent`]; while the mesh is off no socket is open.

use crate::device;
use crate::relay::{Halves, Login, Relay};
use crate::room::{Room, Seat};
use crate::secure::{self, Keys, Sender};
use crate::ways::{notice_loss, Turns};
use crate::wire::Frame;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Port of the announcements (UDP) and, by default, of the channels (TCP).
pub const PORT: u16 = 47_810;
/// How often a device announces itself.
pub const ANNOUNCE_EVERY: Duration = Duration::from_secs(2);
const CONNECT_TIME: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(300);
/// A channel that has stood this long is not the twin of a dial under way now
/// (`Runtime::handle` keeps one of two twins).
const SETTLED: Duration = Duration::from_secs(1);
/// Channels being opened at a time at most, and with one address: anybody in the local network can
/// connect and say nothing, or announce devices that are none, and each takes a thread.
const OPENING: usize = 16;
const OPENING_WITH_ONE: usize = 4;

/// Where a device announces itself.
#[derive(Clone, Copy, Debug)]
pub struct Announcing {
    /// UDP port it listens on for the announcements of others.
    pub port: u16,
    /// Where its own announcements go.
    pub to: SocketAddr,
}

impl Announcing {
    /// Announcements to everybody in each network this device is in, on `port`.
    pub fn broadcast(port: u16) -> Self {
        Self {
            port,
            to: SocketAddr::from((Ipv4Addr::BROADCAST, port)),
        }
    }
}

/// What happened on the network.
pub enum NetEvent {
    /// A channel to `peer` is open.
    Up {
        /// The device (id derived from the key it proved).
        peer: String,
        /// Its static public key.
        key: Vec<u8>,
        /// Number of this channel.
        link: u64,
        /// This device opened the channel (it dialed); `false`: the other one did.
        initiator: bool,
        /// Sends frames to it.
        sender: Sender,
        /// The channel's handshake hash ([`secure::Channel::hash`]).
        hash: [u8; 32],
        /// The channel runs through the relay (not in the local network).
        relayed: bool,
    },
    /// A frame arrived on channel `link`.
    Frame {
        /// The device.
        peer: String,
        /// The channel.
        link: u64,
        /// The frame.
        frame: Frame,
        /// Its seat among those that wait.
        seat: Seat,
    },
    /// Channel `link` to `peer` ended.
    Down {
        /// The device.
        peer: String,
        /// The channel.
        link: u64,
    },
    /// A job this device ran for `peer` ended.
    Ran {
        /// Who asked ([`crate::compute::LOCAL`]: this device).
        peer: String,
        /// The job.
        id: String,
        /// Exit code.
        code: Option<i32>,
        /// What it printed.
        output: String,
    },
    /// A job of `peer` did not run: no cell could be built for it.
    Unrun {
        /// Who asked.
        peer: String,
        /// The job.
        id: String,
    },
    /// `peer`, met through the relay, is heard in the local network: may its channel move there?
    /// Answered with `true` when nothing runs over it that would end with it.
    Closer {
        /// The device.
        peer: String,
        /// Where the answer goes.
        answer: mpsc::Sender<bool>,
    },
}

#[derive(Serialize, Deserialize)]
struct Announce {
    mesh: u16,
    id: String,
    port: u16,
}

/// An open channel.
struct Standing {
    peer: String,
    link: u64,
    since: Instant,
    relayed: bool,
}

struct Shared {
    keys: Keys,
    id: String,
    events: mpsc::Sender<NetEvent>,
    stop: AtomicBool,
    links: AtomicU64,
    /// The open channels.
    linked: Mutex<Vec<Standing>>,
    /// Whose turn it is to dial.
    turns: Mutex<Turns>,
    /// Known addresses (`--peer`) with the device found there, once a channel was open.
    peers: Mutex<BTreeMap<SocketAddr, Option<String>>>,
    /// Known addresses with a dial or an open channel of this device right now.
    dialing: Mutex<BTreeSet<SocketAddr>>,
    /// The addresses channels are being opened with ([`Place`]).
    opening: Mutex<Vec<IpAddr>>,
    /// Room for the frames that wait for the service.
    room: Room,
}

/// One of the [`OPENING`] places; free again when it is dropped.
struct Place {
    shared: Arc<Shared>,
    with: IpAddr,
}

impl Place {
    fn take(shared: &Arc<Shared>, with: IpAddr) -> Option<Self> {
        let mut opening = shared.opening.lock().ok()?;
        let same = opening.iter().filter(|a| **a == with).count();
        if opening.len() >= OPENING || same >= OPENING_WITH_ONE {
            return None;
        }
        opening.push(with);
        let shared = shared.clone();
        Some(Self { shared, with })
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        if let Ok(mut opening) = self.shared.opening.lock() {
            if let Some(at) = opening.iter().position(|a| *a == self.with) {
                opening.swap_remove(at);
            }
        }
    }
}

/// The open sockets of a device.
pub struct Net {
    shared: Arc<Shared>,
    port: u16,
    relay: Option<Arc<Relay>>,
}

/// How a device is reached.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    /// No channel is open.
    None,
    /// Through the relay only.
    Relay,
    /// In the local network.
    Direct,
}

impl Shared {
    /// How `id` is reached now.
    fn way(&self, id: &str) -> Way {
        let Ok(linked) = self.linked.lock() else {
            return Way::Direct;
        };
        let mut way = Way::None;
        for channel in linked.iter().filter(|c| c.peer == id) {
            if !channel.relayed {
                return Way::Direct;
            }
            way = Way::Relay;
        }
        way
    }

    /// A channel to `id` is open.
    fn is_linked(&self, id: &str) -> bool {
        self.way(id) != Way::None
    }

    /// Whether this device dials `id`, which has no channel with it ([`Turns::mine`]).
    fn dials(&self, id: &str, relayed: bool) -> bool {
        let turns = self.turns.lock();
        turns.is_ok_and(|mut t| t.mine(&self.id, id, relayed, Instant::now()))
    }

    /// A channel at least as good as the one being opened stands to the device with this key (the
    /// local network goes before the relay). Noted for the known address `at` it was dialed at, so
    /// that address is not dialed again while the channel stands.
    fn stands(&self, key: &[u8], at: Option<SocketAddr>, relayed: bool) -> bool {
        let id = device::id_of(key);
        let as_good = |c: &Standing| relayed || !c.relayed;
        let settled = |c: &Standing| c.peer == id && c.since.elapsed() >= SETTLED && as_good(c);
        let stands = self.linked.lock().is_ok_and(|l| l.iter().any(settled));
        if let (Some(at), Ok(mut peers)) = (at, self.peers.lock()) {
            peers.insert(at, Some(id));
        }
        stands
    }
}

/// Opens a channel on `stream` (`at`: the known address it was dialed at; `place`: kept until the
/// channel is open) and runs it.
fn serve(
    shared: &Arc<Shared>,
    stream: TcpStream,
    initiator: bool,
    at: Option<SocketAddr>,
    place: Option<Place>,
) {
    notice_loss(&stream);
    let linked = |key: &[u8]| shared.stands(key, at, false);
    let opened = secure::open_new(stream, &shared.keys, initiator, &linked);
    drop(place);
    if let Ok(channel) = opened {
        run(shared, channel, initiator, at, false);
    }
}

fn serve_on(shared: &Arc<Shared>, halves: Halves, initiator: bool) {
    let linked = |key: &[u8]| shared.stands(key, None, true);
    if let Ok(channel) = secure::open_on(halves.0, halves.1, &shared.keys, initiator, &linked) {
        run(shared, channel, initiator, None, true);
    }
}

/// Runs an open channel until it ends; `at`: the known address it was dialed at, `relayed`: it
/// runs through the relay.
fn run(
    shared: &Arc<Shared>,
    channel: secure::Channel,
    initiator: bool,
    at: Option<SocketAddr>,
    relayed: bool,
) {
    let peer = device::id_of(&channel.remote);
    if peer == shared.id || shared.stop.load(Ordering::SeqCst) {
        channel.sender.close();
        return;
    }
    if let (Some(at), Ok(mut peers)) = (at, shared.peers.lock()) {
        peers.insert(at, Some(peer.clone()));
    }
    let link = shared.links.fetch_add(1, Ordering::SeqCst);
    if let Ok(mut linked) = shared.linked.lock() {
        linked.push(Standing {
            peer: peer.clone(),
            link,
            since: Instant::now(),
            relayed,
        });
    }
    if let Ok(mut turns) = shared.turns.lock() {
        turns.linked(&peer);
    }
    let up = NetEvent::Up {
        peer: peer.clone(),
        key: channel.remote,
        link,
        initiator,
        sender: channel.sender,
        hash: channel.hash,
        relayed,
    };
    let mut receiver = channel.receiver;
    let mut open = shared.events.send(up).is_ok();
    while open {
        let Some(frame) = receiver.receive() else {
            break;
        };
        let event = NetEvent::Frame {
            peer: peer.clone(),
            link,
            frame,
            seat: shared.room.seat(receiver.size()),
        };
        open = shared.events.send(event).is_ok();
    }
    if let Ok(mut linked) = shared.linked.lock() {
        linked.retain(|channel| channel.link != link);
    }
    let _ = shared.events.send(NetEvent::Down { peer, link });
}

fn spawn(work: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new().spawn(work);
}

fn accept(shared: Arc<Shared>, listener: TcpListener) {
    for stream in listener.incoming() {
        if shared.stop.load(Ordering::SeqCst) {
            break;
        }
        let Ok(stream) = stream else {
            continue;
        };
        let from = stream.peer_addr().ok();
        // (no place: the connection ends here, and a device tries again)
        if let Some(place) = from.and_then(|from| Place::take(&shared, from.ip())) {
            let shared = shared.clone();
            spawn(move || serve(&shared, stream, false, None, Some(place)));
        }
    }
}

fn dial(shared: &Arc<Shared>, addr: SocketAddr) {
    let Some(place) = Place::take(shared, addr.ip()) else {
        return;
    };
    let shared = shared.clone();
    spawn(move || {
        if let Ok(stream) = TcpStream::connect_timeout(&addr, CONNECT_TIME) {
            serve(&shared, stream, true, None, Some(place));
        }
    });
}

/// Dials a device in the local network that is met through the relay: its channel moves here,
/// unless something runs over it.
fn dial_closer(shared: &Arc<Shared>, addr: SocketAddr, peer: String) {
    let shared = shared.clone();
    spawn(move || {
        let Ok(stream) = TcpStream::connect_timeout(&addr, CONNECT_TIME) else {
            return;
        };
        let (answer, may) = mpsc::channel();
        let closer = NetEvent::Closer { peer, answer };
        let asked = shared.events.send(closer).is_ok();
        if asked && may.recv_timeout(CONNECT_TIME) == Ok(true) {
            serve(&shared, stream, true, None, None);
        }
    });
}

/// Dials a known address unless a dial or a channel of this device to it is under way;
/// the mark stays while the channel is open.
fn dial_known(shared: &Arc<Shared>, addr: SocketAddr) {
    let new = shared.dialing.lock().is_ok_and(|mut d| d.insert(addr));
    if !new {
        return;
    }
    let shared = shared.clone();
    spawn(move || {
        if let Ok(stream) = TcpStream::connect_timeout(&addr, CONNECT_TIME) {
            serve(&shared, stream, true, Some(addr), None);
        }
        if let Ok(mut dialing) = shared.dialing.lock() {
            dialing.remove(&addr);
        }
    });
}

/// Dials the known addresses again while no channel to the device there is open: the
/// other device may start later, a channel may end, and when both dial at once one of the
/// two channels is closed (`Runtime::handle`).
fn redial_known(shared: &Arc<Shared>) {
    while !shared.stop.load(Ordering::SeqCst) {
        std::thread::sleep(ANNOUNCE_EVERY);
        let peers: Vec<_> = match shared.peers.lock() {
            Ok(peers) => peers.iter().map(|(a, id)| (*a, id.clone())).collect(),
            Err(_) => return,
        };
        for (addr, id) in peers {
            let linked = id.is_some_and(|id| shared.is_linked(&id));
            if !linked && !shared.stop.load(Ordering::SeqCst) {
                dial_known(shared, addr);
            }
        }
    }
}

fn discover(shared: Arc<Shared>, socket: UdpSocket, announce_to: SocketAddr, port: u16) {
    let me = Announce {
        mesh: crate::wire::VERSION,
        id: shared.id.clone(),
        port,
    };
    let Ok(text) = serde_json::to_vec(&me) else {
        return;
    };
    let mut buffer = [0u8; 512];
    let mut waited = ANNOUNCE_EVERY;
    while !shared.stop.load(Ordering::SeqCst) {
        if waited >= ANNOUNCE_EVERY {
            for to in crate::announce::targets(announce_to) {
                let _ = socket.send_to(&text, to);
            }
            waited = Duration::ZERO;
        }
        waited += POLL;
        let Ok((n, from)) = socket.recv_from(&mut buffer) else {
            continue;
        };
        let Ok(other) = serde_json::from_slice::<Announce>(&buffer[..n]) else {
            continue;
        };
        if !device::is_id(&other.id) {
            continue;
        }
        let addr = SocketAddr::new(from.ip(), other.port);
        match shared.way(&other.id) {
            Way::None if shared.dials(&other.id, false) => dial(&shared, addr),
            Way::Relay if shared.id < other.id => {
                let turns = shared.turns.lock();
                if turns.is_ok_and(|mut t| t.closer(&other.id, Instant::now())) {
                    dial_closer(&shared, addr, other.id);
                }
            }
            _ => {}
        }
    }
}

/// Opens a channel to every device at the relay that is not linked yet, when it is this device's
/// turn ([`Turns::mine`], as in the local network).
fn relay_dial(shared: &Arc<Shared>, relay: &Arc<Relay>) {
    while !shared.stop.load(Ordering::SeqCst) {
        for key in relay.devices() {
            let id = device::id_of(&key);
            if !shared.is_linked(&id) && shared.dials(&id, true) {
                if let Some(halves) = relay.open(&key) {
                    let shared = shared.clone();
                    spawn(move || serve_on(&shared, halves, true));
                }
            }
        }
        std::thread::sleep(ANNOUNCE_EVERY);
    }
}

impl Net {
    /// Opens the channel port on `bind` (port 0: any) and, with `announce`, the
    /// announcement socket.
    pub fn start(
        keys: Keys,
        bind: SocketAddr,
        announce: Option<Announcing>,
        events: mpsc::Sender<NetEvent>,
    ) -> std::io::Result<Self> {
        let listener = TcpListener::bind(bind)?;
        let port = listener.local_addr()?.port();
        let shared = Arc::new(Shared {
            id: device::id_of(&keys.public),
            keys,
            events,
            stop: AtomicBool::new(false),
            links: AtomicU64::new(1),
            linked: Mutex::new(Vec::new()),
            turns: Mutex::default(),
            peers: Mutex::new(BTreeMap::new()),
            dialing: Mutex::new(BTreeSet::new()),
            opening: Mutex::default(),
            room: Room::default(),
        });
        let for_redial = shared.clone();
        spawn(move || redial_known(&for_redial));
        let for_accept = shared.clone();
        spawn(move || accept(for_accept, listener));
        if let Some(Announcing { port: udp, to }) = announce {
            let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, udp))?;
            socket.set_broadcast(true)?;
            socket.set_read_timeout(Some(POLL))?;
            let for_discovery = shared.clone();
            spawn(move || discover(for_discovery, socket, to, port));
        }
        Ok(Self {
            shared,
            port,
            relay: None,
        })
    }

    /// The TCP port the channels arrive on.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Connects to a device at a known address (networks without broadcast), and again
    /// whenever no channel to it is open.
    pub fn connect(&self, addr: SocketAddr) {
        if let Ok(mut peers) = self.shared.peers.lock() {
            peers.entry(addr).or_insert(None);
        }
        dial_known(&self.shared, addr);
    }

    /// Also reaches the account's devices in other networks through the relay.
    pub fn use_relay(&mut self, login: Login) {
        let (incoming, arriving) = mpsc::channel::<Halves>();
        let relay = Relay::start(login, self.shared.keys.public.clone(), incoming);
        let shared = self.shared.clone();
        spawn(move || {
            for halves in arriving {
                let shared = shared.clone();
                spawn(move || serve_on(&shared, halves, false));
            }
        });
        let (shared, dialer) = (self.shared.clone(), relay.clone());
        spawn(move || relay_dial(&shared, &dialer));
        self.relay = Some(relay);
    }

    /// Where the connection to the relay stands (`None`: no relay is used).
    pub fn relay_state(&self) -> Option<crate::relay::State> {
        self.relay.as_ref().map(|relay| relay.state())
    }

    /// Closes the sockets (the open channels are closed by their owner).
    pub fn stop(&self) {
        if let Some(relay) = &self.relay {
            relay.stop();
        }
        self.shared.stop.store(true, Ordering::SeqCst);
        // Wakes the accepting thread.
        let _ = TcpStream::connect_timeout(
            &SocketAddr::from((Ipv4Addr::LOCALHOST, self.port)),
            Duration::from_millis(200),
        );
    }
}

impl Drop for Net {
    fn drop(&mut self) {
        self.stop();
    }
}
