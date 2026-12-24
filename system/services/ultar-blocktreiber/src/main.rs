//! `ultar-blocktreiber`: drives a disk from user mode (see the crate's documentation): a virtio
//! disk, with `--nvme` the first NVMe controller, with `--ahci` the first SATA disk of an AHCI
//! controller, with `--sdhci` the card in the slot of an SD host controller, with `--ide` the first
//! ATA drive of an IDE controller. Without such a disk, or when the kernel
//! keeps every one (`\ultar\treiberprozess` does not name it, or the kernel cannot isolate it),
//! it ends with success: there is nothing to drive.
//!
//! While a request is under way the kernel waits for it in place and runs this process on the
//! waiting processor: until the answer is reported the loop touches the device handle and its own
//! memory only. Everything it needs is allocated before the disk is announced; it says nothing
//! between a request and its answer.

mod ahci_disk;
mod ide_disk;
mod nvme_disk;
mod sdhci_disk;
mod virtio_disk;

use std::io;
use std::process::ExitCode;
use ultar_blocktreiber::{job, Job};
use ultar_hal_pci::{Address, Device, BLK_MAX};

const VIRTIO: u16 = 0x1af4;
/// virtio-blk: modern, and transitional (driven through its modern interface).
const VIRTIO_DISKS: [u16; 2] = [0x1042, 0x1001];
/// Mass storage, non-volatile memory, NVM Express (the sysfs file `class`).
const CLASS_NVME: u32 = 0x01_08_02;
/// Mass storage, Serial ATA, AHCI.
const CLASS_AHCI: u32 = 0x01_06_01;
/// Base system peripheral, SD host controller: without DMA, with SDHCI DMA, vendor specific (the
/// driver uses none of them: the data goes through the buffer register).
/// Mass storage, IDE, with any interface byte (compatibility or native channels, with or without
/// bus-master DMA, which the driver does not use).
const CLASS_IDE: u16 = 0x01_01;
const CLASS_SDHCI: [u32; 3] = [0x08_05_00, 0x08_05_01, 0x08_05_02];

fn say(text: &str) {
    ultar_hal_pci::meldung!("blocktreiber: {text}");
}

fn fail(what: &str, e: io::Error) -> io::Error {
    io::Error::new(e.kind(), format!("{what}: {e}"))
}

fn untrusted(what: &str) -> io::Error {
    io::Error::other(format!("geraet nicht vertrauenswuerdig: {what}"))
}

/// The wait for the device's answer to one command. A device that never answers ends the driver (the
/// kernel resets it, the next driver starts from there); without this limit the driver waited for the
/// lost completion for good, and every later request to the disk ran out of its time.
struct Reply(std::time::Instant);

impl Reply {
    /// Less than the kernel gives a whole request (10 s): its waiting processor wakes this driver again
    /// and again meanwhile, so the limit is seen while the request still waits.
    const LIMIT: std::time::Duration = std::time::Duration::from_secs(8);

    fn expected() -> Reply {
        Reply(std::time::Instant::now())
    }

    /// Waits for the next message of the device or of the kernel.
    fn wait(&self, dev: &Device) -> io::Result<()> {
        if self.0.elapsed() > Reply::LIMIT {
            return Err(io::Error::other("geraet antwortet nicht"));
        }
        dev.wait().map(|_| ()).map_err(|e| fail("warten", e))
    }
}

/// A disk behind the bridge.
trait Backend {
    /// Sectors of 512 bytes.
    fn capacity(&self) -> u64;
    /// One line for the start message.
    fn describe(&self) -> String;
    /// Before the first request.
    fn start(&mut self);
    /// Hands `job` to the device and waits for its answer; a write's data is in `buf`, a read's
    /// data goes there. `Ok(false)`: the device refused it. `Err`: the device is not to be
    /// trusted any more.
    fn transfer(&mut self, job: &Job, buf: &mut [u8]) -> io::Result<bool>;
    /// After every wait without request: whether the device still works.
    fn healthy(&mut self) -> io::Result<()>;
    /// At the end.
    fn stop(&mut self);
}

/// Counts of the requests served and refused.
#[derive(Default)]
struct Counts {
    served: u64,
    refused: u64,
}

/// Serves every request that waits. A request the kernel gave up meanwhile is not an error (its
/// answer is refused with `EINVAL`).
fn serve(dev: &Device, disk: &mut dyn Backend, buf: &mut [u8], n: &mut Counts) -> io::Result<()> {
    while let Some(r) = dev.blk_next(buf).map_err(|e| fail("auftrag holen", e))? {
        let ok = match job(&r, disk.capacity()) {
            Some(j) => disk.transfer(&j, buf)?,
            None => false,
        };
        match dev.blk_done(r.id, ok, buf) {
            Ok(()) => {}
            Err(e) if e.raw_os_error() == Some(22) => {}
            Err(e) => return Err(fail("auftrag melden", e)),
        }
        n.served += ok as u64;
        n.refused += !ok as u64;
    }
    Ok(())
}

/// Time between two looks of a driver that stands by (`--ersatz`).
const STAND_BY_MS: u64 = 250;

