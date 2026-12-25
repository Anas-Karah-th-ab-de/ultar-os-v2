//! The stack thread: owns the transport and the [`Host`], feeds it packets, wishes and
//! the time, saves bonds, hands input to the sink and leaves a snapshot for the service.
//!
//! Transports: Linux – the HCI user channel of the first controller; Ultar – the raw
//! HCI node of the first USB controller (`dev/ultar/hciN`, kernel right `bluetooth`).
//! Both in `ultar_hal_linux::bluetooth`; with neither the service says "no device".
//! Input sink: virtual devices through `uinput` (Linux `dev/uinput`, Ultar
//! `dev/ultar/uinput`, right `input_inject`).

use crate::stack::bonds::{Bonds, Kind};
use crate::stack::hci::Addr;
use crate::stack::hid::{InputEvent, InputKind, InputSink};
use crate::stack::host::{Cmd, Config, Host, Refusal, Up};
use crate::stack::smp::Ask;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
pub use ultar_hal_linux::bluetooth::{Wait, WakeHandle, Waker};

/// Questions waiting for the system dialog at most (more: refused).
pub const MAX_ASKS: usize = 4;
/// Packets taken from the controller in one round at most (a scan brings many).
pub const MAX_BURST: usize = 64;
/// Refused commands kept for the service's log at most.
pub const MAX_FAILURES: usize = 16;

/// Longest sleep of the stack thread when nothing is due (a safety net, not a poll: the
/// controller's packets and the service's wishes wake it at once).
pub const IDLE_MAX: Duration = Duration::from_secs(10);
/// How long a transport without its own way to wait for a wake waits at most.
pub const FALLBACK_WAIT: Duration = Duration::from_millis(50);

/// A way to the controller (H4 packets).
pub trait Transport: Send {
    /// One packet, waiting at most `timeout`; `None` if none came.
    fn read(&mut self, timeout: Duration) -> std::io::Result<Option<Vec<u8>>>;
    /// One packet out.
    fn write(&mut self, packet: &[u8]) -> std::io::Result<()>;
    /// One packet or a wake of `waker`, waiting at most `timeout` (`None`: without end). The
    /// real transports wait on both at once; this default (test transports) looks at the wake
    /// and waits for a packet at most [`FALLBACK_WAIT`].
    fn read_or_wake(&mut self, timeout: Option<Duration>, waker: &Waker) -> std::io::Result<Wait> {
        if waker.take() {
            return Ok(Wait::Woken);
        }
        let wait = timeout.unwrap_or(FALLBACK_WAIT).min(FALLBACK_WAIT);
        Ok(match self.read(wait)? {
            Some(p) => Wait::Packet(p),
            None => Wait::Timeout,
        })
    }
}

/// How long the stack thread may sleep at `now` (ms): until the host's next due time, at most
/// [`IDLE_MAX`].
pub fn sleep_for(next_due: Option<u64>, now: u64) -> Duration {
    next_due
        .map(|d| Duration::from_millis(d.saturating_sub(now)))
        .unwrap_or(IDLE_MAX)
        .min(IDLE_MAX)
}

/// The Linux HCI user channel.
pub struct UserChannel(ultar_hal_linux::bluetooth::UserChannel);

impl Transport for UserChannel {
    fn read(&mut self, timeout: Duration) -> std::io::Result<Option<Vec<u8>>> {
        self.0.read(timeout)
    }
    fn read_or_wake(&mut self, timeout: Option<Duration>, waker: &Waker) -> std::io::Result<Wait> {
        self.0.read_or_wake(waker, timeout)
    }
    fn write(&mut self, packet: &[u8]) -> std::io::Result<()> {
        self.0.write(packet)
    }
}

/// The raw HCI node of the Ultar kernel.
pub struct RawNode(ultar_hal_linux::bluetooth::RawNode);

impl Transport for RawNode {
    fn read(&mut self, timeout: Duration) -> std::io::Result<Option<Vec<u8>>> {
        self.0.read(timeout)
    }
    fn read_or_wake(&mut self, timeout: Option<Duration>, waker: &Waker) -> std::io::Result<Wait> {
        self.0.read_or_wake(waker, timeout)
    }
    fn write(&mut self, packet: &[u8]) -> std::io::Result<()> {
        self.0.write(packet)
    }
}

