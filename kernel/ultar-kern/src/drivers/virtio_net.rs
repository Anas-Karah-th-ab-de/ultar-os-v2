//! virtio-net: Netzwerk in VMs und Cloud-Servern.

use super::virtio::{device_type, Buf, Queue, Transport};
use crate::driver::{Driver, NetDev, Result, NET};
use crate::iommu::{dma_alloc, dma_free};
use crate::pci::PciDev;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

pub struct Drv;
pub static DRV: Drv = Drv;

const F_MAC: u64 = 1 << 5;
/// config field `status` (bit 0: link up)
const F_STATUS: u64 = 1 << 16;
/// config fields `speed` (Mbit/s) and `duplex`
const F_SPEED_DUPLEX: u64 = 1 << 63;
/// virtio_net_hdr mit num_buffers (virtio 1.0)
const HDR: usize = 12;
const RXN: u16 = 16;
const BUFSZ: u64 = 2048;
/// How long the device may take for one frame; then it is reset and set up again (`devices/recover.rs`).
const SEND_MS: u64 = 1000;

struct Nic {
    name: String,
    mac: [u8; 6],
    rx: Queue,
    tx: Queue,
    /// The receive buffers' pages, and each buffer in them.
    rxpages: u64,
    rxbufs: Vec<u64>,
    txbuf: u64,
    /// device configuration (virtio-net config space) and the features taken
    cfg: u64,
    features: u64,
    /// A frame whose wait ran out: the device may still read `txbuf`, nothing is sent before it was reset.
    stuck: bool,
}

impl Driver for Drv {
    fn name(&self) -> &'static str {
        "virtio-net"
    }
    fn matches(&self, d: &PciDev) -> bool {
        device_type(d) == Some(1)
    }
    fn probe(&self, d: &PciDev) -> Result<()> {
        let t = Transport::new(d)?;
        let f = t.negotiate(F_MAC | F_STATUS | F_SPEED_DUPLEX)?;
        let mut rx = t.queue(0, RXN)?;
        let tx = t.queue(1, 16)?;
        let mut mac = [0u8; 6];
        if f & F_MAC != 0 {
            for (i, m) in mac.iter_mut().enumerate() {
                *m = t.dev_r8(i as u64);
            }
        }
        // Empfangspuffer: je ein Deskriptor pro 2-KB-Puffer
        let pages = dma_alloc(t.dma, (RXN as usize * BUFSZ as usize).div_ceil(4096)).ok_or("kein Speicher")?;
        let mut rxbufs = Vec::new();
        for i in 0..rx.size.min(RXN) as u64 {
            let a = pages + i * BUFSZ;
            rx.submit(&[Buf { addr: a, len: BUFSZ as u32, write: true }]);
            rxbufs.push(a);
        }
        t.ready();
        rx.kick();
        let txbuf = dma_alloc(t.dma, 1).ok_or("kein Speicher")?;
        let mut nl = NET.lock();
        let name = crate::driver::net_name(&nl);
        crate::kprintln!("[virtio-net] {name}: MAC {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}", mac[0], mac[1], mac[2], mac[3], mac[4], mac[5]);
        nl.push(Box::new(Nic { name, mac, rx, tx, rxpages: pages, rxbufs, txbuf, cfg: t.device, features: f, stuck: false }));
        Ok(())
    }
    fn can_remove(&self) -> core::result::Result<(), &'static str> {
        Ok(())
    }
    /// Teardown: device reset (virtio 1.2 §2.1: the device stops using the queues).
    fn remove(&self, d: &PciDev) -> Result<()> {
        if Transport::new(d)?.reset() {
            Ok(())
        } else {
            Err(String::from("reset not confirmed"))
        }
    }
}

/// Queues and buffers go back (only after `remove` reset the device).
impl Drop for Nic {
    fn drop(&mut self) {
        self.rx.free();
        self.tx.free();
        dma_free(self.rxpages, (RXN as usize * BUFSZ as usize).div_ceil(4096));
        dma_free(self.txbuf, 1);
    }
}

impl NetDev for Nic {
    fn name(&self) -> String {
        self.name.clone()
    }
    fn mac(&self) -> [u8; 6] {
        self.mac
    }
    /// Without VIRTIO_NET_F_STATUS the link is always up (virtio 1.2 §5.1.4).
    fn link(&self) -> Option<bool> {
        if self.features & F_STATUS == 0 {
            return Some(true);
        }
        // SAFETY: `cfg` is the device-specific configuration in an identity-mapped BAR.
        let status = unsafe { core::ptr::read_volatile((self.cfg + 6) as *const u16) };
        Some(status & 1 != 0)
    }
    fn speed_mbit(&self) -> Option<u32> {
        if self.features & F_SPEED_DUPLEX == 0 || self.link() != Some(true) {
            return None;
        }
        // SAFETY: as in `link`; `speed` sits at offset 12 (after mac, status, max pairs, mtu).
        let speed = unsafe { core::ptr::read_volatile((self.cfg + 12) as *const u32) };
        (speed != 0 && speed != u32::MAX).then_some(speed)
    }
    fn driver(&self) -> &'static str {
        "virtio-net"
    }
    fn send(&mut self, frame: &[u8]) -> Result<()> {
        if frame.len() + HDR > 4096 {
            return Err("Rahmen zu groß".into());
        }
        if self.stuck {
            return Err("Senden: Karte steht".into());
        }
        // SAFETY: `txbuf` is this NIC's own DMA page; HDR + frame fits in 4096 (checked above), and the
        // previous send completed (`wait`) before this one writes the page.
        unsafe {
            core::ptr::write_bytes(self.txbuf as *mut u8, 0, HDR);
            core::ptr::copy_nonoverlapping(frame.as_ptr(), (self.txbuf + HDR as u64) as *mut u8, frame.len());
        }
        self.tx.submit(&[Buf { addr: self.txbuf, len: (HDR + frame.len()) as u32, write: false }]);
        self.tx.kick();
        if self.tx.wait(SEND_MS).is_none() {
            self.stuck = true;
            return Err("Senden: Zeitüberschreitung".into());
        }
        Ok(())
    }
    fn stuck(&mut self, _now: u64) -> bool {
        self.stuck
    }
    fn recv(&mut self, buf: &mut [u8]) -> Option<usize> {
        let (head, len) = self.rx.poll()?;
        // the head was checked against the chains this queue holds out (`Queue::poll`)
        let a = self.rxbufs.get(head as usize).copied()?;
        // the length comes from the device: never past the 2-KiB receive buffer
        let n = (len as usize).saturating_sub(HDR).min(buf.len()).min(BUFSZ as usize - HDR);
        // SAFETY: `a` is one of the receive buffers (`probe`, BUFSZ bytes each in DMA pages of this NIC),
        // the device handed it back (used ring), and `HDR + n <= BUFSZ`.
        unsafe { core::ptr::copy_nonoverlapping((a + HDR as u64) as *const u8, buf.as_mut_ptr(), n) };
        self.rx.resubmit(head);
        self.rx.kick();
        Some(n)
    }
}
