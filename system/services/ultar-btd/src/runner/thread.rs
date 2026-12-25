//! What the stack thread does: waits for packets, wishes and what is due, keeps the snapshot and
//! tells the service when it changed.

use super::{
    sleep_for, DeviceView, Question, Request, Shared, Transport, Wait, Waker, MAX_ASKS, MAX_BURST,
    MAX_FAILURES, TELL_EVERY,
};
use crate::stack::bonds::{Bonds, Kind};
use crate::stack::hci::{command, op};
use crate::stack::hid::InputSink;
use crate::stack::host::{Config, Host, Up};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What the service was told of and what still waits.
struct News {
    tell: Box<dyn Fn() + Send>,
    /// When it was told last (ms).
    told: Option<u64>,
    waits: bool,
}

impl News {
    fn due(&self) -> Option<u64> {
        let next = self.told.map_or(0, |t| t.saturating_add(TELL_EVERY));
        self.waits.then_some(next)
    }

    fn look(&mut self, now: u64) {
        if self.due().is_some_and(|d| d <= now) {
            (self.told, self.waits) = (Some(now), false);
            (self.tell)();
        }
    }
}

/// Why the stack thread ends.
enum Over {
    /// The transport is gone.
    Gone,
    /// Nobody holds the [`Stack`] any more.
    LetGo,
}

/// What the stack thread holds besides the host.
pub(super) struct Thread {
    t: Box<dyn Transport>,
    bonds_file: PathBuf,
    sink: Box<dyn InputSink>,
    inputs: Vec<u32>,
    rx: Receiver<Request>,
    waker: Waker,
    shared: Arc<Mutex<Shared>>,
    news: News,
    start: Instant,
}

impl Thread {
    pub(super) fn new(
        t: Box<dyn Transport>,
        bonds_file: PathBuf,
        sink: Box<dyn InputSink>,
        (rx, waker): (Receiver<Request>, Waker),
        shared: Arc<Mutex<Shared>>,
        tell: Box<dyn Fn() + Send>,
    ) -> Self {
        Self {
            t,
            bonds_file,
            sink,
            inputs: Vec::new(),
            rx,
            waker,
            shared,
            news: News {
                tell,
                told: None,
                waits: false,
            },
            start: Instant::now(),
        }
    }

    pub(super) fn run(mut self, cfg: Config) {
        // The first access may take seconds (an Intel controller gets its firmware). They are not
        // taken from the time the controller has to answer the first command.
        let _ = self.t.read(Duration::ZERO);
        self.start = Instant::now();
        let mut host = Host::new(cfg, Bonds::load(&self.bonds_file));
        let over = loop {
            if let Err(over) = self.round(&mut host) {
                break over;
            }
        };
        if matches!(over, Over::LetGo) {
            // no connection, no scan, nothing on the air from a controller nobody listens to
            let _ = self.t.write(&command(op::RESET, &[]));
        }
        // (who hears that it ended may open the controller again)
        drop(self.t);
        for &id in &self.inputs {
            self.sink.removed(id);
        }
        if let Ok(mut s) = self.shared.lock() {
            s.ready = false;
            s.ended = true;
        }
        (self.news.tell)();
    }

    fn now(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }

    /// What goes out, one wait, what came in.
    fn round(&mut self, host: &mut Host) -> Result<(), Over> {
        for p in host.take_out() {
            self.t.write(&p).map_err(|_| Over::Gone)?;
        }
        // Sleep until a packet, a wish or what is due next (4.2b: no poll), then take what else is
        // there without waiting.
        let due = host.next_due().into_iter().chain(self.news.due()).min();
        let wait = Some(sleep_for(due, self.now()));
        let came = self.t.read_or_wake(wait, &self.waker);
        host.at(self.now());
        if let Wait::Packet(p) = came.map_err(|_| Over::Gone)? {
            host.packet(&p);
            for _ in 1..MAX_BURST {
                match self.t.read(Duration::ZERO).map_err(|_| Over::Gone)? {
                    Some(p) => host.packet(&p),
                    None => break,
                }
            }
        }
        loop {
            match self.rx.try_recv() {
                Ok((c, reply)) => {
                    let _ = reply.send(host.command(c));
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Err(Over::LetGo),
            }
        }
        host.tick(self.now());
        self.pass_on(host);
        self.news.look(self.now());
        Ok(())
    }

    /// Hands on what the host has to say; the snapshot follows (not for a key press alone).
    fn pass_on(&mut self, host: &mut Host) {
        let mut shown = false;
        for u in host.take_up() {
            shown |= !matches!(u, Up::Input { .. });
            self.news.waits |= self.handle(u, host);
        }
        if shown {
            self.news.waits |= publish(host, &self.inputs, &self.shared);
        }
    }

    /// One thing the host says; `true`: the service has to look at it.
    fn handle(&mut self, u: Up, host: &Host) -> bool {
        let Ok(mut s) = self.shared.lock() else {
            return false;
        };
        match u {
            Up::Ready(ok) => (s.ready, s.unusable) = (ok, !ok),
            Up::BondsChanged => {
                let _ = host.bonds.save(&self.bonds_file);
                return false;
            }
            Up::Ask {
                token,
                addr,
                name,
                ask,
            } => {
                if s.questions.len() < MAX_ASKS {
                    let known = host.devices.get(&addr);
                    s.questions.push_back(Question {
                        token,
                        addr,
                        name,
                        kind: known.map_or(Kind::Other, |d| d.kind()),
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
                self.sink.added(id, kind, &name);
                self.inputs.push(id);
                return false;
            }
            Up::Input { id, events } => {
                self.sink.events(id, &events);
                return false;
            }
            Up::InputRemoved { id } => {
                self.sink.removed(id);
                self.inputs.retain(|&i| i != id);
                return false;
            }
            Up::Failed { opcode, status } => {
                let seen = s.failures.iter().any(|f| f.0 == opcode);
                if !seen && s.failures.len() < MAX_FAILURES {
                    s.failures.push_back((opcode, status));
                }
            }
            Up::Changed => return false,
        }
        true
    }
}

/// Brings the snapshot up to date; `true`: something in it changed.
pub(super) fn publish(host: &Host, inputs: &[u32], shared: &Mutex<Shared>) -> bool {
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
    let Ok(mut s) = shared.lock() else {
        return false;
    };
    let new = s.devices != list;
    if new {
        s.devices = list;
        s.revision = s.revision.wrapping_add(1);
    }
    let before = (s.scanning, s.ready, s.version);
    s.scanning = host.is_scanning();
    s.ready = host.is_ready();
    s.version = host.version;
    new || before != (s.scanning, s.ready, s.version)
}
