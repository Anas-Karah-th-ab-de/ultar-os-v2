//! `ultar-zufallsquelle [--runden N] [--pause-ms MS] [--dma-fehler N]`: drives the virtio random source from user
//! mode (see the crate's documentation) and hands its bytes to the kernel's random pool. `N` rounds of the
//! queue (0, the default: until it ends), with `MS` milliseconds between them (default 30 000).
//! Without the device, or when the kernel keeps it (`\ultar\treiberprozess` does not name it), it
//! ends with success: there is nothing to drive. `--dma-fehler N` is the fault injection of the recovery
//! gate (`dma_fehler`): DMA outside the device's domain until the kernel ends the process, `--pause-ms` after it took the
//! device (without the option: at once).

use std::io::{self, Write};
use std::process::ExitCode;
use std::sync::atomic::{fence, Ordering};
use std::time::Duration;
use ultar_hal_pci::{Device, DmaBuffer, Registers};
use ultar_zufallsquelle::{
    check_used, choose_features, common, decode_cap, status, Cap, CapKind, Ring, CHUNK, NO_VECTOR,
};

const VENDOR: u16 = 0x1af4;
const DEVICE: u16 = 0x1044;
/// Queue entries this driver uses.
const QUEUE: u16 = 8;

fn say(text: &str) {
    ultar_hal_pci::meldung!("zufallsquelle: {text}");
}

fn fail(what: &str, e: io::Error) -> io::Error {
    io::Error::new(e.kind(), format!("{what}: {e}"))
}

/// The virtio capabilities of the device.
fn caps(dev: &Device) -> io::Result<Vec<Cap>> {
    let mut out = Vec::new();
    for (at, id) in dev.capabilities()? {
        if id != 0x09 {
            continue;
        }
        let mut b = [0u8; 20];
        for (i, byte) in b.iter_mut().enumerate() {
            *byte = dev.config_read(at as u16 + i as u16, 1)? as u8;
        }
        out.extend(decode_cap(&b));
    }
    Ok(out)
}

fn find(caps: &[Cap], kind: CapKind) -> io::Result<Cap> {
    caps.iter()
        .copied()
        .find(|c| c.kind == kind)
        .ok_or_else(|| io::Error::other(format!("keine virtio-faehigkeit {kind:?}")))
}

struct Queue<'a> {
    ring: Ring,
    mem: DmaBuffer<'a>,
    bufs: DmaBuffer<'a>,
    notify: Registers,
    notify_at: usize,
    /// Next free slot of the available ring and the next used element to look at.
    avail_idx: u16,
    used_seen: u16,
}

impl Queue<'_> {
    /// Offers descriptor `i` (its buffer for the device to fill).
    fn offer(&mut self, i: u16) {
        let d = self.ring.desc(i);
        self.mem
            .write64(d, self.bufs.device_address(i as usize * CHUNK));
        self.mem.write32(d + 8, CHUNK as u32);
        // VIRTQ_DESC_F_WRITE: the device writes the buffer
        self.mem.write16(d + 12, 2);
        self.mem.write16(d + 14, 0);
        self.mem.write16(self.ring.avail_entry(self.avail_idx), i);
        self.avail_idx = self.avail_idx.wrapping_add(1);
    }

    /// Publishes the offered descriptors and tells the device.
    fn kick(&self) {
        fence(Ordering::SeqCst);
        self.mem.write16(self.ring.avail + 2, self.avail_idx);
        fence(Ordering::SeqCst);
        self.notify.write16(self.notify_at, 0);
    }

    /// Takes the used elements: the bytes of each, checked; the descriptors offered again.
    fn take(&mut self, out: &mut Vec<u8>) -> io::Result<usize> {
        let mut n = 0;
        let used_idx = self
            .mem
            .read16(self.ring.used + 2)
            .unwrap_or(self.used_seen);
        // never more than one ring's worth at once: the device does not choose how far we read
        if used_idx.wrapping_sub(self.used_seen) > self.ring.size {
            return Err(io::Error::other("geraet meldet mehr als eine ringlaenge"));
        }
        fence(Ordering::Acquire);
        while self.used_seen != used_idx {
            let e = self.ring.used_entry(self.used_seen);
            let (id, len) = (
                self.mem.read32(e).unwrap_or(u32::MAX),
                self.mem.read32(e + 4).unwrap_or(u32::MAX),
            );
            let Some((id, len)) = check_used(&self.ring, id, len) else {
                return Err(io::Error::other(format!(
                    "ungueltige meldung des geraets: id {id} laenge {len}"
                )));
            };
            let mut chunk = [0u8; CHUNK];
            self.bufs.read_bytes(id as usize * CHUNK, &mut chunk[..len]);
            out.extend_from_slice(&chunk[..len]);
            n += len;
            self.used_seen = self.used_seen.wrapping_add(1);
            self.offer(id);
        }
        Ok(n)
    }
}

