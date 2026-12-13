//! Jobs: a job queue the firmware reads (OS scheduling: the driver writes entries and rings the
//! queue's doorbell) and command buffers in the format of the job command interface 4.x
//! (`vpu_jsm_job_cmd_api.h` of Intel's user-space NPU driver, MIT licence; `vpu_jsm_api.h`).
//! Addresses in commands are NPU addresses of the job's context.

use crate::layout::Buffer;
use crate::mem::{Block, Mem};
use crate::{Error, Result};

/// Size of the job queue header.
const JOBQ_HEADER: u64 = 64;
/// Size of one job queue slot.
const JOBQ_SLOT: u64 = 64;

/// Command types.
pub mod cmd {
    /// Nothing.
    pub const NOP: u16 = 0x0001;
    /// Write a timestamp.
    pub const TIMESTAMP: u16 = 0x0100;
    /// Wait for a fence value.
    pub const FENCE_WAIT: u16 = 0x0101;
    /// Write a fence value.
    pub const FENCE_SIGNAL: u16 = 0x0102;
    /// Fill memory with a 32-bit pattern.
    pub const MEMORY_FILL: u16 = 0x0202;
    /// Copy through DMA descriptors.
    pub const COPY: u16 = 0x0302;
    /// Run a host-prepared inference.
    pub const INFERENCE_EXECUTE: u16 = 0x0306;
}

/// A job queue in a job context.
pub struct JobQueue {
    buf: Buffer,
    tail: u32,
    entries: u32,
}

impl JobQueue {
    /// A queue in `buf` (zeroed; header and slots), for the compute engine.
    pub fn new(buf: Buffer) -> Result<JobQueue> {
        let entries = (buf.size() - JOBQ_HEADER) / JOBQ_SLOT;
        if entries < 2 {
            return Err(Error::Invalid("job queue too small"));
        }
        Ok(JobQueue {
            buf,
            tail: 0,
            entries: entries as u32,
        })
    }

    /// The queue's buffer (for the doorbell registration).
    pub fn buffer(&self) -> Buffer {
        self.buf
    }

    /// Appends a job: its command buffer at NPU address `batch`, id `job_id`.
    pub fn push(&mut self, mem: &mut impl Mem, batch: u64, job_id: u32) -> Result<()> {
        let head = mem.read_u32(self.buf.phys + 4);
        let next = (self.tail + 1) % self.entries;
        if next == head {
            return Err(Error::Invalid("job queue full"));
        }
        let mut e = Block::<64>::new();
        e.u64(0, batch);
        e.u32(8, job_id);
        mem.write(
            self.buf.phys + JOBQ_HEADER + self.tail as u64 * JOBQ_SLOT,
            &e.0,
        );
        self.tail = next;
        mem.write_u32(self.buf.phys + 8, self.tail);
        Ok(())
    }

    /// Head (next entry the firmware takes) and tail.
    pub fn positions(&self, mem: &mut impl Mem) -> (u32, u32) {
        (mem.read_u32(self.buf.phys + 4), self.tail)
    }
}

/// Builds a command buffer: a 48-byte header, then commands.
pub struct CmdBuf {
    bytes: alloc::vec::Vec<u8>,
}

const CMDBUF_HEADER: usize = 48;

impl CmdBuf {
    /// An empty buffer.
    pub fn new() -> CmdBuf {
        CmdBuf {
            bytes: alloc::vec![0; CMDBUF_HEADER],
        }
    }

    fn add(&mut self, kind: u16, body: &[u8]) {
        let size = (4 + body.len()) as u16;
        self.bytes.extend_from_slice(&kind.to_le_bytes());
        self.bytes.extend_from_slice(&size.to_le_bytes());
        self.bytes.extend_from_slice(body);
    }

    /// Writes `value` to the 64-bit word at NPU address `addr`.
    pub fn fence_signal(&mut self, addr: u64, value: u64) -> &mut CmdBuf {
        let mut b = Block::<20>::new();
        b.u64(4, addr);
        b.u64(12, value);
        self.add(cmd::FENCE_SIGNAL, &b.0);
        self
    }

