//! The NPU bridge between the kernel and the driver process `ultar-npu-treiber` (OFFEN-PLAN
//! 7.24 e, ADR `adr-treiber-benutzermodus`): the kernel keeps `/dev/accel/accel0`, the checks of
//! every request, the programs' buffers and the entries of their pages in the NPU's IOMMU domain;
//! the process drives the NPU (power, firmware, its MMU tables, jobs) and answers what the
//! kernel's [`crate::uapi::Engine`] asks. Both sides use this format; the kernel takes nothing it
//! cannot decode to the end.
//!
//! A record is `id: u32, tag: u8, fields` (little endian). Pages of a buffer travel as runs of
//! device addresses `(start, pages)`; the process expands them to the pages its MMU maps.

use crate::ctx::Kind;
use crate::uapi::{Errno, Facts};
use alloc::string::String;
use alloc::vec::Vec;

/// Longest record (a buffer of 1 GiB in single pages: 262 144 runs of 16 bytes, plus the head).
pub const MAX_RECORD: usize = 4 << 20;
/// Most runs one mapping may carry.
pub const MAX_RUNS: usize = (MAX_RECORD - 32) / 16;
/// Longest text answer.
pub const MAX_TEXT: usize = 4096;
/// Most interface versions in [`Facts::fw_api`].
const MAX_API: usize = 256;

/// What the kernel asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// The facts for the version and parameter requests (powers the NPU up if needed).
    Facts,
    /// A new job context.
    Open,
    /// End a job context.
    Close(u32),
    /// Map the runs `(device address, pages)` into a context; answered with the NPU address.
    Map {
        /// The context.
        ssid: u32,
        /// Its address range.
        kind: Kind,
        /// The NPU only reads it.
        read_only: bool,
        /// Snooped by the NPU (no cache flush needed).
        coherent: bool,
        /// `(device address, pages)`, in order.
        runs: Vec<(u64, u64)>,
    },
    /// Remove a mapping.
    Unmap {
        /// The context.
        ssid: u32,
        /// Its address range.
        kind: Kind,
        /// NPU address of the mapping.
        va: u64,
        /// Its pages.
        pages: u64,
    },
    /// Queue the command buffer at `cmd` (NPU address); answered with the job id.
    Submit {
        /// The context.
        ssid: u32,
        /// NPU address of the command buffer.
        cmd: u64,
    },
    /// The status of job `id` if it finished (after a fault: the generation moved on).
    Done(u32),
    /// The number of resets so far.
    Generation,
    /// Reset the NPU.
    Reset,
    /// The compute engine's heartbeat counter.
    Heartbeat,
    /// A line for `/proc/ultar/pci-griffe` and reports.
    Text,
}

/// What the process answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// Refused.
    Err(Errno),
    /// Done, nothing to report.
    Ok,
    /// A number (context, job id).
    U32(u32),
    /// A number (NPU address, generation, heartbeat).
    U64(u64),
    /// The job's status, or still running.
    Done(Option<u32>),
    /// The facts.
    Facts(Facts),
    /// A text.
    Text(String),
}

const T_FACTS: u8 = 1;
const T_OPEN: u8 = 2;
const T_CLOSE: u8 = 3;
const T_MAP: u8 = 4;
const T_UNMAP: u8 = 5;
const T_SUBMIT: u8 = 6;
const T_DONE: u8 = 7;
const T_GENERATION: u8 = 8;
const T_RESET: u8 = 9;
const T_HEARTBEAT: u8 = 10;
const T_TEXT: u8 = 11;

const A_ERR: u8 = 0;
const A_OK: u8 = 1;
const A_U32: u8 = 2;
const A_U64: u8 = 3;
const A_DONE: u8 = 4;
const A_FACTS: u8 = 5;
const A_TEXT: u8 = 6;

fn kind_byte(k: Kind) -> u8 {
    match k {
        Kind::User => 0,
        Kind::Shave => 1,
        Kind::Dma => 2,
    }
}

fn kind_of(b: u8) -> Option<Kind> {
    match b {
        0 => Some(Kind::User),
        1 => Some(Kind::Shave),
        2 => Some(Kind::Dma),
        _ => None,
    }
}

const ERRNOS: [Errno; 10] = [
    Errno::NoEnt,
    Errno::Again,
    Errno::NoMem,
    Errno::Fault,
    Errno::Busy,
    Errno::NoDev,
    Errno::Inval,
    Errno::NoTty,
    Errno::NoSpc,
    Errno::Time,
];