/// Resets the device and agrees on features (§3.1.1).
fn negotiate(c: &Registers) -> io::Result<()> {
    c.write8(common::STATUS, 0);
    while c.read8(common::STATUS) != Some(0) {
        std::thread::sleep(Duration::from_millis(1));
    }
    c.write8(common::STATUS, status::ACKNOWLEDGE | status::DRIVER);
    let mut offered = 0u64;
    for word in 0..2u32 {
        c.write32(common::DEVICE_FEATURE_SELECT, word);
        offered |= (c.read32(common::DEVICE_FEATURE).unwrap_or(0) as u64) << (32 * word);
    }
    let Some(features) = choose_features(offered) else {
        c.write8(common::STATUS, status::FAILED);
        return Err(io::Error::other(format!(
            "geraet ohne VERSION_1 (merkmale {offered:#x})"
        )));
    };
    for word in 0..2u32 {
        c.write32(common::DRIVER_FEATURE_SELECT, word);
        c.write32(common::DRIVER_FEATURE, (features >> (32 * word)) as u32);
    }
    c.write8(
        common::STATUS,
        status::ACKNOWLEDGE | status::DRIVER | status::FEATURES_OK,
    );
    if c.read8(common::STATUS).unwrap_or(0) & status::FEATURES_OK == 0 {
        return Err(io::Error::other("geraet nimmt die merkmale nicht an"));
    }
    Ok(())
}

/// Memory decode, bus mastering and one message interrupt (the kernel lets only these bits of the
/// command register change, and programs the message itself).
fn master_and_message(dev: &Device) -> io::Result<()> {
    let cmd = dev
        .config_read(0x04, 2)
        .map_err(|e| fail("befehlsregister", e))? as u16;
    dev.set_command(cmd | 1 << 1 | 1 << 2 | 1 << 10)
        .map_err(|e| fail("bus-master", e))?;
    dev.interrupts(1).map_err(|e| fail("unterbrechung", e))?;
    Ok(())
}

/// Sets up queue 0 with its message on MSI-X entry 0 and makes the device ready.
fn queue<'a>(
    dev: &'a Device,
    c: &Registers,
    notify: Registers,
    multiplier: u32,
) -> io::Result<Queue<'a>> {
    master_and_message(dev)?;
    c.write16(common::MSIX_CONFIG, NO_VECTOR);
    c.write16(common::QUEUE_SELECT, 0);
    let size = c.read16(common::QUEUE_SIZE).unwrap_or(0).min(QUEUE);
    let ring = Ring::new(size)
        .ok_or_else(|| io::Error::other(format!("warteschlange der groesse {size}")))?;
    c.write16(common::QUEUE_SIZE, size);
    c.write16(common::QUEUE_MSIX, 0);
    if c.read16(common::QUEUE_MSIX) == Some(NO_VECTOR) {
        return Err(io::Error::other(
            "geraet nimmt den msi-x-eintrag 0 nicht an",
        ));
    }
    let mem = dev.dma(1).map_err(|e| fail("dma (ring)", e))?;
    let bufs = dev
        .dma((size as usize * CHUNK).div_ceil(4096))
        .map_err(|e| fail("dma (puffer)", e))?;
    for (field, offset) in [
        (common::QUEUE_DESC, 0),
        (common::QUEUE_DRIVER, ring.avail),
        (common::QUEUE_DEVICE, ring.used),
    ] {
        let a = mem.device_address(offset);
        c.write32(field, a as u32);
        c.write32(field + 4, (a >> 32) as u32);
    }
    let notify_at = c.read16(common::QUEUE_NOTIFY_OFF).unwrap_or(0) as usize * multiplier as usize;
    if notify_at + 2 > notify.len() {
        return Err(io::Error::other(
            "benachrichtigung ausserhalb ihres fensters",
        ));
    }
    c.write16(common::QUEUE_ENABLE, 1);
    c.write8(
        common::STATUS,
        status::ACKNOWLEDGE | status::DRIVER | status::FEATURES_OK | status::DRIVER_OK,
    );
    let mut q = Queue {
        ring,
        mem,
        bufs,
        notify,
        notify_at,
        avail_idx: 0,
        used_seen: 0,
    };
    for i in 0..size {
        q.offer(i);
    }
    Ok(q)
}

/// Rounds of the queue: each fills the buffers, waits for the device's interrupts and hands the
/// bytes to the kernel's pool.
fn rounds(
    dev: &Device,
    c: &Registers,
    mut q: Queue,
    rounds: u64,
    pause: Duration,
) -> io::Result<()> {
    let mut pool = ultar_hal_pci::random_pool().map_err(|e| fail("zufallsvorrat", e))?;
    let mut round = 0u64;
    loop {
        q.kick();
        let mut got = Vec::new();
        while got.len() < q.ring.size as usize * CHUNK / 2 {
            dev.wait().map_err(|e| fail("warten", e))?;
            q.take(&mut got)?;
            if c.read8(common::STATUS).unwrap_or(0) & status::NEEDS_RESET != 0 {
                return Err(io::Error::other("geraet verlangt einen neustart"));
            }
        }
        pool.write_all(&got)
            .map_err(|e| fail("zufallsvorrat schreiben", e))?;
        round += 1;
        say(&format!(
            "runde {round}: {} bytes vom geraet in den zufallsvorrat des kerns",
            got.len()
        ));
        if rounds != 0 && round >= rounds {
            c.write8(common::STATUS, 0);
            return Ok(());
        }
        std::thread::sleep(pause);
    }
}

