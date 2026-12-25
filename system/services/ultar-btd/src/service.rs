//! The Bluetooth service: radio state and switch, and the host stack behind the bus.

use crate::runner::{self, DeviceView, Question, Stack, Uinput};
use crate::stack::bonds::Kind;
use crate::stack::hci::Addr;
use crate::stack::host::{Cmd, Config, Refusal};
use crate::stack::smp::Ask;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use ultar_bus::messages::bluetooth::{
    BluetoothState, BtOutcome, BtReply, Connect, Device, DeviceKind, Devices, DevicesReply,
    Disconnect, Forget, Pair, PairConfirm, PairConfirmReply, PairPhase, PairQuestion, Pairing,
    Scan, Set, SERVICE,
};
use ultar_bus::messages::sysdialog::CALL_TIMEOUT_MS;
use ultar_bus::{Call, ErrorCode, IncomingRequest};
use ultar_hal::HalError;
use ultar_hal_linux::rfkill::{RadioKind, Rfkill};
use ultar_service::log::{Level, Record};
use ultar_svckit::{store, Bus, Service};

/// How often the service looks by itself: for a controller to try again. What changes is told by
/// the stack and by the kernel's radio switches (4.2b: every 500 ms until 25.12.2026).
pub const LOOK: Duration = Duration::from_secs(10);
/// A controller that could not be opened is not tried again before this.
pub const RETRY: Duration = Duration::from_secs(5);

/// What is kept across restarts.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Saved {
    /// Radio wanted on.
    pub on: bool,
}

/// The Bluetooth service.
pub struct BtService {
    rfkill: Rfkill,
    root: PathBuf,
    state_file: PathBuf,
    bonds_file: PathBuf,
    saved: Option<Saved>,
    last: Option<BluetoothState>,
    stack: Option<Stack>,
    next_try: Option<Instant>,
    pairing: Option<Pairing>,
    version_logged: bool,
}

/// A device of the snapshot as the bus names it; the battery level only while the device is
/// connected (an old level says nothing).
pub(crate) fn device(d: DeviceView) -> Device {
    Device {
        id: d.addr.text(),
        name: d.name,
        connected: d.connected,
        battery_percent: d.battery.filter(|_| d.connected).map(|b| b.min(100)),
        paired: d.paired,
        kind: kind(d.kind),
        rssi: d.rssi,
        le: d.le,
        input: d.input,
        audio_unsupported: d.kind == Kind::Audio,
    }
}

fn kind(k: Kind) -> DeviceKind {
    match k {
        Kind::Keyboard => DeviceKind::Keyboard,
        Kind::Mouse => DeviceKind::Mouse,
        Kind::Combo => DeviceKind::Combo,
        Kind::Audio => DeviceKind::Audio,
        Kind::Phone => DeviceKind::Phone,
        Kind::Computer => DeviceKind::Computer,
        Kind::Other => DeviceKind::Other,
    }
}

fn refusal(r: Refusal) -> BtOutcome {
    match r {
        Refusal::NotReady => BtOutcome::NoDevice,
        Refusal::Unknown => BtOutcome::UnknownDevice,
        Refusal::Busy => BtOutcome::Busy,
        Refusal::Unsupported => BtOutcome::Unsupported,
    }
}

impl BtService {
    /// A service reading the kernel below `root`, keeping its wish and bonds below `state_dir`.
    pub fn new(root: PathBuf, state_dir: PathBuf) -> Self {
        let state_file = state_dir.join("bluetooth");
        Self {
            rfkill: Rfkill::new(&root),
            root,
            saved: store::load(&state_file).ok(),
            state_file,
            bonds_file: state_dir.join("bonds"),
            last: None,
            stack: None,
            next_try: None,
            pairing: None,
            version_logged: false,
        }
    }

    fn ready(&self) -> bool {
        self.stack.as_ref().is_some_and(|s| s.snapshot().ready)
    }

