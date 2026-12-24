//! The device behind the displays: its control queue and its answers.
//!
//! Two ways to give a command. [`Device::run`] waits for the answer (a mode change, the EDID): seldom, never in an
//! interrupt. [`Device::send`] does not: a frame is handed over command by command, and [`Device::answers`] takes what
//! came back – from the device's interrupt, and from the next look in case that was lost. Each chain of two descriptors
//! has its own place for request and answer, named by its first descriptor.

use super::super::virtio::{Buf, Queue, Transport};
use super::irq;
use crate::driver::Result;
use crate::mem::PAGE;
use crate::pci::PciDev;
use core::fmt;
use core::ptr::{read_volatile, write_volatile};
use spin::Mutex;

/// Feature bit: the device answers `GET_EDID`.
pub(super) const F_EDID: u64 = 1 << 1;
const CTRL_QUEUE: u16 = 0;
/// Descriptors: every command takes two.
const QUEUE_LEN: u16 = 64;
pub(super) const SCANOUTS_MAX: u32 = 16;

/// `struct virtio_gpu_ctrl_hdr`: type, flags, fence id, context id, ring index + padding.
pub(super) const HDR: usize = 24;
/// A place for a request (the longest is 56 bytes) and for an answer without data, one for each chain of the queue.
const REQUEST: usize = 64;
const ANSWER: usize = 32;
/// Behind them in the two pages: the request and the answer of [`Device::run`].
const OWN_REQUEST: usize = QUEUE_LEN as usize / 2 * REQUEST;
const OWN_ANSWER: usize = QUEUE_LEN as usize / 2 * ANSWER;
const RESP_OK_NODATA: u32 = 0x1100;

/// Longest wait for the answer to one command, and for those to a frame.
const TIMEOUT_MS: u64 = 250;
const FRAME_MS: u64 = 1000;

/// Device configuration: events_read, events_clear, num_scanouts (u32 each).
const CFG_EVENTS_READ: u64 = 0;
const CFG_EVENTS_CLEAR: u64 = 4;
const CFG_NUM_SCANOUTS: u64 = 8;
const EVENT_DISPLAY: u32 = 1;

/// The two command pages: they outlive a failed start or a later rebind.
static KEPT: Mutex<Option<u64>> = Mutex::new(None);

/// Why a command did not do what was asked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Fault {
    /// No answer in time, or an answer to something else: the device has to be started again.
    Timeout,
    Stray,
    /// It went silent earlier.
    Stopped,
    /// The device answered with this type instead of the expected one (0x12xx: its error codes).
    Refused(u32),
    /// The answer is shorter than its type needs (bytes written).
    Short(u32),
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Fault::Timeout => write!(f, "no answer in time"),
            Fault::Stray => write!(f, "answer to another request"),
            Fault::Stopped => write!(f, "device silent after an earlier fault"),
            Fault::Refused(kind) => write!(f, "device answered {kind:#06x}"),
            Fault::Short(n) => write!(f, "answer of {n} bytes is too short"),
        }
    }
}

pub(super) type Answer<T> = core::result::Result<T, Fault>;

/// A request being written.
pub(super) struct Request {
    base: u64,
}

impl Request {
    pub(super) fn put(&self, at: usize, value: u32) {
        debug_assert!(at + 4 <= REQUEST);
        // SAFETY: `base` is a request's place in the request page of this driver; `at` stays inside it (constants).
        unsafe { write_volatile((self.base + at as u64) as *mut u32, value) }
    }

    pub(super) fn put64(&self, at: usize, value: u64) {
        self.put(at, value as u32);
        self.put(at + 4, (value >> 32) as u32);
    }

    pub(super) fn put_rect(&self, at: usize, (x, y): (u32, u32), (width, height): (u32, u32)) {
        [x, y, width, height].into_iter().enumerate().for_each(|(i, v)| self.put(at + 4 * i, v));
    }