/// Fault injection for the recovery gate (`--dma-fehler N`, OFFEN-PLAN 7.27): N times the queue's buffers
/// point at an address outside this device's IOMMU domain; the device's writes there are blocked and
/// reported, and after a reset of the device the next try follows. The kernel stops bus mastering at its
/// fault storm limit and ends this process (`svcdev/pci/sturm.rs`); returning means it did not.
fn dma_fehler(c: &Registers, q: &mut Queue, n: u64) -> io::Result<()> {
    let outside = q.bufs.device_address(0) + (1 << 30);
    for round in 0..n {
        for i in 0..q.ring.size {
            q.mem
                .write64(q.ring.desc(i), outside + i as u64 * CHUNK as u64);
        }
        q.kick();
        std::thread::sleep(Duration::from_millis(5));
        // the device gave up on the queue (virtio: NEEDS_RESET): reset, the same queue again
        negotiate(c)?;
        for (field, offset) in [
            (common::QUEUE_DESC, 0),
            (common::QUEUE_DRIVER, q.ring.avail),
            (common::QUEUE_DEVICE, q.ring.used),
        ] {
            let a = q.mem.device_address(offset);
            c.write32(field, a as u32);
            c.write32(field + 4, (a >> 32) as u32);
        }
        c.write16(common::QUEUE_SIZE, q.ring.size);
        c.write16(common::QUEUE_MSIX, 0);
        c.write16(common::QUEUE_ENABLE, 1);
        c.write8(
            common::STATUS,
            status::ACKNOWLEDGE | status::DRIVER | status::FEATURES_OK | status::DRIVER_OK,
        );
        q.mem.write16(q.ring.used + 2, 0);
        q.avail_idx = 0;
        q.used_seen = 0;
        for i in 0..q.ring.size {
            q.offer(i);
        }
        if round % 16 == 15 {
            say(&format!("dma-fehler: {} runden", round + 1));
        }
    }
    Err(io::Error::other(
        "dma-fehler: der kern hat den treiber nicht beendet",
    ))
}

fn run(n: u64, pause: Option<Duration>, fehler: Option<u64>) -> io::Result<()> {
    let Some(at) = ultar_hal_pci::find(VENDOR, DEVICE) else {
        say("kein virtio-rng 1af4:1044 - nichts zu tun");
        return Ok(());
    };
    let dev = match Device::bind(at) {
        Ok(d) => d,
        Err(e) if e.raw_os_error() == Some(1) => {
            say(&format!("{:02x}:{:02x}.{}: der kern behaelt das geraet (\\ultar\\treiberprozess nennt es nicht) - nichts zu tun", at.bus, at.dev, at.func));
            return Ok(());
        }
        Err(e) => return Err(fail("binden", e)),
    };
    let info = dev.info().map_err(|e| fail("info", e))?;
    let caps = caps(&dev).map_err(|e| fail("faehigkeiten", e))?;
    let (cc, nc) = (find(&caps, CapKind::Common)?, find(&caps, CapKind::Notify)?);
    let c = dev
        .map_bar(cc.bar as usize, cc.offset as u64, common::LEN)
        .map_err(|e| fail("bar (common)", e))?;
    let notify = dev
        .map_bar(nc.bar as usize, nc.offset as u64, nc.length as usize)
        .map_err(|e| fail("bar (notify)", e))?;
    negotiate(&c)?;
    let q = queue(&dev, &c, notify, nc.multiplier)?;
    say(&format!(
        "{:02x}:{:02x}.{} gebunden ({:04x}:{:04x}), warteschlange {}, dma {:#x}",
        at.bus,
        at.dev,
        at.func,
        info.vendor,
        info.device,
        q.ring.size,
        q.mem.device_address(0)
    ));
    match fehler {
        Some(f) => {
            let mut q = q;
            std::thread::sleep(pause.unwrap_or_default());
            dma_fehler(&c, &mut q, f)
        }
        None => rounds(&dev, &c, q, n, pause.unwrap_or(Duration::from_secs(30))),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .and_then(|v| v.parse::<u64>().ok())
    };
    let rounds = value("--runden").unwrap_or(0);
    let pause = value("--pause-ms").map(Duration::from_millis);
    match run(rounds, pause, value("--dma-fehler")) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            say(&format!("FEHLER: {e}"));
            ExitCode::FAILURE
        }
    }
}
