//! A simulated host interface: registers and DMA memory as the hardware sees them; frames the
//! manager queues on ring 0 go to the [`super::Fabric`], its answers land in the receive ring.
#![cfg(test)]

use super::Fabric;
use crate::ctl::{Frame, Pdf};
use crate::nhi::{
    Desc, Dma, Regs, DESC_COMPLETED, DESC_POSTED, DESC_SIZE, RING_ENABLE, RX_OPTIONS_BASE,
    RX_RING_BASE, TX_OPTIONS_BASE, TX_RING_BASE,
};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// DMA memory shared by the ring (manager side) and the simulated hardware.
#[derive(Clone)]
pub struct Mem {
    /// Bus address of byte 0.
    pub base: u64,
    /// Bytes.
    pub bytes: Rc<RefCell<Vec<u8>>>,
}

impl Dma for Mem {
    fn phys(&self) -> u64 {
        self.base
    }

    fn size(&self) -> usize {
        self.bytes.borrow().len()
    }

    fn read(&mut self, off: usize, out: &mut [u8]) {
        out.copy_from_slice(&self.bytes.borrow()[off..off + out.len()]);
    }

    fn write(&mut self, off: usize, data: &[u8]) {
        self.bytes.borrow_mut()[off..off + data.len()].copy_from_slice(data);
    }
}

/// The registers of the host interface.
pub struct SimNhi {
    /// Register file (only what the rings touch).
    pub regs: BTreeMap<u32, u32>,
    /// Memory regions the hardware can reach.
    pub mems: Vec<Mem>,
    /// The fabric behind ring 0.
    pub fabric: Rc<RefCell<Fabric>>,
    /// Register accesses so far, and after how many the interface is gone.
    pub accesses: u64,
    /// See `accesses`.
    pub gone_after: Option<u64>,
    /// Its rings do not turn off.
    pub stuck: bool,
    tx_cons: u16,
    rx_prod: u16,
}

impl SimNhi {
    /// A host interface in front of `fabric`.
    pub fn new(fabric: Rc<RefCell<Fabric>>, mems: Vec<Mem>) -> SimNhi {
        SimNhi {
            regs: BTreeMap::new(),
            mems,
            fabric,
            accesses: 0,
            gone_after: None,
            stuck: false,
            tx_cons: 0,
            rx_prod: 0,
        }
    }

    /// Whether it is gone, without counting an access.
    pub fn gone(&self) -> bool {
        self.gone_after.is_some_and(|n| self.accesses > n)
    }

    /// Either ring is on.
    pub fn rings_on(&self) -> bool {
        [TX_OPTIONS_BASE, RX_OPTIONS_BASE]
            .iter()
            .any(|o| self.reg(*o) & RING_ENABLE != 0)
    }

    fn reg(&self, off: u32) -> u32 {
        self.regs.get(&off).copied().unwrap_or(0)
    }

    /// The memory and offset for a bus address.
    fn at(&self, phys: u64) -> (Mem, usize) {
        let found = self
            .mems
            .iter()
            .find(|m| phys >= m.base && phys < m.base + m.size() as u64);
        let Some(m) = found else {
            panic!("bus address {phys:#x} outside the simulated memory");
        };
        (m.clone(), (phys - m.base) as usize)
    }

    fn desc_at(&self, ring_base: u32, i: u16) -> (Mem, usize, Desc) {
        let lo = self.reg(ring_base) as u64 | (self.reg(ring_base + 4) as u64) << 32;
        let (mut m, off) = self.at(lo + i as u64 * DESC_SIZE as u64);
        let mut b = [0u8; DESC_SIZE];
        m.read(off, &mut b);
        (m, off, Desc::from_bytes(&b))
    }

    /// Takes the transmit descriptors up to the producer index.
    fn run_tx(&mut self, prod: u16) {
        let size = (self.reg(TX_RING_BASE + 12) & 0xffff) as u16;
        while self.tx_cons != prod && size != 0 {
            let (mut m, off, mut d) = self.desc_at(TX_RING_BASE, self.tx_cons);
            let (mut bm, boff) = self.at(d.phys);
            let mut bytes = vec![0u8; d.len as usize];
            bm.read(boff, &mut bytes);
            if let Some(pdf) = Pdf::from_bits(d.sof) {
                self.fabric.borrow_mut().handle(&Frame { pdf, bytes });
            }
            d.flags |= DESC_COMPLETED;
            m.write(off, &d.to_bytes());
            self.tx_cons = (self.tx_cons + 1) % size;
        }
        self.deliver();
    }

    /// Moves the fabric's frames into posted receive buffers.
    pub fn deliver(&mut self) {
        let size = (self.reg(RX_RING_BASE + 12) & 0xffff) as u16;
        if size == 0 || self.gone() {
            return;
        }
        loop {
            let (mut m, off, mut d) = self.desc_at(RX_RING_BASE, self.rx_prod);
            if d.flags & DESC_POSTED == 0 || d.flags & DESC_COMPLETED != 0 {
                return;
            }
            let Some(f) = self.fabric.borrow_mut().out.pop_front() else {
                return;
            };
            let (mut bm, boff) = self.at(d.phys);
            bm.write(boff, &f.bytes);
            d.len = f.bytes.len() as u16;
            d.eof = f.pdf as u8;
            d.sof = f.pdf as u8;
            d.flags |= DESC_COMPLETED;
            m.write(off, &d.to_bytes());
            self.rx_prod = (self.rx_prod + 1) % size;
        }
    }
}

/// Register access shared with the test (the test may look at the registers).
#[derive(Clone)]
pub struct NhiRegs(pub Rc<RefCell<SimNhi>>);

impl Regs for NhiRegs {
    fn read32(&mut self, off: u32) -> u32 {
        let mut n = self.0.borrow_mut();
        n.accesses += 1;
        if n.gone() {
            return u32::MAX;
        }
        n.reg(off)
    }

    /// Index dwords: while the ring is on, a write moves the manager's index (producer 31:16 of
    /// a transmit ring, consumer 15:0 of a receive ring); while it is off, it resets the ring.
    fn write32(&mut self, off: u32, v: u32) {
        let mut n = self.0.borrow_mut();
        n.accesses += 1;
        if n.gone()
            || n.stuck && v & RING_ENABLE == 0 && [TX_OPTIONS_BASE, RX_OPTIONS_BASE].contains(&off)
        {
            return;
        }
        n.regs.insert(off, v);
        let tx_on = n.reg(TX_OPTIONS_BASE) & RING_ENABLE != 0;
        let rx_on = n.reg(RX_OPTIONS_BASE) & RING_ENABLE != 0;
        match off {
            o if o == TX_RING_BASE + 8 && tx_on => n.run_tx((v >> 16) as u16),
            o if o == TX_RING_BASE + 8 => n.tx_cons = 0,
            o if o == RX_RING_BASE + 8 && rx_on => n.deliver(),
            o if o == RX_RING_BASE + 8 => n.rx_prod = 0,
            _ => {}
        }
    }
}