/// Whether the kernel shows a controller at all ([`open`] may still fail: another program has it).
pub fn present(root: &Path) -> bool {
    use ultar_hal_linux::bluetooth as bt;
    !bt::controllers(root).is_empty() || !bt::ultar_nodes(root).is_empty()
}

/// The first controller's transport, if the kernel offers one: the Linux user channel,
/// else the first Ultar node that opens.
pub fn open(root: &Path) -> Option<Box<dyn Transport>> {
    use ultar_hal_linux::bluetooth as bt;
    if let Some(&dev) = bt::controllers(root).first() {
        if let Ok(ch) = bt::UserChannel::open(dev) {
            return Some(Box::new(UserChannel(ch)));
        }
    }
    bt::ultar_nodes(root)
        .iter()
        .find_map(|p| bt::RawNode::open(p).ok())
        .map(|n| Box::new(RawNode(n)) as Box<dyn Transport>)
}

/// A question for the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    /// Token for the answer.
    pub token: u32,
    /// Device.
    pub addr: Addr,
    /// Its name.
    pub name: String,
    /// Its kind.
    pub kind: Kind,
    /// What to ask.
    pub ask: Ask,
}

/// One device in the snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceView {
    /// Address.
    pub addr: Addr,
    /// Name.
    pub name: String,
    /// Kind.
    pub kind: Kind,
    /// RSSI.
    pub rssi: Option<i8>,
    /// LE.
    pub le: bool,
    /// Bonded.
    pub paired: bool,
    /// Connected.
    pub connected: bool,
    /// Input devices registered from it.
    pub input: bool,
    /// Battery level the connected device reported (percent; LE HID, 4.2d).
    pub battery: Option<u8>,
}

/// What the service reads.
#[derive(Clone, Debug, Default)]
pub struct Shared {
    /// The thread runs and the controller is set up.
    pub ready: bool,
    /// The thread ended (transport gone).
    pub ended: bool,
    /// Scanning.
    pub scanning: bool,
    /// Devices (bonded first).
    pub devices: Vec<DeviceView>,
    /// Questions not yet handed to the dialog.
    pub questions: VecDeque<Question>,
    /// Ended pairings (address, reason; 0 = paired).
    pub results: VecDeque<(Addr, u8)>,
    /// Counts every change of [`Shared::devices`] (found, renamed, RSSI, paired, connected):
    /// the service publishes it so that lists follow a scan while it runs.
    pub revision: u32,
    /// Commands the controller refused (opcode, status), not yet logged.
    pub failures: VecDeque<(u16, u8)>,
    /// Controller (HCI version, manufacturer), once read.
    pub version: Option<(u8, u16)>,
}

type Request = (Cmd, Sender<Result<(), Refusal>>);

/// The handle of the stack thread.
pub struct Stack {
    tx: Sender<Request>,
    wake: WakeHandle,
    /// The snapshot.
    pub shared: Arc<Mutex<Shared>>,
}

impl Stack {
    /// Starts the thread on a transport; bonds are kept in `bonds_file`.
    pub fn spawn(
        t: Box<dyn Transport>,
        bonds_file: PathBuf,
        sink: Box<dyn InputSink>,
        cfg: Config,
    ) -> Option<Self> {
        let (tx, rx) = channel();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let s2 = shared.clone();
        let waker = Waker::new().ok()?;
        let wake = waker.handle();
        std::thread::Builder::new()
            .name("bt-stack".into())
            .stack_size(256 * 1024)
            .spawn(move || run(t, bonds_file, sink, cfg, rx, waker, s2))
            .ok()?;
        Some(Self { tx, wake, shared })
    }

    /// A wish; the host's answer within 2 s (else `NotReady`).
    pub fn command(&self, c: Cmd) -> Result<(), Refusal> {
        let (rtx, rrx) = channel();
        self.tx.send((c, rtx)).map_err(|_| Refusal::NotReady)?;
        self.wake.wake();
        rrx.recv_timeout(Duration::from_secs(2))
            .unwrap_or(Err(Refusal::NotReady))
    }