    /// The state as the kernel and the stack show it now.
    pub fn read(&self) -> BluetoothState {
        let radios: Vec<_> = self
            .rfkill
            .radios()
            .into_iter()
            .filter(|r| r.kind == RadioKind::Bluetooth)
            .collect();
        let snap = self
            .stack
            .as_ref()
            .map(|s| s.snapshot())
            .unwrap_or_default();
        let present = !radios.is_empty() || snap.ready;
        BluetoothState {
            present,
            on: present && radios.iter().all(|r| !r.soft && !r.hard),
            switch_off: radios.iter().any(|r| r.hard),
            connected: snap.devices.iter().filter(|d| d.connected).count().min(255) as u8,
            devices_supported: snap.ready,
            scanning: snap.scanning,
            pairing: self.pairing.clone(),
            found: snap
                .devices
                .iter()
                .filter(|d| !d.paired)
                .count()
                .min(usize::from(u16::MAX)) as u16,
            devices_revision: snap.revision,
        }
    }

    /// Switches the radio.
    pub fn set(&mut self, on: bool) -> BtOutcome {
        let now = self.read();
        if !now.present {
            return BtOutcome::NoDevice;
        }
        if on && now.switch_off {
            return BtOutcome::SwitchOff;
        }
        match self.rfkill.set(RadioKind::Bluetooth, !on) {
            Ok(()) => {
                self.saved = Some(Saved { on });
                self.next_try = None;
                BtOutcome::Done
            }
            Err(HalError::NotSupported) => BtOutcome::NoDevice,
            Err(_) => BtOutcome::Failed,
        }
    }

    /// There is a radio or a controller here.
    fn there(&self) -> bool {
        let radio = |r: &ultar_hal_linux::rfkill::Radio| r.kind == RadioKind::Bluetooth;
        self.rfkill.radios().iter().any(radio) || runner::present(&self.root)
    }

    fn publish(&mut self, bus: &Bus<'_, Self>) {
        let now = self.read();
        if self.last.as_ref() != Some(&now) {
            bus.retain(&now);
            self.last = Some(now);
        }
    }