    /// Header and fixed part zeroed, of type `kind`.
    fn of(base: u64, kind: u32) -> Request {
        // SAFETY: the `REQUEST` bytes of one place in the request page; the device holds no chain that names it.
        unsafe { core::ptr::write_bytes(base as *mut u8, 0, REQUEST) };
        let r = Request { base };
        r.put(0, kind);
        r
    }
}

pub(super) struct Device {
    transport: Transport,
    ctrl: Queue,
    /// One page each for requests and for the device's answers.
    requests: u64,
    responses: u64,
    features: u64,
    pub(super) scanouts: u32,
    /// Commands of a frame that are not answered yet, and since when (ms).
    open: u16,
    since: u64,
    /// One of them was refused.
    pub(super) refused: Option<Fault>,
    /// It gave no answer in time: nothing is sent any more until it is started again.
    pub(super) stopped: bool,
}

impl Device {
    /// Negotiates and sets the queue up.
    pub(super) fn start(d: &PciDev, transport: Transport) -> Result<Device> {
        let features = transport.negotiate(F_EDID)?;
        irq::set_up(d, &transport, CTRL_QUEUE);
        let ctrl = transport.queue(CTRL_QUEUE, QUEUE_LEN)?;
        if ctrl.size < 8 {
            return Err("control queue too short".into());
        }
        let mut kept = KEPT.lock();
        if kept.is_none() {
            *kept = crate::iommu::dma_alloc(transport.dma, 2);
        }
        let requests = kept.ok_or("no memory for the command pages")?;
        let scanouts = if transport.device == 0 { 1 } else { transport.dev_r32(CFG_NUM_SCANOUTS).clamp(1, SCANOUTS_MAX) };
        transport.ready();
        Ok(Device { transport, ctrl, requests, responses: requests + PAGE, features, scanouts, open: 0, since: 0, refused: None, stopped: false })
    }

    /// The same device after a reset, with the queue in its old pages.
    pub(super) fn again(&mut self) -> Result<()> {
        if !self.transport.reset() {
            return Err("reset not confirmed".into());
        }
        self.transport.negotiate(self.features)?;
        irq::again(&self.transport, CTRL_QUEUE);
        self.transport.again(&mut self.ctrl)?;
        self.transport.ready();
        (self.open, self.refused, self.stopped) = (0, None, false);
        Ok(())
    }

    /// Gives the queue's pages back; only after a confirmed reset.
    pub(super) fn free(&self) {
        self.ctrl.free();
    }

    pub(super) fn dma(&self) -> crate::iommu::DmaDev {
        self.transport.dma
    }

    pub(super) fn has(&self, feature: u64) -> bool {
        self.features & feature != 0
    }

    /// The device's "display changed" event since the last call.
    pub(super) fn display_event(&self) -> bool {
        if self.transport.device == 0 || self.transport.dev_r32(CFG_EVENTS_READ) & EVENT_DISPLAY == 0 {
            return false;
        }
        // SAFETY: `events_clear` of the device configuration in an identity-mapped BAR.
        unsafe { write_volatile((self.transport.device + CFG_EVENTS_CLEAR) as *mut u32, EVENT_DISPLAY) };
        true
    }

    fn response(&self, at: usize) -> u32 {
        debug_assert!(at + 4 <= PAGE as usize);
        // SAFETY: `responses` is a page owned by this driver; `at` stays inside it (constants).
        unsafe { read_volatile((self.responses + at as u64) as *const u32) }
    }

    /// A word of the answer to the last [`Device::run`].
    pub(super) fn get(&self, at: usize) -> u32 {
        self.response(OWN_ANSWER + at)
    }

    /// `out.len()` bytes of that answer from `at` on.
    pub(super) fn copy(&self, at: usize, out: &mut [u8]) {
        debug_assert!(OWN_ANSWER + at + out.len() <= PAGE as usize);
        // SAFETY: inside the response page (checked above, constants and a length clamped by the caller).
        unsafe { core::ptr::copy_nonoverlapping((self.responses + (OWN_ANSWER + at) as u64) as *const u8, out.as_mut_ptr(), out.len()) };
    }

    /// A request for [`Device::run`].
    pub(super) fn begin(&self, kind: u32) -> Request {
        Request::of(self.requests + OWN_REQUEST as u64, kind)
    }

