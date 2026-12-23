//! The virtio-blk disk (virtio 1.2 §5.2) behind the bridge: one queue, one chain at a time.

use crate::{fail, untrusted, Answer, Backend};
use std::io;
use ultar_blocktreiber::{
    chain, finished, header, status_at, Job, Op, DATA, F_FLUSH, F_RO, HDR, PAGES,
};
use ultar_hal_pci::virtio::{status, Queue, Transport};
use ultar_hal_pci::{Device, DmaBuffer, BLK_MAX};

/// MSI-X entries: the queue, configuration changes.
const ENTRY_QUEUE: u16 = 0;
const ENTRY_CONFIG: u16 = 1;

pub struct Disk<'a> {
    dev: &'a Device,
    transport: Transport<'a>,
    queue: Queue<'a>,
    /// Header, data and status of the one request under way (`ultar_blocktreiber::chain`).
    mem: DmaBuffer<'a>,
    features: u64,
    capacity: u64,
}

impl<'a> Disk<'a> {
    pub fn open(dev: &'a Device) -> io::Result<Disk<'a>> {
        let transport = Transport::open(dev).map_err(|e| fail("virtio", e))?;
        let features = transport.negotiate(F_FLUSH | F_RO)?;
        transport
            .messages(2, ENTRY_CONFIG)
            .map_err(|e| fail("unterbrechungen", e))?;
        let queue = transport
            .queue(0, 2, ENTRY_QUEUE)
            .map_err(|e| fail("warteschlange", e))?;
        if queue.size() < 2 {
            return Err(untrusted("warteschlange mit weniger als zwei eintraegen"));
        }
        let mem = dev.dma(PAGES).map_err(|e| fail("dma", e))?;
        let config = transport
            .device_config(8)
            .map_err(|e| fail("geraetekonfiguration", e))?;
        // two halves of one value: read again when the disk was resized in between
        let capacity = transport.config(|| match (config.read32(0), config.read32(4)) {
            (Some(lo), Some(hi)) => (hi as u64) << 32 | lo as u64,
            _ => 0,
        });
        if capacity == 0 {
            return Err(untrusted("datentraeger ohne groesse"));
        }
        Ok(Disk {
            dev,
            transport,
            queue,
            mem,
            features,
            capacity,
        })
    }
}

impl Backend for Disk<'_> {
    fn capacity(&self) -> u64 {
        self.capacity
    }

    fn describe(&self) -> String {
        format!("virtio, merkmale {:#x}", self.features)
    }

    fn start(&mut self) {
        self.transport.ready();
    }

    fn healthy(&mut self) -> io::Result<()> {
        if self.transport.status() & status::NEEDS_RESET != 0 {
            return Err(untrusted("verlangt einen neustart"));
        }
        Ok(())
    }

    fn stop(&mut self) {
        self.transport.reset();
    }

    /// Hands `job` to the device and waits for its answer.
    fn transfer(&mut self, job: &Job, buf: &mut [u8]) -> io::Result<bool> {
        if job.op == Op::Flush && self.features & F_FLUSH == 0 {
            // a device without a write cache has nothing to flush (§5.2.6.2)
            return Ok(true);
        }
        if job.op == Op::Write && self.features & F_RO != 0 {
            return Ok(false);
        }
        self.mem.write_bytes(DATA - HDR, &header(job));
        if job.op == Op::Write {
            self.mem.write_bytes(DATA, &buf[..job.len]);
        }
        self.mem.write_bytes(status_at(job), &[0xff]);
        let [a, b] = chain(job);
        let part = |i: u16, p: (usize, u32, bool)| (i, self.mem.device_address(p.0), p.1, p.2);
        let (a, b) = (part(0, a), part(1, b));
        self.queue.offer_pair(a, b);
        self.queue.kick();
        let answer = Answer::expected();
        let used = loop {
            if let Some((id, len)) = self.queue.next_used(BLK_MAX as u32 + 1)? {
                if id != 0 {
                    return Err(untrusted("meldet eine kette, die nicht unterwegs war"));
                }
                break len;
            }
            answer.wait(self.dev)?;
            if self.transport.status() & status::NEEDS_RESET != 0 {
                return Err(untrusted("verlangt einen neustart"));
            }
        };
        let mut st = [0xffu8];
        self.mem.read_bytes(status_at(job), &mut st);
        let ok = finished(job, used, st[0]);
        if ok && job.op == Op::Read {
            self.mem.read_bytes(DATA, &mut buf[..job.len]);
        }
        Ok(ok)
    }
}
