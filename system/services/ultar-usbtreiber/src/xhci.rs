//! The xHCI host controller driven through the device handle: reset, rings, the event ring woken by
//! the controller's message interrupt, commands and control transfers. The register sequence is the
//! kernel driver's (`gen_xhci.rs` `probe`); every event passes `Event::valid` before it is used.

use crate::arena::{Arena, Ring, PAGE};
use std::collections::VecDeque;
use std::io;
use std::time::{Duration, Instant};
use ultar_hal_pci::{Device, Registers};
use ultar_usbtreiber::{trb, Event};

/// Events kept for a waiting command or transfer.
const PENDING_MAX: usize = 64;
/// Most scratchpad pages a controller may ask for.
const SCRATCH_MAX: u32 = 64;

fn err(what: &str) -> io::Error {
    io::Error::other(what.to_owned())
}

pub struct Controller<'a> {
    pub dev: &'a Device,
    m: Registers,
    pub a: Arena<'a>,
    at: Offsets,
    /// Bytes of one context (32 or 64).
    pub ctx: usize,
    pub max_slots: u32,
    pub ports: u32,
    pub dcbaa: usize,
    cmd: Ring,
    ev: EventRing,
    pending: VecDeque<Event>,
    /// Transfer events of report endpoints and ports that changed, for the device layer.
    pub reports: VecDeque<Event>,
    pub changed: Vec<u32>,
    pub dropped: u64,
    /// Commands in a row that got no answer at all.
    silent: u32,
}

/// Offsets of the operational registers, the runtime registers and the doorbells in BAR 0.
struct Offsets {
    op: usize,
    rt: usize,
    db: usize,
}

/// Commands without an answer (a second each) after which the controller counts as dead.
const SILENT_MAX: u32 = 2;

/// The event ring: its page, the next entry to read and the cycle bit that marks a new one.
struct EventRing {
    page: usize,
    idx: usize,
    cycle: u32,
}

/// Capability registers: `(operational, runtime, doorbells, HCSPARAMS1, HCSPARAMS2, HCCPARAMS1)`.
fn layout(dev: &Device) -> io::Result<(usize, usize, usize, u32, u32, u32)> {
    let cap = dev.map_bar(0, 0, PAGE)?;
    let r = |o| cap.read32(o).unwrap_or(u32::MAX);
    if r(0) == u32::MAX {
        return Err(err("geraet antwortet nicht (BAR0 liest 0xffffffff)"));
    }
    Ok((
        (r(0) & 0xff) as usize,
        (r(0x18) & !0x1f) as usize,
        (r(0x14) & !3) as usize,
        r(4),
        r(8),
        r(0x10),
    ))
}

/// Takes the controller from the firmware (extended capability 1), page by page: the list may lie
/// anywhere in the BAR, also behind a page the kernel keeps (MSI-X table).
fn take_from_firmware(dev: &Device, hcc1: u32) {
    let mut x = ((hcc1 >> 16) as usize) << 2;
    for _ in 0..32 {
        if x == 0 {
            return;
        }
        let Ok(page) = dev.map_bar(0, (x & !(PAGE - 1)) as u64, PAGE) else {
            return;
        };
        let o = x & (PAGE - 1);
        let Some(v) = page.read32(o) else { return };
        if v & 0xff == 1 && o + 8 <= PAGE {
            page.write32(o, v | 1 << 24);
            let end = Instant::now() + Duration::from_secs(1);
            while page.read32(o).unwrap_or(0) & 1 << 16 != 0 && Instant::now() < end {
                std::hint::spin_loop();
            }
            page.write32(o + 4, page.read32(o + 4).unwrap_or(0) & 0xffff_e000);
        }
        let next = ((v >> 8) & 0xff) as usize;
        x = if next == 0 { 0 } else { x + (next << 2) };
    }
}