/// Binds the first of `disks` the kernel hands out: it keeps (EPERM) what the switch file does
/// not name, hands nobody (EACCES) what it cannot isolate; another driver process may hold one
/// (EBUSY).
fn bind(what: &str, disks: &[Address]) -> io::Result<Option<(Device, Address)>> {
    let mut kept = 0;
    for at in disks {
        match Device::bind(*at) {
            Ok(d) => return Ok(Some((d, *at))),
            Err(e) if matches!(e.raw_os_error(), Some(1 | 13)) => kept += 1,
            Err(e) if e.raw_os_error() == Some(16) => {}
            Err(e) => return Err(fail("binden", e)),
        }
    }
    say(&format!(
        "kein freier {what}-datentraeger ({} gefunden, {kept} behaelt der kern) - nichts zu tun",
        disks.len()
    ));
    Ok(None)
}

/// Announces the disk and serves it until the device or the handle fails.
fn drive(dev: &Device, at: Address, disk: &mut dyn Backend) -> io::Result<()> {
    let mut buf = vec![0u8; BLK_MAX];
    // the kernel's block layer may be busy with another disk of a driver process: try again
    let nr = loop {
        match dev.blk_attach(disk.capacity()) {
            Err(e) if e.raw_os_error() == Some(11) => {
                std::thread::sleep(std::time::Duration::from_millis(20))
            }
            r => break r.map_err(|e| fail("datentraeger anmelden", e))?,
        }
    };
    say(&format!(
        "{:02x}:{:02x}.{} gebunden, platte {nr}, {} MB, {}",
        at.bus,
        at.dev,
        at.func,
        disk.capacity() >> 11,
        disk.describe()
    ));
    let mut n = Counts::default();
    disk.start();
    let r = loop {
        if let Err(e) = serve(dev, disk, &mut buf, &mut n) {
            break Err(e);
        }
        if let Err(e) = dev.wait().map_err(|e| fail("warten", e)) {
            break Err(e);
        }
        if let Err(e) = disk.healthy() {
            break Err(e);
        }
    };
    say(&format!(
        "ende nach {} bedienten und {} abgelehnten auftraegen",
        n.served, n.refused
    ));
    disk.stop();
    r
}

/// Stands by for the driver of one of `disks` (`--ersatz`): everything a start needs from the
/// file system is done, the node is open. Binds as soon as a disk is free - at once if no driver
/// holds it - with nothing but calls on the handle, so the kernel can run this process from a
/// request that waits for the disk (docs/archiv/integration/block-bruecke.md "Startplatte").
fn stand_by(disks: &[Address]) -> io::Result<Option<(Device, Address)>> {
    let dev = Device::node().map_err(|e| fail("knoten oeffnen", e))?;
    loop {
        let mut kept = 0;
        for at in disks {
            match dev.try_bind(*at) {
                Ok(()) => return Ok(Some((dev, *at))),
                Err(e) if matches!(e.raw_os_error(), Some(1 | 13)) => kept += 1,
                Err(e) if e.raw_os_error() == Some(16) => {}
                Err(e) => return Err(fail("binden", e)),
            }
        }
        if kept == disks.len() {
            return Ok(None);
        }
        std::thread::sleep(std::time::Duration::from_millis(STAND_BY_MS));
    }
}

fn run() -> io::Result<()> {
    let has = |o: &str| std::env::args().any(|a| a == o);
    let (what, found) = if has("--nvme") {
        ("nvme", ultar_hal_pci::find_class(CLASS_NVME))
    } else if has("--ahci") {
        ("ahci", ultar_hal_pci::find_class(CLASS_AHCI))
    } else if has("--ide") {
        ("ide", ultar_hal_pci::find_subclass(CLASS_IDE))
    } else if has("--sdhci") {
        let all = CLASS_SDHCI
            .iter()
            .flat_map(|&c| ultar_hal_pci::find_class(c));
        ("sdhci", all.collect())
    } else {
        let all = VIRTIO_DISKS
            .iter()
            .flat_map(|&d| ultar_hal_pci::find_all(VIRTIO, d));
        ("virtio", all.collect())
    };
    let bound = if has("--ersatz") {
        stand_by(&found)?
    } else {
        bind(what, &found)?
    };
    let Some((dev, at)) = bound else {
        return Ok(());
    };
    match what {
        "nvme" => drive(
            &dev,
            at,
            &mut nvme_disk::Disk::open(&dev).map_err(|e| fail("nvme", e))?,
        ),
        "ahci" => drive(
            &dev,
            at,
            &mut ahci_disk::Disk::open(&dev).map_err(|e| fail("ahci", e))?,
        ),
        "ide" => match ide_disk::Disk::open(&dev).map_err(|e| fail("ide", e))? {
            Some(mut ata) => drive(&dev, at, &mut ata),
            None => {
                say("kein ata-laufwerk am controller - nichts zu tun");
                Ok(())
            }
        },
        "sdhci" => match sdhci_disk::Disk::open(&dev).map_err(|e| fail("sdhci", e))? {
            Some(mut card) => drive(&dev, at, &mut card),
            None => {
                say("keine karte im leser - nichts zu tun");
                Ok(())
            }
        },
        _ => drive(&dev, at, &mut virtio_disk::Disk::open(&dev)?),
    }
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
