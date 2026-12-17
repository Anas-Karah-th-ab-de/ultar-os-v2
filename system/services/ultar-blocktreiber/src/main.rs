//! `ultar-blocktreiber`: drives a virtio disk from user mode (see the crate's documentation).
//! Without such a disk, or when the kernel keeps every one (`\ultar\treiberprozess` does not name
//! it, or the kernel cannot isolate it), it ends with success: there is nothing to drive.
//!
//! While a request is under way the kernel waits for it in place and runs this process on the
//! waiting processor: until the answer is reported the loop touches the device handle and its own
//! memory only. Everything it needs is allocated before the disk is announced; it says nothing
//! between a request and its answer.

use std::io;
use std::process::ExitCode;
use ultar_blocktreiber::{
    chain, finished, header, job, status_at, Job, Op, DATA, F_FLUSH, F_RO, HDR, PAGES,
};
use ultar_hal_pci::virtio::{status, Queue, Transport};
use ultar_hal_pci::{Device, DmaBuffer, BLK_MAX};

const VENDOR: u16 = 0x1af4;
/// virtio-blk: modern, and transitional (driven through its modern interface).
const DEVICES: [u16; 2] = [0x1042, 0x1001];
/// MSI-X entries: the queue, configuration changes.
const ENTRY_QUEUE: u16 = 0;
const ENTRY_CONFIG: u16 = 1;

fn say(text: &str) {
    eprintln!("blocktreiber: {text}");
}

fn fail(what: &str, e: io::Error) -> io::Error {
    io::Error::new(e.kind(), format!("{what}: {e}"))
}

fn untrusted(what: &str) -> io::Error {
    io::Error::other(format!("geraet nicht vertrauenswuerdig: {what}"))
}

struct Disk<'a> {
    dev: &'a Device,
    transport: Transport<'a>,
    queue: Queue<'a>,
    /// Header, data and status of the one request under way (`ultar_blocktreiber::chain`).
    mem: DmaBuffer<'a>,
    /// What crosses the bridge: a write's data from the kernel, a read's data to it.
    buf: Vec<u8>,
    features: u64,
    capacity: u64,
    served: u64,
    refused: u64,
}

impl<'a> Disk<'a> {
    fn open(dev: &'a Device) -> io::Result<Disk<'a>> {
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
        let capacity = match (config.read32(0), config.read32(4)) {
            (Some(lo), Some(hi)) => (hi as u64) << 32 | lo as u64,
            _ => 0,
        };
        if capacity == 0 {
            return Err(untrusted("datentraeger ohne groesse"));
        }
        Ok(Disk {
            dev,
            transport,
            queue,
            mem,
            buf: vec![0u8; BLK_MAX],
            features,
            capacity,
            served: 0,
            refused: 0,
        })
    }

    /// Hands `job` to the device and waits for its answer.
    fn transfer(&mut self, job: &Job) -> io::Result<bool> {
        if job.op == Op::Flush && self.features & F_FLUSH == 0 {
            // a device without a write cache has nothing to flush (§5.2.6.2)
            return Ok(true);
        }
        if job.op == Op::Write && self.features & F_RO != 0 {
            return Ok(false);
        }
        self.mem.write_bytes(DATA - HDR, &header(job));
        if job.op == Op::Write {
            self.mem.write_bytes(DATA, &self.buf[..job.len]);
        }
        self.mem.write_bytes(status_at(job), &[0xff]);
        let [a, b] = chain(job);
        let part = |i: u16, p: (usize, u32, bool)| (i, self.mem.device_address(p.0), p.1, p.2);
        let (a, b) = (part(0, a), part(1, b));
        self.queue.offer_pair(a, b);
        self.queue.kick();
        let used = loop {
            if let Some((id, len)) = self.queue.next_used(BLK_MAX as u32 + 1)? {
                if id != 0 {
                    return Err(untrusted("meldet eine kette, die nicht unterwegs war"));
                }
                break len;
            }
            self.dev.wait().map_err(|e| fail("warten", e))?;
            if self.transport.status() & status::NEEDS_RESET != 0 {
                return Err(untrusted("verlangt einen neustart"));
            }
        };
        let mut st = [0xffu8];
        self.mem.read_bytes(status_at(job), &mut st);
        let ok = finished(job, used, st[0]);
        if ok && job.op == Op::Read {
            self.mem.read_bytes(DATA, &mut self.buf[..job.len]);
        }
        Ok(ok)
    }

    /// Serves every request that waits. A request the kernel gave up meanwhile is not an error
    /// (its answer is refused with `EINVAL`).
    fn serve(&mut self) -> io::Result<()> {
        while let Some(r) = self
            .dev
            .blk_next(&mut self.buf)
            .map_err(|e| fail("auftrag holen", e))?
        {
            let ok = match job(&r, self.capacity) {
                Some(j) => self.transfer(&j)?,
                None => false,
            };
            match self.dev.blk_done(r.id, ok, &self.buf) {
                Ok(()) => {}
                Err(e) if e.raw_os_error() == Some(22) => {}
                Err(e) => return Err(fail("auftrag melden", e)),
            }
            self.served += ok as u64;
            self.refused += !ok as u64;
        }
        Ok(())
    }

    fn run(&mut self) -> io::Result<()> {
        self.transport.ready();
        loop {
            self.serve()?;
            self.dev.wait().map_err(|e| fail("warten", e))?;
            if self.transport.status() & status::NEEDS_RESET != 0 {
                return Err(untrusted("verlangt einen neustart"));
            }
        }
    }
}

/// Binds the first virtio disk the kernel hands out: it keeps (EPERM) what the switch file does
/// not name or what it cannot isolate, another driver process may hold one (EBUSY).
fn bind() -> io::Result<Option<(Device, ultar_hal_pci::Address)>> {
    let disks: Vec<_> = DEVICES
        .iter()
        .flat_map(|&d| ultar_hal_pci::find_all(VENDOR, d))
        .collect();
    let mut kept = 0;
    for at in &disks {
        match Device::bind(*at) {
            Ok(d) => return Ok(Some((d, *at))),
            // EPERM: the kernel drives it itself; EACCES: it cannot isolate it and hands it to nobody
            Err(e) if matches!(e.raw_os_error(), Some(1 | 13)) => kept += 1,
            Err(e) if e.raw_os_error() == Some(16) => {}
            Err(e) => return Err(fail("binden", e)),
        }
    }
    say(&format!(
        "kein freier virtio-datentraeger ({} gefunden, {kept} behaelt der kern) - nichts zu tun",
        disks.len()
    ));
    Ok(None)
}

fn run() -> io::Result<()> {
    let Some((dev, at)) = bind()? else {
        return Ok(());
    };
    let mut disk = Disk::open(&dev)?;
    // the kernel's block layer may be busy with another disk of a driver process: try again
    let nr = loop {
        match dev.blk_attach(disk.capacity) {
            Err(e) if e.raw_os_error() == Some(11) => {
                std::thread::sleep(std::time::Duration::from_millis(20))
            }
            r => break r.map_err(|e| fail("datentraeger anmelden", e))?,
        }
    };
    say(&format!(
        "{:02x}:{:02x}.{} gebunden, platte {nr}, {} MB, merkmale {:#x}",
        at.bus,
        at.dev,
        at.func,
        disk.capacity >> 11,
        disk.features
    ));
    let r = disk.run();
    say(&format!(
        "ende nach {} bedienten und {} abgelehnten auftraegen",
        disk.served, disk.refused
    ));
    disk.transport.reset();
    r
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            say(&format!("FEHLER: {e}"));
            ExitCode::FAILURE
        }
    }
}