    /// A copy of the snapshot.
    pub fn snapshot(&self) -> Shared {
        self.shared.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// Takes the waiting questions and ended pairings.
    pub fn take_news(&self) -> (Vec<Question>, Vec<(Addr, u8)>) {
        match self.shared.lock() {
            Ok(mut s) => (
                s.questions.drain(..).collect(),
                s.results.drain(..).collect(),
            ),
            Err(_) => (vec![], vec![]),
        }
    }

    /// Takes the refused commands not yet logged.
    pub fn take_failures(&self) -> Vec<(u16, u8)> {
        match self.shared.lock() {
            Ok(mut s) => s.failures.drain(..).collect(),
            Err(_) => vec![],
        }
    }
}

fn run(
    mut t: Box<dyn Transport>,
    bonds_file: PathBuf,
    mut sink: Box<dyn InputSink>,
    cfg: Config,
    rx: Receiver<Request>,
    waker: Waker,
    shared: Arc<Mutex<Shared>>,
) {
    let start = Instant::now();
    let mut host = Host::new(cfg, Bonds::load(&bonds_file));
    let mut inputs: Vec<u32> = Vec::new();
    loop {
        for p in host.take_out() {
            if t.write(&p).is_err() {
                return end(&shared, &mut sink, &inputs);
            }
        }
        // Sleep until a packet, a wish or the host's next due time (4.2b: no 50 ms poll), then
        // take what else is there without waiting.
        let now = start.elapsed().as_millis() as u64;
        match t.read_or_wake(Some(sleep_for(host.next_due(), now)), &waker) {
            Ok(Wait::Packet(p)) => {
                host.packet(&p);
                for _ in 1..MAX_BURST {
                    match t.read(Duration::ZERO) {
                        Ok(Some(p)) => host.packet(&p),
                        Ok(None) => break,
                        Err(_) => return end(&shared, &mut sink, &inputs),
                    }
                }
            }
            Ok(Wait::Woken | Wait::Timeout) => {}
            Err(_) => return end(&shared, &mut sink, &inputs),
        }

        while let Ok((c, reply)) = rx.try_recv() {
            let _ = reply.send(host.command(c));
        }
        host.tick(start.elapsed().as_millis() as u64);
        let ups = host.take_up();
        let changed = !ups.is_empty();
        for u in ups {
            handle(u, &host, &bonds_file, sink.as_mut(), &mut inputs, &shared);
        }
        if changed {
            publish(&host, &inputs, &shared);
        }
    }
}

fn handle(
    u: Up,
    host: &Host,
    file: &Path,
    sink: &mut dyn InputSink,
    inputs: &mut Vec<u32>,
    shared: &Mutex<Shared>,
) {
    let Ok(mut s) = shared.lock() else { return };
    match u {
        Up::Ready(ok) => s.ready = ok,
        Up::BondsChanged => {
            let _ = host.bonds.save(file);
        }
        Up::Ask {
            token,
            addr,
            name,
            ask,
        } => {
            if s.questions.len() < MAX_ASKS {
                let kind = host
                    .devices
                    .get(&addr)
                    .map(|d| d.kind())
                    .unwrap_or(Kind::Other);
                s.questions.push_back(Question {
                    token,
                    addr,
                    name,
                    kind,
                    ask,
                });
            }
        }
        Up::Paired { addr, reason } => {
            s.results.push_back((addr, reason));
            while s.results.len() > 8 {
                s.results.pop_front();
            }
        }
        Up::InputAdded { id, kind, name } => {
            sink.added(id, kind, &name);
            inputs.push(id);
        }
        Up::Input { id, events } => sink.events(id, &events),
        Up::InputRemoved { id } => {
            sink.removed(id);
            inputs.retain(|&i| i != id);
        }
        Up::Failed { opcode, status } => {
            let seen = s.failures.iter().any(|f| f.0 == opcode);
            if !seen && s.failures.len() < MAX_FAILURES {
                s.failures.push_back((opcode, status));
            }
        }
        Up::Changed => {}
    }
}

fn publish(host: &Host, inputs: &[u32], shared: &Mutex<Shared>) {
    let mut list: Vec<DeviceView> = host
        .bonds
        .list
        .iter()
        .rev()
        .map(|b| {
            let d = host.devices.get(&b.addr);
            DeviceView {
                addr: b.addr,
                name: b.name.clone(),
                kind: b.kind,
                rssi: d.and_then(|d| d.rssi),
                le: b.le,
                paired: true,
                connected: host.connected(&b.addr),
                input: host.connected(&b.addr) && !inputs.is_empty() && host.input_from(&b.addr),
                battery: host.battery(&b.addr),
            }
        })
        .collect();
    let strangers = host.devices.values();
    let strangers = strangers.filter(|d| host.bonds.find(&d.addr).is_none());
    let mut found: Vec<_> = strangers.collect();
    found.sort_by_key(|d| std::cmp::Reverse(d.found.unwrap_or(i8::MIN)));
    list.extend(found.iter().map(|d| DeviceView {
        addr: d.addr,
        name: d.name.clone(),
        kind: d.kind(),
        rssi: d.rssi,
        le: d.le,
        paired: false,
        connected: host.connected(&d.addr),
        input: false,
        battery: host.battery(&d.addr),
    }));
    if let Ok(mut s) = shared.lock() {
        if s.devices != list {
            s.devices = list;
            s.revision = s.revision.wrapping_add(1);
        }
        s.scanning = host.is_scanning();
        s.ready = host.is_ready();
        s.version = host.version;
    }
}

fn end(shared: &Mutex<Shared>, sink: &mut Box<dyn InputSink>, inputs: &[u32]) {
    for &id in inputs {
        sink.removed(id);
    }
    if let Ok(mut s) = shared.lock() {
        s.ready = false;
        s.ended = true;
    }
}

/// Input: one uinput device per Bluetooth keyboard / mouse.
pub struct Uinput {
    root: PathBuf,
    devs: Vec<(u32, ultar_hal_linux::uinput::VirtualInput)>,
}

impl Uinput {
    /// Devices are created below `root` (`dev/uinput` on Linux, `dev/ultar/uinput` on
    /// the Ultar kernel).
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            devs: Vec::new(),
        }
    }

    /// Number of devices created.
    pub fn len(&self) -> usize {
        self.devs.len()
    }

    /// No device created.
    pub fn is_empty(&self) -> bool {
        self.devs.is_empty()
    }
}