    /// Opens the controller when the radio may be on and none is open.
    fn keep_stack(&mut self, bus: &Bus<'_, Self>) {
        if self.stack.as_ref().is_some_and(|s| s.snapshot().ended) {
            self.stack = None;
            self.version_logged = false;
            bus.log(Record::new(Level::Warn, "btd.controller_gone"));
        }
        let wanted = self.saved.is_none_or(|s| s.on);
        if self.stack.is_some() || !wanted || self.next_try.is_some_and(|t| Instant::now() < t) {
            return;
        }
        self.next_try = Some(Instant::now() + RETRY);
        let Some(t) = runner::open(&self.root) else {
            return;
        };
        let sink = Box::new(Uinput::new(self.root.clone()));
        // an Intel controller gets its firmware first (files of linux-firmware below /lib/firmware)
        let t = Box::new(crate::intel::WithFirmware::new(
            t,
            self.root.join("lib/firmware"),
        ));
        let poster = bus.poster();
        let tell = Box::new(move || {
            poster.post(Box::new(|svc: &mut Self, bus: &Bus<'_, Self>| svc.look(bus)));
        });
        self.stack = Stack::spawn(t, self.bonds_file.clone(), sink, Config::default(), tell);
        if self.stack.is_some() {
            bus.log(Record::new(Level::Info, "btd.controller_open"));
        }
    }

    /// Something changed, or it is time to try the controller again.
    fn look(&mut self, bus: &Bus<'_, Self>) {
        self.keep_stack(bus);
        self.news(bus);
        self.publish(bus);
    }

    fn news(&mut self, bus: &Bus<'_, Self>) {
        let Some(stack) = self.stack.as_ref() else {
            return;
        };
        for (opcode, status) in stack.take_failures() {
            bus.log(
                Record::new(Level::Warn, "btd.hci_refused")
                    .count("opcode", u64::from(opcode))
                    .count("status", u64::from(status)),
            );
        }
        if let Some((hci, maker)) = stack.snapshot().version.filter(|_| !self.version_logged) {
            self.version_logged = true;
            bus.log(
                Record::new(Level::Info, "btd.controller")
                    .count("hci_version", u64::from(hci))
                    .count("manufacturer", u64::from(maker)),
            );
        }
        let (questions, results) = stack.take_news();
        for (addr, reason) in results {
            let id = addr.text();
            if self
                .pairing
                .as_ref()
                .is_some_and(|p| p.id == id || p.phase == PairPhase::Running)
            {
                let phase = if reason == 0 {
                    PairPhase::Paired
                } else {
                    PairPhase::Failed
                };
                self.pairing = Some(Pairing { id, phase });
                bus.log(match reason {
                    0 => Record::new(Level::Info, "btd.paired"),
                    _ => Record::new(Level::Info, "btd.pair_failed")
                        .count("reason", u64::from(reason)),
                });
            }
        }
        for q in questions {
            self.ask(q, bus);
        }
    }

    /// Hands a question to the system dialog on a helper; no answer = no. For
    /// [`Ask::Type`] the number the person entered goes back to the stack.
    fn ask(&mut self, q: Question, bus: &Bus<'_, Self>) {
        let question = match q.ask {
            Ask::Consent => PairQuestion::Consent,
            Ask::Compare(n) => PairQuestion::Compare(n),
            Ask::Show(n) => PairQuestion::Show(n),
            Ask::Type => PairQuestion::Type,
        };
        let typing = question == PairQuestion::Type;
        let call = PairConfirm {
            device_name: q.name,
            address: q.addr.text(),
            kind: kind(q.kind),
            question,
        };
        let token = q.token;
        let started = bus.later(move |client| {
            let reply = client
                .call(&call, Duration::from_millis(CALL_TIMEOUT_MS))
                .ok();
            Box::new(move |svc: &mut BtService, _bus: &Bus<'_, BtService>| {
                svc.replied(token, typing, reply)
            })
        });
        if !started {
            self.answer(token, false);
        }
    }

    /// The dialog's answer: a number entered (six digits at most) or yes/no.
    fn replied(&mut self, token: u32, typing: bool, reply: Option<PairConfirmReply>) {
        let passkey = reply.filter(|r| r.accept).and_then(|r| r.passkey);
        match (typing, passkey) {
            (true, Some(passkey)) if passkey < 1_000_000 => {
                if let Some(s) = self.stack.as_ref() {
                    let _ = s.command(Cmd::Typed { token, passkey });
                }
            }
            (true, _) => self.answer(token, false),
            (false, _) => self.answer(token, reply.is_some_and(|r| r.accept)),
        }
    }

    fn answer(&mut self, token: u32, accept: bool) {
        if let Some(s) = self.stack.as_ref() {
            let _ = s.command(Cmd::Answer { token, accept });
        }
    }

    fn device_call(&mut self, id: &str, make: impl FnOnce(Addr) -> Cmd) -> BtOutcome {
        let Some(stack) = self.stack.as_ref() else {
            return BtOutcome::NoDevice;
        };
        let Some(addr) = Addr::parse(id) else {
            return BtOutcome::UnknownDevice;
        };
        let cmd = make(addr);
        let audio = stack
            .snapshot()
            .devices
            .iter()
            .any(|d| d.addr == addr && d.kind == Kind::Audio);
        if audio && matches!(cmd, Cmd::Pair(_) | Cmd::Connect(_)) {
            return BtOutcome::Unsupported;
        }
        match stack.command(cmd) {
            Ok(()) => {
                if matches!(cmd, Cmd::Pair(_)) {
                    self.pairing = Some(Pairing {
                        id: addr.text(),
                        phase: PairPhase::Running,
                    });
                }
                BtOutcome::Done
            }
            Err(r) => refusal(r),
        }
    }

    fn devices(&self) -> DevicesReply {
        let Some(stack) = self.stack.as_ref().filter(|_| self.ready()) else {
            return DevicesReply {
                outcome: BtOutcome::NoDevice,
                devices: Vec::new(),
            };
        };
        let devices = stack.snapshot().devices.into_iter().map(device).collect();
        DevicesReply {
            outcome: BtOutcome::Done,
            devices,
        }
    }

    fn change(&mut self, request: &IncomingRequest, bus: &Bus<'_, Self>) -> Result<BtOutcome, ()> {
        let m = request.method();
        Ok(if m == Set::METHOD {
            let c = request.decode::<Set>().map_err(|_| ())?;
            let outcome = self.set(c.on);
            if let Some(saved) = self.saved {
                if store::save(&self.state_file, &saved).is_err() {
                    bus.log(Record::new(Level::Warn, "btd.not_saved"));
                }
            }
            outcome
        } else if m == Scan::METHOD {
            let c = request.decode::<Scan>().map_err(|_| ())?;
            match self.stack.as_ref() {
                Some(s) => s
                    .command(Cmd::Scan(c.on))
                    .map(|_| BtOutcome::Done)
                    .unwrap_or_else(refusal),
                None => BtOutcome::NoDevice,
            }
        } else if m == Pair::METHOD {
            let c = request.decode::<Pair>().map_err(|_| ())?;
            self.device_call(&c.id, Cmd::Pair)
        } else if m == Connect::METHOD {
            let c = request.decode::<Connect>().map_err(|_| ())?;
            self.device_call(&c.id, Cmd::Connect)
        } else if m == Disconnect::METHOD {
            let c = request.decode::<Disconnect>().map_err(|_| ())?;
            self.device_call(&c.id, Cmd::Disconnect)
        } else {
            let c = request.decode::<Forget>().map_err(|_| ())?;
            self.device_call(&c.id, Cmd::Forget)
        })
    }
}

impl Service for BtService {
    fn name(&self) -> &'static str {
        SERVICE
    }

