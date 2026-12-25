//! The stack thread: owns the transport and the [`Host`], feeds it packets, wishes and
//! the time, saves bonds, hands input to the sink and leaves a snapshot for the service.
//!
//! Transports: Linux – the HCI user channel of the first controller; Ultar – the raw
//! HCI node of the first USB controller (`dev/ultar/hciN`, kernel right `bluetooth`).
//! Both in `ultar_hal_linux::bluetooth`; with neither the service says "no device".
//! Input sink: virtual devices through `uinput` (Linux `dev/uinput`, Ultar
//! `dev/ultar/uinput`, right `input_inject`).

use crate::stack::bonds::Kind;
use crate::stack::hci::Addr;
use crate::stack::hid::{InputEvent, InputKind, InputSink};
use crate::stack::host::{Cmd, Config, Refusal};
use crate::stack::smp::Ask;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use thread::Thread;
pub use ultar_hal_linux::bluetooth::{Wait, WakeHandle, Waker};

mod thread;

/// Questions waiting for the system dialog at most (more: refused).
pub const MAX_ASKS: usize = 4;
/// Packets taken from the controller in one round at most (a scan brings many).
pub const MAX_BURST: usize = 64;
/// Refused commands kept for the service's log at most.
pub const MAX_FAILURES: usize = 16;

/// Longest sleep of the stack thread when nothing is due (a safety net, not a poll: the
/// controller's packets and the service's wishes wake it at once). The Ultar kernel looks at a
/// wait again after 1, 3, 7, 15 … s by itself: ten seconds each time were 24 wake-ups a minute.
pub const IDLE_MAX: Duration = Duration::from_secs(60);
/// The service is told of a first change at once and of the further ones together, this long (ms)
/// after: a scan changes the snapshot many times a second.
pub const TELL_EVERY: u64 = 500;

/// A way to the controller (H4 packets).
pub trait Transport: Send {
    /// One packet, waiting at most `timeout`; `None` if none came.
    fn read(&mut self, timeout: Duration) -> std::io::Result<Option<Vec<u8>>>;
    /// One packet out.
    fn write(&mut self, packet: &[u8]) -> std::io::Result<()>;
    /// One packet or a wake of `waker`, waiting at most `timeout` (`None`: without end) for both
    /// at once. Without a default: until 25.12.2026 there was one that looked every 50 ms, and the
    /// transport that brings the firmware had it without anybody noticing (4.2b).
    fn read_or_wake(&mut self, timeout: Option<Duration>, waker: &Waker) -> std::io::Result<Wait>;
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
    /// The controller refused or did not answer: it cannot be used.
    pub unusable: bool,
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

/// The handle of the stack thread. Let go, the thread silences the controller and ends.
pub struct Stack {
    tx: Option<Sender<Request>>,
    wake: WakeHandle,
    /// The snapshot.
    pub shared: Arc<Mutex<Shared>>,
}

impl Drop for Stack {
    fn drop(&mut self) {
        self.tx = None;
        self.wake.wake();
    }
}

impl Stack {
    /// Starts the thread on a transport; bonds are kept in `bonds_file`. `tell` is called on the
    /// thread when there is something new in the snapshot, at most every [`TELL_EVERY`].
    pub fn spawn(
        t: Box<dyn Transport>,
        bonds_file: PathBuf,
        sink: Box<dyn InputSink>,
        cfg: Config,
        tell: Box<dyn Fn() + Send>,
    ) -> Option<Self> {
        let (tx, rx) = channel();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let waker = Waker::new().ok()?;
        let wake = waker.handle();
        let thread = Thread::new(t, bonds_file, sink, (rx, waker), shared.clone(), tell);
        std::thread::Builder::new()
            .name("bt-stack".into())
            .stack_size(256 * 1024)
            .spawn(move || thread.run(cfg))
            .ok()?;
        let tx = Some(tx);
        Some(Self { tx, wake, shared })
    }

    /// A wish; the host's answer within 2 s (else `NotReady`).
    pub fn command(&self, c: Cmd) -> Result<(), Refusal> {
        let (rtx, rrx) = channel();
        let tx = self.tx.as_ref().ok_or(Refusal::NotReady)?;
        tx.send((c, rtx)).map_err(|_| Refusal::NotReady)?;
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
    use super::thread::publish;
    use super::*;
    use crate::stack::bonds::Bonds;
    use crate::stack::host::Host;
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
