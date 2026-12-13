//! The IPC channel between driver and firmware, and the job messages (JSM) it carries.
//!
//! Sending: the driver writes a 64-byte IPC header and a 128-byte JSM message into its transmit
//! buffer and pushes the header's NPU address into the NPU's IPC FIFO. Receiving: the firmware
//! writes header and message into the receive buffer named in the boot parameters and pushes the
//! header's address into the host FIFO; the driver pops it and marks both as free again.
//! Layouts: `struct ivpu_ipc_hdr` and `struct vpu_jsm_msg` (`ivpu_ipc.h`, `vpu_jsm_api.h`).
//! Polled: the kernel routes no NPU interrupt yet.

use crate::hw::{field, Hw};
use crate::layout::Buffer;
use crate::mem::{get_u32, Block, Mem};
use crate::regs::*;
use crate::{Error, Result};
use alloc::vec::Vec;

/// Channel of the boot message.
pub const CHAN_BOOT: u16 = 0x3ff;
/// Data address of the boot message ("BOOT").
pub const BOOT_MSG: u32 = 0x424f_4f54;
/// Channel of asynchronous commands.
pub const CHAN_ASYNC: u16 = 0;
/// Channel of general commands.
pub const CHAN_GENERAL: u16 = 10;
/// Channel of job completions.
pub const CHAN_JOB_RET: u16 = 11;

/// JSM message types used by this driver.
pub mod jsm {
    /// Register a doorbell for a job queue (OS scheduling).
    pub const REGISTER_DB: u32 = 0x1102;
    /// Unregister a doorbell.
    pub const UNREGISTER_DB: u32 = 0x1103;
    /// Heartbeat of an engine.
    pub const QUERY_ENGINE_HB: u32 = 0x1104;
    /// Release a context.
    pub const SSID_RELEASE: u32 = 0x110e;
    /// Enter D0i3.
    pub const PWR_D0I3_ENTER: u32 = 0x1202;
    /// A job finished.
    pub const JOB_DONE: u32 = 0x2100;
    /// Answer to [`REGISTER_DB`].
    pub const REGISTER_DB_DONE: u32 = 0x2202;
    /// Answer to [`UNREGISTER_DB`].
    pub const UNREGISTER_DB_DONE: u32 = 0x2203;
    /// Answer to [`QUERY_ENGINE_HB`].
    pub const QUERY_ENGINE_HB_DONE: u32 = 0x2204;
    /// Answer to [`SSID_RELEASE`].
    pub const SSID_RELEASE_DONE: u32 = 0x220e;
    /// Answer to [`PWR_D0I3_ENTER`].
    pub const PWR_D0I3_ENTER_DONE: u32 = 0x2302;
}

const HDR: usize = 64;
const MSG: usize = 128;
const SLOT: u64 = 256;
/// Offset of the payload in a JSM message.
pub const PAYLOAD: usize = 32;

/// A JSM message (type, request id, result, 96 bytes of payload).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Msg {
    /// Message type.
    pub kind: u32,
    /// Request id (answers carry the id of the request).
    pub request_id: u32,
    /// Result code of an answer (0: success).
    pub result: u32,
    /// The payload.
    pub payload: [u8; MSG - PAYLOAD],
}

impl Msg {
    /// A request of `kind` with an empty payload.
    pub fn new(kind: u32) -> Msg {
        Msg {
            kind,
            request_id: 0,
            result: 0,
            payload: [0; MSG - PAYLOAD],
        }
    }

    /// Sets a `u32` of the payload.
    pub fn put32(&mut self, off: usize, v: u32) -> &mut Msg {
        self.payload[off..off + 4].copy_from_slice(&v.to_le_bytes());
        self
    }

    /// Sets a `u64` of the payload.
    pub fn put64(&mut self, off: usize, v: u64) -> &mut Msg {
        self.payload[off..off + 8].copy_from_slice(&v.to_le_bytes());
        self
    }

    /// A `u32` of the payload.
    pub fn get32(&self, off: usize) -> u32 {
        get_u32(&self.payload, off)
    }

    fn encode(&self) -> Block<MSG> {
        let mut b = Block::<MSG>::new();
        b.u32(8, self.kind);
        b.u32(12, 1); // allocated
        b.u32(16, self.request_id);
        b.0[PAYLOAD..].copy_from_slice(&self.payload);
        b
    }

    fn decode(b: &[u8; MSG]) -> Msg {
        let mut payload = [0; MSG - PAYLOAD];
        payload.copy_from_slice(&b[PAYLOAD..]);
        Msg {
            kind: get_u32(b, 8),
            request_id: get_u32(b, 16),
            result: get_u32(b, 20),
            payload,
        }
    }
}

