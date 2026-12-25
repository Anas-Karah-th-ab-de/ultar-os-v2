//! The control channel: reads and writes of configuration spaces as request and answer, hot plug
//! events on the side.
//!
//! [`Cfg`] is what the connection manager needs; [`Chan`] implements it over any [`Transport`]
//! (the host interface ring 0 in the kernel, the simulated fabric in the tests).

use crate::ctl::{Addr, ErrorCode, Frame, Packet, Space, MAX_DWORDS};
use crate::error::{Error, Result};
use crate::route::Route;
use alloc::collections::VecDeque;
use alloc::vec::Vec;

/// Moves frames to and from the routers.
pub trait Transport {
    /// Queues a frame for sending.
    fn send(&mut self, f: &Frame) -> Result<()>;
    /// The next received frame, if any.
    fn recv(&mut self) -> Option<Result<Frame>>;
    /// Whether what carries the frames is gone for good: nobody waits for an answer then.
    fn gone(&mut self) -> bool {
        false
    }
}

/// Time for deadlines and waits.
pub trait Clock {
    /// Monotonic microseconds.
    fn now_us(&mut self) -> u64;
    /// Waits (or lets the simulation advance) `us` microseconds.
    fn delay_us(&mut self, us: u32);
}

/// Something a router reported without being asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// Hot plug (`unplug` false) or unplug on an adapter.
    Plug {
        /// Router.
        route: Route,
        /// Adapter.
        port: u8,
        /// Pulled out.
        unplug: bool,
    },
    /// An error or notification packet nobody waited for.
    Error {
        /// Router.
        route: Route,
        /// Code ([`ErrorCode`]).
        code: u8,
        /// Adapter.
        port: u8,
    },
}

/// Configuration access as the connection manager uses it.
pub trait Cfg {
    /// Reads `n` dwords.
    fn read(
        &mut self,
        route: Route,
        space: Space,
        port: u8,
        off: u16,
        n: usize,
    ) -> Result<Vec<u32>>;
    /// Writes dwords.
    fn write(&mut self, route: Route, space: Space, port: u8, off: u16, data: &[u32])
        -> Result<()>;
    /// Acknowledges a hot plug event (the router repeats it until acknowledged).
    fn ack_plug(&mut self, route: Route, port: u8, unplug: bool) -> Result<()>;
    /// Reports that arrived since the last call.
    fn notices(&mut self) -> Vec<Notice>;
    /// Waits.
    fn delay_us(&mut self, us: u32);
    /// Monotonic microseconds.
    fn now_us(&mut self) -> u64;
    /// From now on all requests together may take `us`: after a quarter of it an attempt has only a
    /// tenth of its time (a router that is there answers in less), at the end requests fail unsent.
    /// `None`: no such limit.
    fn limit(&mut self, us: Option<u64>);

    /// Reads one dword.
    fn read1(&mut self, route: Route, space: Space, port: u8, off: u16) -> Result<u32> {
        self.read(route, space, port, off, 1)?
            .first()
            .copied()
            .ok_or(Error::Mismatch)
    }

    /// Read-modify-write of one dword: clears `clear`, sets `set`.
    fn modify(
        &mut self,
        route: Route,
        space: Space,
        port: u8,
        off: u16,
        clear: u32,
        set: u32,
    ) -> Result<u32> {
        let v = (self.read1(route, space, port, off)? & !clear) | set;
        self.write(route, space, port, off, &[v])?;
        Ok(v)
    }
}

/// Default time a request may take.
pub const TIMEOUT_US: u64 = 1_000_000;
/// Attempts per request (lost frames are retried).
pub const ATTEMPTS: u32 = 3;
/// Looks for an answer (10 µs apart) between two looks whether the host interface is still there.
const GONE_EVERY: u32 = 100;

/// [`Cfg`] over a [`Transport`].
pub struct Chan<T: Transport, C: Clock> {
    /// Transport.
    pub t: T,
    /// Clock.
    pub clock: C,
    seq: u8,
    notices: VecDeque<Notice>,
    timeout_us: u64,
    /// From when on attempts have less time, and until when requests are sent ([`Cfg::limit`]).
    hurry: u64,
    until: u64,
    /// Frames that did not decode (for reports).
    pub broken: u32,
    /// The last frame received and whether it decoded (diagnosis).
    pub last: Option<(Frame, Result<()>)>,
}

/// Most frames looked at in one go, and most reports that wait: a router that reports without an end keeps
/// neither the core nor the memory. A plug event without room comes again (it is repeated until acknowledged).
const AT_ONCE: usize = 64;

impl<T: Transport, C: Clock> Chan<T, C> {
    /// A channel.
    pub fn new(t: T, clock: C) -> Chan<T, C> {
        Chan {
            t,
            clock,
            seq: 0,
            notices: VecDeque::new(),
            timeout_us: TIMEOUT_US,
            hurry: u64::MAX,
            until: u64::MAX,
            broken: 0,
            last: None,
        }
    }