    /// Fills `size` bytes at `addr` with `pattern`.
    pub fn fill(&mut self, addr: u64, size: u64, pattern: u32) -> &mut CmdBuf {
        let mut b = Block::<28>::new();
        b.u64(4, addr);
        b.u64(12, size);
        b.u32(20, pattern);
        self.add(cmd::MEMORY_FILL, &b.0);
        self
    }

    /// Copies through `count` descriptors starting at NPU address `desc` (see [`copy_desc`]).
    pub fn copy(&mut self, desc: u64, count: u32) -> &mut CmdBuf {
        let mut b = Block::<20>::new();
        b.u64(4, desc);
        b.u32(12, count);
        self.add(cmd::COPY, &b.0);
        self
    }

    /// Runs the host-prepared inference described at NPU address `mapped` (`width` bytes).
    pub fn inference(&mut self, id: u64, mapped: u64, width: u32) -> &mut CmdBuf {
        let mut b = Block::<28>::new();
        b.u64(4, id);
        b.u64(12, mapped);
        b.u32(20, width);
        self.add(cmd::INFERENCE_EXECUTE, &b.0);
        self
    }

    /// The finished buffer for NPU address `va`: header filled in (size, offset of the
    /// commands, context save area after the commands).
    pub fn finish(&mut self, va: u64) -> &[u8] {
        let end = self.bytes.len();
        let mut h = Block::<CMDBUF_HEADER>::new();
        h.u32(0, end as u32);
        h.u32(4, CMDBUF_HEADER as u32);
        h.u64(40, va + end.next_multiple_of(64) as u64);
        self.bytes[..CMDBUF_HEADER].copy_from_slice(&h.0);
        &self.bytes
    }
}

impl Default for CmdBuf {
    fn default() -> Self {
        Self::new()
    }
}

/// A copy descriptor of NPU 3720 (64 bytes): `size` bytes from `src` to `dst`.
pub fn copy_desc(src: u64, dst: u64, size: u32) -> Block<64> {
    let mut b = Block::<64>::new();
    b.u64(16, src);
    b.u64(24, dst);
    b.u32(32, size);
    b
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::sim::SimMem;
    use crate::mem::{get_u32, get_u64};

    #[test]
    fn command_buffer_layout() {
        let mut c = CmdBuf::new();
        c.fence_signal(0xa000_1000, 7).copy(0xa000_2000, 1);
        let b = c.finish(0xa000_0000).to_vec();
        assert_eq!(get_u32(&b, 0), 48 + 24 + 24);
        assert_eq!(get_u32(&b, 4), 48);
        assert_eq!(get_u64(&b, 40), 0xa000_0000 + 128);
        assert_eq!(u16::from_le_bytes([b[48], b[49]]), cmd::FENCE_SIGNAL);
        assert_eq!(u16::from_le_bytes([b[50], b[51]]), 24);
        assert_eq!(get_u64(&b, 56), 0xa000_1000);
        assert_eq!(get_u64(&b, 64), 7);
        assert_eq!(u16::from_le_bytes([b[72], b[73]]), cmd::COPY);
        assert_eq!(get_u64(&b, 80), 0xa000_2000);
        assert_eq!(get_u32(&b, 88), 1);
    }

    #[test]
    fn queue_wraps_and_refuses_when_full() {
        let mut m = SimMem::new();
        let phys = m.alloc(1).unwrap();
        let buf = Buffer {
            va: 0xa000_0000,
            phys,
            pages: 1,
        };
        let mut q = JobQueue::new(buf).unwrap();
        assert_eq!(q.entries, 63);
        for i in 0..62 {
            q.push(&mut m, 0x1000 * i as u64, i).unwrap();
        }
        assert!(q.push(&mut m, 0, 99).is_err());
        m.write_u32(phys + 4, 10); // the firmware took ten
        q.push(&mut m, 0x5000, 62).unwrap();
        assert_eq!(q.positions(&mut m), (10, 0));
        assert_eq!(m.read_u64(phys + 64 + 62 * 64), 0x5000);
    }
}