/// Reads fields from the front of a record; `None` once anything is missing.
struct Take<'a>(&'a [u8]);

impl Take<'_> {
    fn bytes(&mut self, n: usize) -> Option<&[u8]> {
        if self.0.len() < n {
            return None;
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Some(a)
    }
    fn u8(&mut self) -> Option<u8> {
        self.bytes(1).map(|b| b[0])
    }
    fn u16(&mut self) -> Option<u16> {
        self.bytes(2).map(|b| u16::from_le_bytes([b[0], b[1]]))
    }
    fn u32(&mut self) -> Option<u32> {
        self.bytes(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn u64(&mut self) -> Option<u64> {
        let b = self.bytes(8)?;
        let mut a = [0u8; 8];
        a.copy_from_slice(b);
        Some(u64::from_le_bytes(a))
    }
    /// The value only if the record ends here.
    fn end<T>(&self, v: T) -> Option<T> {
        self.0.is_empty().then_some(v)
    }
}

fn head(id: u32, tag: u8) -> Vec<u8> {
    let mut v = Vec::with_capacity(16);
    v.extend_from_slice(&id.to_le_bytes());
    v.push(tag);
    v
}

/// A request as a record.
pub fn encode_request(id: u32, r: &Request) -> Vec<u8> {
    let tag = match r {
        Request::Facts => T_FACTS,
        Request::Open => T_OPEN,
        Request::Close(_) => T_CLOSE,
        Request::Map { .. } => T_MAP,
        Request::Unmap { .. } => T_UNMAP,
        Request::Submit { .. } => T_SUBMIT,
        Request::Done(_) => T_DONE,
        Request::Generation => T_GENERATION,
        Request::Reset => T_RESET,
        Request::Heartbeat => T_HEARTBEAT,
        Request::Text => T_TEXT,
    };
    let mut v = head(id, tag);
    match r {
        Request::Close(s) | Request::Done(s) => v.extend_from_slice(&s.to_le_bytes()),
        Request::Map { ssid, kind, read_only, coherent, runs } => {
            v.extend_from_slice(&ssid.to_le_bytes());
            v.push(kind_byte(*kind));
            v.push(u8::from(*read_only) | u8::from(*coherent) << 1);
            v.extend_from_slice(&(runs.len() as u32).to_le_bytes());
            for (a, n) in runs {
                v.extend_from_slice(&a.to_le_bytes());
                v.extend_from_slice(&n.to_le_bytes());
            }
        }
        Request::Unmap { ssid, kind, va, pages } => {
            v.extend_from_slice(&ssid.to_le_bytes());
            v.push(kind_byte(*kind));
            v.extend_from_slice(&va.to_le_bytes());
            v.extend_from_slice(&pages.to_le_bytes());
        }
        Request::Submit { ssid, cmd } => {
            v.extend_from_slice(&ssid.to_le_bytes());
            v.extend_from_slice(&cmd.to_le_bytes());
        }
        _ => {}
    }
    v
}

/// A request record; `None` if it does not parse to the end.
pub fn decode_request(b: &[u8]) -> Option<(u32, Request)> {
    if b.len() > MAX_RECORD {
        return None;
    }
    let mut t = Take(b);
    let id = t.u32()?;
    let r = match t.u8()? {
        T_FACTS => Request::Facts,
        T_OPEN => Request::Open,
        T_CLOSE => Request::Close(t.u32()?),
        T_MAP => {
            let ssid = t.u32()?;
            let kind = kind_of(t.u8()?)?;
            let flags = t.u8()?;
            if flags & !3 != 0 {
                return None;
            }
            let n = t.u32()? as usize;
            if n == 0 || n > MAX_RUNS || t.0.len() != n * 16 {
                return None;
            }
            let mut runs = Vec::with_capacity(n);
            for _ in 0..n {
                let (a, p) = (t.u64()?, t.u64()?);
                if a & 0xfff != 0 || p == 0 {
                    return None;
                }
                runs.push((a, p));
            }
            Request::Map { ssid, kind, read_only: flags & 1 != 0, coherent: flags & 2 != 0, runs }
        }
        T_UNMAP => Request::Unmap { ssid: t.u32()?, kind: kind_of(t.u8()?)?, va: t.u64()?, pages: t.u64()? },
        T_SUBMIT => Request::Submit { ssid: t.u32()?, cmd: t.u64()? },
        T_DONE => Request::Done(t.u32()?),
        T_GENERATION => Request::Generation,
        T_RESET => Request::Reset,
        T_HEARTBEAT => Request::Heartbeat,
        T_TEXT => Request::Text,
        _ => return None,
    };
    t.end((id, r))
}

/// An answer as a record.
pub fn encode_answer(id: u32, a: &Answer) -> Vec<u8> {
    let tag = match a {
        Answer::Err(_) => A_ERR,
        Answer::Ok => A_OK,
        Answer::U32(_) => A_U32,
        Answer::U64(_) => A_U64,
        Answer::Done(_) => A_DONE,
        Answer::Facts(_) => A_FACTS,
        Answer::Text(_) => A_TEXT,
    };
    let mut v = head(id, tag);
    match a {
        Answer::Err(e) => v.extend_from_slice(&(*e as u32).to_le_bytes()),
        Answer::Ok => {}
        Answer::U32(x) => v.extend_from_slice(&x.to_le_bytes()),
        Answer::U64(x) => v.extend_from_slice(&x.to_le_bytes()),
        Answer::Done(s) => {
            v.push(u8::from(s.is_some()));
            v.extend_from_slice(&s.unwrap_or(0).to_le_bytes());
        }
        Answer::Facts(f) => {
            for x in [f.device_id, f.revision] {
                v.extend_from_slice(&x.to_le_bytes());
            }
            v.extend_from_slice(&f.clock_hz.to_le_bytes());
            for x in [f.tile_config, f.sku] {
                v.extend_from_slice(&x.to_le_bytes());
            }
            v.extend_from_slice(&f.user_base.to_le_bytes());
            v.push(u8::from(f.dma_range));
            let api = &f.fw_api[..f.fw_api.len().min(MAX_API)];
            v.extend_from_slice(&(api.len() as u16).to_le_bytes());
            for x in api {
                v.extend_from_slice(&x.to_le_bytes());
            }
        }
        Answer::Text(s) => {
            let mut end = s.len().min(MAX_TEXT);
            while !s.is_char_boundary(end) {
                end -= 1;
            }
            v.extend_from_slice(&s.as_bytes()[..end]);
        }
    }
    v
}

/// An answer record; `None` if it does not parse to the end.
pub fn decode_answer(b: &[u8]) -> Option<(u32, Answer)> {
    if b.len() > MAX_TEXT + 16 && b.get(4) != Some(&A_FACTS) {
        return None;
    }
    let mut t = Take(b);
    let id = t.u32()?;
    let a = match t.u8()? {
        A_ERR => {
            let n = t.u32()?;
            Answer::Err(*ERRNOS.iter().find(|e| **e as u32 == n)?)
        }
        A_OK => Answer::Ok,
        A_U32 => Answer::U32(t.u32()?),
        A_U64 => Answer::U64(t.u64()?),
        A_DONE => {
            let some = t.u8()?;
            let s = t.u32()?;
            match some {
                0 => Answer::Done(None),
                1 => Answer::Done(Some(s)),
                _ => return None,
            }
        }
        A_FACTS => {
            let (device_id, revision, clock_hz) = (t.u32()?, t.u32()?, t.u64()?);
            let (tile_config, sku, user_base) = (t.u32()?, t.u32()?, t.u64()?);
            let dma_range = match t.u8()? {
                0 => false,
                1 => true,
                _ => return None,
            };
            let n = t.u16()? as usize;
            if n > MAX_API {
                return None;
            }
            let fw_api = (0..n).map(|_| t.u32()).collect::<Option<Vec<u32>>>()?;
            Answer::Facts(Facts { device_id, revision, clock_hz, tile_config, sku, fw_api, user_base, dma_range })
        }
        A_TEXT => {
            let s = core::str::from_utf8(t.0).ok()?;
            let s = String::from(s);
            t.0 = &[];
            Answer::Text(s)
        }
        _ => return None,
    };
    t.end((id, a))
}

/// The pages of `runs` one by one (what the NPU's MMU maps).
pub fn pages(runs: &[(u64, u64)]) -> Vec<u64> {
    runs.iter().flat_map(|&(a, n)| (0..n).map(move |i| a + i * 4096)).collect()
}

#[cfg(test)]
#[path = "wire_tests.rs"]
mod tests;