    /// Time one request may take (all attempts share it per attempt).
    pub fn set_timeout(&mut self, us: u64) {
        self.timeout_us = us;
    }

    /// Keeps a report for [`Cfg::notices`] while there is room.
    fn file(&mut self, n: Notice) {
        if self.notices.len() < AT_ONCE {
            self.notices.push_back(n);
        }
    }

    /// Takes frames that arrived and files them as notices; returns answers for `want`.
    fn pump(&mut self, want: Option<(Route, Addr)>) -> Option<Result<Packet>> {
        for _ in 0..AT_ONCE {
            let f = match self.t.recv()? {
                Ok(f) => f,
                Err(_) => {
                    self.broken += 1;
                    continue;
                }
            };
            let dec = Packet::decode(&f, false);
            self.last = Some((f, dec.as_ref().map(|_| ()).map_err(|e| *e)));
            let Ok(p) = dec else {
                self.broken += 1;
                continue;
            };
            match p {
                Packet::Event {
                    route,
                    port,
                    unplug,
                } => self.file(Notice::Plug {
                    route,
                    port,
                    unplug,
                }),
                Packet::Error {
                    route, code, port, ..
                } => {
                    if want.is_some_and(|(r, _)| r == route) {
                        return Some(Err(Error::Router(code)));
                    }
                    self.file(Notice::Error { route, code, port });
                }
                Packet::ReadResp { route, addr, .. } | Packet::WriteResp { route, addr }
                    if want.is_some_and(|(r, a)| r == route && a.seq == addr.seq) =>
                {
                    return Some(Ok(p));
                }
                _ => {}
            }
        }
        None
    }

    fn transact(&mut self, req: Packet, route: Route, addr: Addr) -> Result<Packet> {
        let frame = req.encode(false);
        for _ in 0..ATTEMPTS {
            let now = self.clock.now_us();
            if now >= self.until {
                break;
            }
            self.t.send(&frame)?;
            let part = if now < self.hurry { 1 } else { 10 };
            let end = self.until.min(now + self.timeout_us / part);
            let mut looks = 0u32;
            loop {
                if let Some(r) = self.pump(Some((route, addr))) {
                    return r;
                }
                if looks % GONE_EVERY == GONE_EVERY - 1 && self.t.gone() {
                    return Err(Error::Gone);
                }
                if self.clock.now_us() >= end {
                    break;
                }
                self.clock.delay_us(10);
                looks += 1;
            }
        }
        Err(Error::Timeout)
    }

    fn addr(&mut self, space: Space, port: u8, off: u16, len: usize) -> Addr {
        self.seq = (self.seq + 1) & 3;
        Addr {
            offset: off,
            len: len as u8,
            port,
            space,
            seq: self.seq,
        }
    }
}

impl<T: Transport, C: Clock> Cfg for Chan<T, C> {
    fn read(
        &mut self,
        route: Route,
        space: Space,
        port: u8,
        off: u16,
        n: usize,
    ) -> Result<Vec<u32>> {
        let mut out = Vec::with_capacity(n);
        while out.len() < n {
            let k = (n - out.len()).min(MAX_DWORDS);
            let at = off + out.len() as u16;
            let addr = self.addr(space, port, at, k);
            match self.transact(Packet::ReadReq { route, addr }, route, addr)? {
                Packet::ReadResp { addr: a, data, .. } if a.offset == at && data.len() == k => {
                    out.extend_from_slice(&data)
                }
                _ => return Err(Error::Mismatch),
            }
        }
        Ok(out)
    }

    fn write(
        &mut self,
        route: Route,
        space: Space,
        port: u8,
        off: u16,
        data: &[u32],
    ) -> Result<()> {
        for (i, part) in data.chunks(MAX_DWORDS).enumerate() {
            let at = off + (i * MAX_DWORDS) as u16;
            let addr = self.addr(space, port, at, part.len());
            let req = Packet::WriteReq {
                route,
                addr,
                data: part.to_vec(),
            };
            match self.transact(req, route, addr)? {
                Packet::WriteResp { addr: a, .. } if a.offset == at => {}
                _ => return Err(Error::Mismatch),
            }
        }
        Ok(())
    }

    fn ack_plug(&mut self, route: Route, port: u8, unplug: bool) -> Result<()> {
        let pg = if unplug { 3 } else { 2 };
        let p = Packet::Error {
            route,
            code: ErrorCode::PLUG_ACK,
            port,
            pg,
        };
        self.t.send(&p.encode(false))
    }

    fn notices(&mut self) -> Vec<Notice> {
        let _ = self.pump(None);
        self.notices.drain(..).collect()
    }

    fn delay_us(&mut self, us: u32) {
        self.clock.delay_us(us);
    }

    fn now_us(&mut self) -> u64 {
        self.clock.now_us()
    }

    fn limit(&mut self, us: Option<u64>) {
        let after = |us| self.clock.now_us() + us;
        self.until = us.map_or(u64::MAX, after);
        self.hurry = us.map_or(u64::MAX, |us| self.until - us / 4 * 3);
    }
}