    /// Whether the answer of type `kind` with `written` bytes is the one wanted.
    fn check(kind: u32, written: u32, want: u32, len: usize) -> Answer<()> {
        match () {
            () if kind != want => Err(Fault::Refused(kind)),
            () if (written as usize) < len => Err(Fault::Short(written)),
            () => Ok(()),
        }
    }

    /// Sends the request of `request_len` bytes and waits for an answer of type `want` with at
    /// least `answer_len` bytes.
    pub(super) fn run(&mut self, request_len: usize, answer_len: usize, want: u32) -> Answer<()> {
        self.settle()?;
        let (request, response) = (self.requests + OWN_REQUEST as u64, self.responses + OWN_ANSWER as u64);
        // SAFETY: the header of the own answer in the response page; the device holds no chain (`settle`).
        unsafe { core::ptr::write_bytes(response as *mut u8, 0, HDR) };
        let head = self.ctrl.submit(&[
            Buf { addr: request, len: request_len as u32, write: false },
            Buf { addr: response, len: answer_len as u32, write: true },
        ]);
        self.ctrl.kick();
        match self.ctrl.wait(TIMEOUT_MS) {
            // a late answer would be taken for the next request's: no further requests
            None => self.stop(Fault::Timeout),
            Some((id, _)) if id != head => self.stop(Fault::Stray),
            Some((_, written)) => Self::check(self.get(0), written, want, answer_len),
        }
    }

    pub(super) fn run_plain(&mut self, request_len: usize) -> Answer<()> {
        self.run(request_len, HDR, RESP_OK_NODATA)
    }

    fn stop(&mut self, fault: Fault) -> Answer<()> {
        self.stopped = true;
        Err(fault)
    }

    /// Commands [`Device::send`] takes now.
    pub(super) fn room(&self) -> usize {
        ((self.ctrl.size / 2).saturating_sub(self.open)) as usize
    }

    /// The request of the next [`Device::send`].
    pub(super) fn next(&self, kind: u32) -> Request {
        Request::of(self.requests + (self.ctrl.next() as usize / 2 * REQUEST) as u64, kind)
    }

    /// Hands over the request written after [`Device::next`], `len` bytes, without waiting; [`Device::kick`] tells the device.
    pub(super) fn send(&mut self, len: usize) {
        let place = self.ctrl.next() as usize / 2;
        let response = self.responses + (place * ANSWER) as u64;
        // SAFETY: this chain's place in the response page; the device holds no chain that names it.
        unsafe { core::ptr::write_bytes(response as *mut u8, 0, HDR) };
        self.ctrl.submit(&[
            Buf { addr: self.requests + (place * REQUEST) as u64, len: len as u32, write: false },
            Buf { addr: response, len: HDR as u32, write: true },
        ]);
        if self.open == 0 {
            self.since = crate::arch::uptime_ms();
        }
        self.open += 1;
    }

    pub(super) fn kick(&self) {
        if self.open > 0 {
            self.ctrl.kick();
        }
    }

    /// Takes the answers that are there.
    pub(super) fn answers(&mut self) {
        while self.open > 0 {
            let Some((id, written)) = self.ctrl.poll() else { return };
            self.open -= 1;
            let kind = self.response(id as usize / 2 * ANSWER);
            if let Err(e) = Self::check(kind, written, RESP_OK_NODATA, HDR) {
                self.refused.get_or_insert(e);
            }
        }
    }

    /// Whether a frame is still on its way. Too long: the device is silent.
    pub(super) fn busy(&mut self) -> Answer<bool> {
        if self.stopped {
            return Err(Fault::Stopped);
        }
        if self.open > 0 && crate::arch::uptime_ms() > self.since + FRAME_MS {
            return self.stop(Fault::Timeout).map(|()| true);
        }
        Ok(self.open > 0)
    }

    /// Waits for the answers to a frame that is on its way.
    fn settle(&mut self) -> Answer<()> {
        while self.busy()? {
            self.answers();
            crate::arch::pause();
        }
        Ok(())
    }
}