impl InputSink for Uinput {
    fn added(&mut self, id: u32, kind: InputKind, name: &str) {
        use ultar_hal_linux::uinput::{Shape, VirtualInput};
        let shape = if kind == InputKind::Keyboard {
            Shape::Keyboard
        } else {
            Shape::Mouse
        };
        let Some(node) = ultar_hal_linux::uinput::node(&self.root) else {
            return;
        };
        if let Ok(d) = VirtualInput::create_at(&node, shape, name) {
            self.devs.push((id, d));
        }
    }
    fn events(&mut self, id: u32, events: &[InputEvent]) {
        if let Some((_, d)) = self.devs.iter_mut().find(|(i, _)| *i == id) {
            let ev: Vec<(u16, u16, i32)> =
                events.iter().map(|e| (e.kind, e.code, e.value)).collect();
            let _ = d.send(&ev);
        }
    }
    fn removed(&mut self, id: u32) {
        // Dropping the device destroys it; the kernel releases keys still held.
        self.devs.retain(|(i, _)| *i != id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stack::link::Link;

    /// The level `bluetooth.devices` answers for the first device of the snapshot.
    fn on_the_bus(shared: &Mutex<Shared>) -> Option<u8> {
        let first = shared.lock().unwrap().devices[0].clone();
        crate::service::device(first).battery_percent
    }

    #[test]
    fn the_battery_level_reaches_the_bus_and_every_change_is_announced() {
        let mut host = Host::new(Config::default(), Bonds::default());
        let addr = Addr::public([1, 2, 3, 4, 5, 6]);
        host.bonds.put(crate::stack::bonds::Bond {
            addr,
            le: true,
            key: [7; 16],
            key_type: 4,
            authenticated: true,
            irk: None,
            name: "Keyboard".into(),
            kind: Kind::Keyboard,
        });
        let mut link = Link::new(0x40, addr, addr, true, true);
        link.encrypted = true;
        host.links.push(link);
        let shared = Mutex::new(Shared::default());
        publish(&host, &[], &shared);
        assert_eq!(on_the_bus(&shared), None, "not told yet");
        let before = shared.lock().unwrap().revision;
        host.links[0].battery = Some(41);
        publish(&host, &[], &shared);
        assert_eq!(on_the_bus(&shared), Some(41));
        assert_eq!(
            shared.lock().unwrap().revision,
            before + 1,
            "lists ask again"
        );
        publish(&host, &[], &shared);
        assert_eq!(
            shared.lock().unwrap().revision,
            before + 1,
            "nothing changed"
        );
        host.links.clear();
        publish(&host, &[], &shared);
        assert_eq!(on_the_bus(&shared), None, "gone with the connection");
    }
}