/// A message the firmware sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Received {
    /// IPC channel.
    pub channel: u16,
    /// Data address of the IPC header ([`BOOT_MSG`] for the boot message).
    pub data_addr: u32,
    /// The JSM message (none on the boot channel).
    pub msg: Option<Msg>,
}

/// The driver's side of the channel.
pub struct Ipc {
    tx: Buffer,
    rx: Buffer,
    next_slot: u64,
    next_id: u32,
}

impl Ipc {
    /// Uses `tx` for outgoing and `rx` for incoming messages (both in the global context).
    pub fn new(tx: Buffer, rx: Buffer) -> Ipc {
        Ipc {
            tx,
            rx,
            next_slot: 0,
            next_id: 0,
        }
    }

    /// Transmit and receive buffer.
    pub fn buffers(&self) -> (Buffer, Buffer) {
        (self.tx, self.rx)
    }

    /// The receive buffer (for the boot parameters).
    pub fn rx(&self) -> Buffer {
        self.rx
    }

    /// Sends `msg` on `channel`; returns the request id it got.
    pub fn send(&mut self, hw: &mut impl Hw, mem: &mut impl Mem, channel: u16, msg: &Msg) -> u32 {
        let slots = self.tx.size() / SLOT;
        let va = self.tx.va + (self.next_slot % slots) * SLOT;
        let phys = self.tx.phys + (self.next_slot % slots) * SLOT;
        self.next_slot += 1;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        let mut m = msg.clone();
        m.request_id = self.next_id;
        let mut h = Block::<HDR>::new();
        h.u32(0, (va + HDR as u64) as u32);
        h.u32(4, MSG as u32);
        h.u16(8, channel);
        h.u8(10, 0); // from the host
        h.u8(11, 1); // to the NPU
        h.u8(12, 1); // allocated
        mem.write(phys + HDR as u64, &m.encode().0);
        mem.write(phys, &h.0);
        hw.write(CPU_IPC_FIFO, va as u32);
        m.request_id
    }

    /// Pops everything the firmware queued.
    pub fn receive(&mut self, hw: &mut impl Hw, mem: &mut impl Mem) -> Result<Vec<Received>> {
        let mut out = Vec::new();
        for _ in 0..64 {
            let stat = hw.read(HOST_IPC_FIFO_STAT);
            if stat == u32::MAX {
                return Err(Error::DeviceGone);
            }
            if field(stat, IPC_FIFO_FILL_LEVEL) == 0 {
                break;
            }
            let addr = hw.read(HOST_IPC_FIFO_ATM) as u64;
            let Some(hp) = self.rx.phys_of(addr, HDR as u64) else {
                continue; // outside the receive buffer: ignored, as Linux does
            };
            let mut h = [0u8; HDR];
            mem.read(hp, &mut h);
            let channel = u16::from_le_bytes([h[8], h[9]]);
            let data_addr = get_u32(&h, 0);
            let mut msg = None;
            if channel != CHAN_BOOT {
                if let Some(mp) = self.rx.phys_of(data_addr as u64, MSG as u64) {
                    let mut m = [0u8; MSG];
                    mem.read(mp, &mut m);
                    msg = Some(Msg::decode(&m));
                    mem.write_u32(mp + 12, 0); // JSM free
                }
            }
            mem.write(hp + 12, &[0]); // IPC header free
            out.push(Received {
                channel,
                data_addr,
                msg,
            });
        }
        let pending = hw.read(ICB_STATUS_0);
        if pending != u32::MAX && pending & ICB_HOST_IPC_FIFO != 0 {
            hw.write(ICB_CLEAR_0, ICB_HOST_IPC_FIFO);
        }
        Ok(out)
    }
}

/// Collects messages until `want` matches one or `timeout_us` passed; everything else that
/// arrived meanwhile is handed to `other`.
pub fn wait_for<H: Hw, M: Mem>(
    ipc: &mut Ipc,
    hw: &mut H,
    mem: &mut M,
    timeout_us: u64,
    mut want: impl FnMut(&Received) -> bool,
    mut other: impl FnMut(Received),
) -> Result<Received> {
    let start = hw.now_us();
    loop {
        let mut hit = None;
        for r in ipc.receive(hw, mem)? {
            if hit.is_none() && want(&r) {
                hit = Some(r);
            } else {
                other(r);
            }
        }
        if let Some(r) = hit {
            return Ok(r);
        }
        if hw.now_us().saturating_sub(start) >= timeout_us {
            return Err(Error::Timeout {
                what: "firmware message",
                reg: HOST_IPC_FIFO_STAT,
                last: hw.read(HOST_IPC_FIFO_STAT),
            });
        }
        hw.delay_us(100);
    }
}