impl<'a> Controller<'a> {
    fn r(&self, o: usize) -> u32 {
        self.m.read32(o).unwrap_or(u32::MAX)
    }
    fn w(&self, o: usize, v: u32) {
        self.m.write32(o, v);
    }
    fn w64(&self, o: usize, v: u64) {
        self.w(o, v as u32);
        self.w(o + 4, (v >> 32) as u32);
    }

    pub fn until(&self, ms: u64, mut f: impl FnMut(&Self) -> bool) -> bool {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            if f(self) {
                return true;
            }
            std::hint::spin_loop();
        }
        f(self)
    }

    /// Binds nothing itself: `dev` is bound. Resets the controller and starts it with interrupts.
    pub fn open(dev: &'a Device) -> io::Result<Controller<'a>> {
        dev.set_command(dev.config_read(0x04, 2)? as u16 | 0b110)?;
        let (op, rt, db, hcs1, hcs2, hcc1) = layout(dev)?;
        let (max_slots, ports) = ((hcs1 & 0xff).min(32), hcs1 >> 24);
        take_from_firmware(dev, hcc1);
        // registers up to the last doorbell, the interrupter and the last port
        let end = (db + 4 * (max_slots as usize + 1))
            .max(rt + 0x40)
            .max(op + 0x400 + ports as usize * 0x10);
        let m = dev.map_bar(0, 0, end.div_ceil(PAGE) * PAGE)?;
        let mut a = Arena::new(dev)?;
        let (dcbaa, cmd, ev) = (a.page()?, Ring::new(&mut a)?, a.page()?);
        let ctx = if hcc1 & 4 != 0 { 64 } else { 32 };
        let mut c = Controller {
            dev,
            m,
            a,
            at: Offsets { op, rt, db },
            ctx,
            max_slots,
            ports,
            dcbaa,
            cmd,
            ev: EventRing {
                page: ev,
                idx: 0,
                cycle: 1,
            },
            pending: VecDeque::new(),
            reports: VecDeque::new(),
            changed: Vec::new(),
            dropped: 0,
            silent: 0,
        };
        c.reset()?;
        c.memory(hcs2)?;
        c.start(hcc1)?;
        Ok(c)
    }

    fn reset(&self) -> io::Result<()> {
        self.w(self.at.op, self.r(self.at.op) & !1);
        self.until(100, |c| c.r(c.at.op + 4) & 1 != 0);
        self.w(self.at.op, 2);
        if !self.until(1000, |c| {
            c.r(c.at.op) & 2 == 0 && c.r(c.at.op + 4) & 1 << 11 == 0
        }) {
            return Err(err("ruecksetzen haengt"));
        }
        Ok(())
    }

    /// Slots, device context array, scratchpad, command ring, event ring with one segment.
    fn memory(&mut self, hcs2: u32) -> io::Result<()> {
        self.w(self.at.op + 0x38, self.max_slots);
        let scratch = (hcs2 >> 27) & 0x1f | ((hcs2 >> 21) & 0x1f) << 5;
        if scratch > SCRATCH_MAX {
            return Err(err("controller verlangt zu viele scratchpad-seiten"));
        }
        if scratch > 0 {
            let list = self.a.page()?;
            for i in 0..scratch as usize {
                let p = self.a.page()?;
                self.a.w64(list + i * 8, self.a.addr(p));
            }
            self.a.w64(self.dcbaa, self.a.addr(list));
        }
        self.w64(self.at.op + 0x30, self.a.addr(self.dcbaa));
        self.w64(self.at.op + 0x18, self.a.addr(self.cmd.page) | 1);
        let erst = self.a.page()?;
        self.a.w64(erst, self.a.addr(self.ev.page));
        self.a.w32(erst + 8, trb::RING as u32);
        let ir = self.at.rt + 0x20;
        self.w(ir + 8, 1);
        self.w64(ir + 0x18, self.a.addr(self.ev.page));
        self.w64(ir + 0x10, self.a.addr(erst));
        Ok(())
    }

    /// One message interrupt (at most 4000 a second), run, power for the ports.
    fn start(&mut self, hcc1: u32) -> io::Result<()> {
        self.dev.interrupts(1)?;
        let ir = self.at.rt + 0x20;
        self.w(ir + 4, 1000);
        self.w(ir, self.r(ir) | 3);
        self.w(self.at.op, 1 | 1 << 2);
        if !self.until(1000, |c| c.r(c.at.op + 4) & 1 == 0) {
            return Err(err("controller startet nicht"));
        }
        if hcc1 & 8 != 0 {
            for p in 1..=self.ports {
                let sc = self.portsc(p);
                if sc & 1 << 9 == 0 {
                    self.set_portsc(p, ultar_usbtreiber::port_keep(sc) | 1 << 9);
                }
            }
        }
        std::thread::sleep(Duration::from_millis(300));
        Ok(())
    }

    pub fn portsc(&self, port: u32) -> u32 {
        self.r(self.at.op + 0x400 + (port as usize).saturating_sub(1) * 0x10)
    }
    pub fn set_portsc(&self, port: u32, v: u32) {
        self.w(
            self.at.op + 0x400 + (port as usize).saturating_sub(1) * 0x10,
            v,
        );
    }
    pub fn doorbell(&self, slot: u32, target: u32) {
        self.w(self.at.db + slot as usize * 4, target);
    }
    /// Whether the controller is still there and running (no host system error, not halted) and
    /// answers commands. A running controller answers every command, also with an error; one whose
    /// events no longer arrive (its rings are broken) looks fine in its registers for ever.
    pub fn alive(&self) -> bool {
        let sts = self.r(self.at.op + 4);
        sts != u32::MAX && sts & (1 | 1 << 2) == 0 && self.silent < SILENT_MAX
    }

    /// After a transfer that got no answer: asks the controller itself (No Op commands). The device
    /// alone may be the broken part; [`Controller::alive`] says which of the two it was.
    pub fn probe(&mut self, is_report: &dyn Fn(u32, u32) -> bool) {
        for _ in 0..SILENT_MAX {
            if self
                .command(is_report, 0, trb::NOOP_COMMAND << 10)
                .is_some()
            {
                return;
            }
        }
    }

    /// Acknowledges the interrupt (status and interrupter) so that the next event raises a new one.
    pub fn acknowledge(&self) {
        self.w(self.at.op + 4, 1 << 3);
        let ir = self.at.rt + 0x20;
        self.w(ir, self.r(ir) | 3);
    }

    fn next_event(&mut self) -> Option<Event> {
        let at = self.ev.page + self.ev.idx * 16;
        let control = self.a.r32(at + 12);
        if control & 1 != self.ev.cycle {
            return None;
        }
        let e = Event {
            param: self.a.r32(at) as u64 | (self.a.r32(at + 4) as u64) << 32,
            status: self.a.r32(at + 8),
            control,
        };
        self.ev.idx += 1;
        if self.ev.idx == trb::RING {
            self.ev.idx = 0;
            self.ev.cycle ^= 1;
        }
        self.w64(
            self.at.rt + 0x20 + 0x18,
            self.a.addr(self.ev.page + self.ev.idx * 16) | 8,
        );
        Some(e)
    }

    /// Sorts the controller's events: reports of the endpoints `is_report` knows and port changes for
    /// the device layer, the rest for whoever waits. At most one ring per call.
    pub fn pump(&mut self, is_report: &dyn Fn(u32, u32) -> bool) {
        for _ in 0..trb::RING {
            let Some(e) = self.next_event() else { break };
            if !e.valid(self.max_slots, self.ports) {
                self.dropped += 1;
                continue;
            }
            let queue = match e.typ() {
                trb::EV_PORT => {
                    if !self.changed.contains(&e.port()) {
                        self.changed.push(e.port());
                    }
                    continue;
                }
                trb::EV_TRANSFER if is_report(e.slot(), e.ep()) => &mut self.reports,
                _ => &mut self.pending,
            };
            if queue.len() >= PENDING_MAX {
                queue.pop_front();
                self.dropped += 1;
            }
            queue.push_back(e);
        }
    }

    /// Moves the transfer events waiting for nobody that `is_report` now knows to the reports (an
    /// endpoint whose device was out of the list while a command ran).
    pub fn reclaim(&mut self, is_report: &dyn Fn(u32, u32) -> bool) {
        let (mine, rest) = self
            .pending
            .drain(..)
            .partition(|e| e.typ() == trb::EV_TRANSFER && is_report(e.slot(), e.ep()));
        self.pending = rest;
        let mine: VecDeque<Event> = mine;
        self.reports.extend(mine);
    }

    pub(crate) fn wait_for(
        &mut self,
        is_report: &dyn Fn(u32, u32) -> bool,
        f: impl Fn(&Event) -> bool,
        ms: u64,
    ) -> Option<Event> {
        let end = Instant::now() + Duration::from_millis(ms);
        loop {
            self.pump(is_report);
            if let Some(i) = self.pending.iter().position(&f) {
                return self.pending.remove(i);
            }
            if Instant::now() > end {
                return None;
            }
            std::hint::spin_loop();
        }
    }

    /// One command; the event of its completion if it succeeded.
    pub fn command(
        &mut self,
        is_report: &dyn Fn(u32, u32) -> bool,
        param: u64,
        control: u32,
    ) -> Option<Event> {
        let at = self.cmd.push(&self.a, (param, 0, control));
        self.doorbell(0, 0);
        let e = self.wait_for(
            is_report,
            |e| e.typ() == trb::EV_COMMAND && e.param == at,
            1000,
        );
        self.silent = if e.is_some() { 0 } else { self.silent + 1 };
        e.filter(|e| e.code() == 1)
    }

    /// A control transfer on endpoint 0 of `slot` over `ring`; `buf`: arena offset of the data page.
    /// Returns the bytes transferred.
    pub fn control(
        &mut self,
        is_report: &dyn Fn(u32, u32) -> bool,
        slot: u32,
        ring: &mut Ring,
        req: (u8, u8, u16, u16, u16),
        buf: usize,
    ) -> Option<usize> {
        let (rt, request, value, index, len) = req;
        let len = len.min(PAGE as u16);
        let input = rt & 0x80 != 0;
        ring.push(&self.a, trb::setup(rt, request, value, index, len));
        if len > 0 {
            ring.push(&self.a, trb::data(self.a.addr(buf), len, input));
        }
        let st = ring.push(&self.a, trb::status(len, input));
        self.doorbell(slot, 1);
        let e = self.wait_for(
            is_report,
            |e| {
                e.typ() == trb::EV_TRANSFER
                    && e.slot() == slot
                    && e.ep() == 1
                    && (e.param == st || !e.ok())
            },
            2000,
        )?;
        if e.code() == 6 {
            self.reset_endpoint(is_report, slot, 1, ring);
            return None;
        }
        e.ok()
            .then(|| (len as usize).saturating_sub(e.left() as usize))
    }

    /// Reset Endpoint, then Set TR Dequeue Pointer behind what was queued.
    pub fn reset_endpoint(
        &mut self,
        is_report: &dyn Fn(u32, u32) -> bool,
        slot: u32,
        dci: u32,
        ring: &Ring,
    ) {
        self.command(is_report, 0, 14 << 10 | dci << 16 | slot << 24);
        let deq = ring.dequeue(&self.a);
        self.command(is_report, deq, 16 << 10 | dci << 16 | slot << 24);
    }

    /// Stops the controller (the kernel resets the device when the handle goes).
    pub fn stop(&self) {
        self.w(self.at.op, self.r(self.at.op) & !(1 | 1 << 2));
    }
}