    fn tick_every(&self) -> Option<Duration> {
        Some(LOOK)
    }

    fn start(&mut self, bus: &Bus<'_, Self>) {
        if let Some(saved) = self.saved {
            let _ = self.set(saved.on);
        }
        let poster = bus.poster();
        self.rfkill.follow(move || {
            poster.post(Box::new(|svc: &mut Self, bus: &Bus<'_, Self>| svc.look(bus)))
        });
        self.keep_stack(bus);
        self.publish(bus);
    }

    fn request(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        let m = request.method();
        if m == Devices::METHOD {
            let reply = self.devices();
            let _ = request.respond::<Devices>(|_| Ok(reply));
            return;
        }
        let known = [
            Set::METHOD,
            Scan::METHOD,
            Pair::METHOD,
            Connect::METHOD,
            Disconnect::METHOD,
            Forget::METHOD,
        ];
        if !known.contains(&m) {
            let _ = request.fail(ErrorCode::UnknownMethod);
            return;
        }
        match self.change(&request, bus) {
            Ok(outcome) => {
                let _ = request.reply(&BtReply { outcome });
                self.look(bus);
            }
            Err(()) => {
                let _ = request.fail(ErrorCode::BadPayload);
            }
        }
    }

    fn tick(&mut self, bus: &Bus<'_, Self>) {
        self.look(bus);
    }

    /// The controller is open (devices connect to it by themselves), or there is one that is
    /// wanted on. Without a controller, or switched off, there is nothing to keep: a call, or
    /// a controller that is put in, starts the service again.
    fn in_use(&self) -> bool {
        self.stack.is_some() || (self.saved.is_none_or(|s| s.on) && self.there())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(root: &std::path::Path, path: &str, value: &str) {
        let p = root.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, value).unwrap();
    }

    #[test]
    fn radio_switch_and_absence() {
        let root = std::env::temp_dir().join(format!("btd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mut none = BtService::new(root.clone(), root.clone());
        assert_eq!(none.read(), BluetoothState::default());
        assert_eq!(none.set(true), BtOutcome::NoDevice);
        assert_eq!(none.devices().outcome, BtOutcome::NoDevice);
        assert_eq!(
            none.device_call("11:22:33:44:55:66", Cmd::Pair),
            BtOutcome::NoDevice
        );
        put(&root, "sys/class/rfkill/rfkill3/type", "bluetooth");
        put(&root, "sys/class/rfkill/rfkill3/soft", "0");
        put(&root, "sys/class/rfkill/rfkill3/hard", "0");
        let mut bt = BtService::new(root.clone(), root.clone());
        assert!(bt.read().present && bt.read().on && !bt.read().devices_supported);
        assert_eq!(bt.set(false), BtOutcome::NoDevice, "no control device");
        put(&root, "dev/rfkill", "");
        assert_eq!(bt.set(false), BtOutcome::Done);
        assert_eq!(
            std::fs::read(root.join("dev/rfkill")).unwrap(),
            [0, 0, 0, 0, 2, 3, 1, 0]
        );
        put(&root, "sys/class/rfkill/rfkill3/hard", "1");
        assert_eq!(bt.set(true), BtOutcome::SwitchOff);
        let _ = std::fs::remove_dir_all(&root);
    }
}
