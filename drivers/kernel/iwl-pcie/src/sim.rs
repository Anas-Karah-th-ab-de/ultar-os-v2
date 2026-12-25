//! Eine WLAN-Karte aus Registern und Speicher für die Tests: sie nimmt die Startfolge an, ihre Firmware meldet sich,
//! beantwortet Befehle – oder tut das an einer gewählten Stelle nicht, stürzt ab oder wird abgezogen. QEMU hat kein Modell
//! dieser Karte (OFFEN-PLAN 7.18, „Registerattrappe“).
#![cfg(test)]

use crate::boot::{CSR_GP_CNTRL, CSR_HW_REV, GP_BZ_MAC_ACCESS_REQ, GP_MAC_INIT, GP_MAC_STATUS, GP_ROM_START, GP_SW_RESET};
use crate::halt::{GP_MASTER_IS_OFF, GP_MASTER_OFF};
use crate::trans::{CMD_SLOTS, CSR_INT, CSR_MSIX_HW_CAUSE, RX_SLOTS};
use crate::Platform;
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};

/// Was die Karte falsch macht.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bad {
    Nothing,
    /// Sie gibt sich dem Treiber nicht.
    NotReady,
    /// Ihr Takt läuft nicht an.
    NoClock,
    /// Die Firmware meldet sich nie.
    NoAlive,
    /// Die Firmware antwortet ab dem so vielten Befehl nicht mehr.
    NoAnswer(u32),
    /// Sie hört nicht auf, den Speicher anzufassen.
    MasterStuck,
}

struct State {
    regs: BTreeMap<u64, u32>,
    bad: Bad,
    us: u64,
    accesses: u64,
    gone_at: Option<u64>,
    memory: BTreeMap<u64, Vec<u8>>,
    next: u64,
    runs: bool,
    commands: u32,
    done: usize,
    closed: u16,
    taken: usize,
    wrong: u32,
    restarts: u32,
}

static CARD: Mutex<Option<State>> = Mutex::new(None);
static ONE: Mutex<()> = Mutex::new(());

/// Die Karte eines Tests.
pub struct Card;

/// Die Plattform gibt es einmal: ein Test mit einer Karte läuft allein, solange er das hier hält.
pub fn alone() -> MutexGuard<'static, ()> {
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

struct Bench;
static BENCH: Bench = Bench;

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let mut g = CARD.lock().unwrap_or_else(|e| e.into_inner());
    f(g.as_mut().expect("no card"))
}

/// Eine frische Karte ([`alone`]).
pub fn card(bad: Bad) -> Card {
    let mut regs = BTreeMap::new();
    regs.insert(CSR_HW_REV, 0x0000_0351);
    regs.insert(0x38, 0x0245_4d10);
    regs.insert(0x3c, 0x0000_2030);
    *CARD.lock().unwrap_or_else(|e| e.into_inner()) = Some(State {
        regs,
        bad,
        us: 0,
        accesses: 0,
        gone_at: None,
        memory: BTreeMap::new(),
        next: 0x1_0000_0000,
        runs: false,
        commands: 0,
        done: 0,
        closed: 0,
        taken: 0,
        wrong: 0,
        restarts: 0,
    });
    crate::set_platform(&BENCH);
    Card
}

impl Card {
    pub fn runs(&self) -> bool {
        with(|s| s.runs)
    }
    pub fn pages(&self) -> usize {
        with(|s| s.memory.values().map(|m| m.len() / 4096).sum())
    }
    /// Zugriffe der Karte auf Speicher, der nicht mehr ihrer ist, und des Treibers daneben.
    pub fn wrong(&self) -> u32 {
        with(|s| s.wrong)
    }
    pub fn restarts(&self) -> u32 {
        with(|s| s.restarts)
    }
    pub fn accesses(&self) -> u64 {
        with(|s| s.accesses)
    }
    /// Vergangene Zeit (ms).
    pub fn clock(&self) -> u64 {
        with(|s| s.us / 1000)
    }
    pub fn later(&self, ms: u64) {
        with(|s| s.us += ms * 1000)
    }
    pub fn pull_after(&self, n: u64) {
        with(|s| s.gone_at = Some(s.accesses + n))
    }
    /// Die Firmware bleibt stehen und meldet einen Fehler.
    pub fn crash(&self) {
        with(|s| {
            s.runs = false;
            *s.regs.entry(CSR_MSIX_HW_CAUSE).or_default() |= 1 << 5;
        })
    }
}

/// Eine Firmware-Datei mit allem, was der Start verlangt.
pub fn ucode() -> Vec<u8> {
    let mut b = vec![0u8; 4 + 4 + 64 + 4 + 4 + 8];
    b[4..8].copy_from_slice(&0x0a4c_5749u32.to_le_bytes());
    let mut tlv = |typ: u32, data: &[u8]| {
        b.extend_from_slice(&typ.to_le_bytes());
        b.extend_from_slice(&(data.len() as u32).to_le_bytes());
        b.extend_from_slice(data);
        b.resize(b.len().next_multiple_of(4), 0);
    };
    let section = |at: u32, n: usize| [&at.to_le_bytes()[..], &vec![0x5a; n]].concat();
    tlv(19, &section(0x40_0000, 9000));
    tlv(19, &crate::fw::SEP_CPU.to_le_bytes());
    tlv(19, &section(0x50_0000, 5000));
    tlv(19, &crate::fw::SEP_PAGING.to_le_bytes());
    tlv(19, &section(0x60_0000, 100));
    tlv(23, &7u32.to_le_bytes());
    tlv(52, &[1; 300]);
    b
}

impl State {
    fn reg(&self, r: u64) -> u32 {
        self.regs.get(&r).copied().unwrap_or(0)
    }

    /// Ein Zugriff; `true`: die Karte ist nicht mehr da.
    fn access(&mut self) -> bool {
        self.accesses += 1;
        self.us += 1;
        let gone = self.gone_at.is_some_and(|n| self.accesses > n);
        self.runs &= !gone;
        gone
    }

    fn get(&mut self, at: u64, n: usize) -> Vec<u8> {
        let found = self.memory.range(..=at).next_back().and_then(|(b, m)| m.get((at - b) as usize..(at - b) as usize + n));
        let v = found.map(|m| m.to_vec());
        self.wrong += u32::from(v.is_none());
        v.unwrap_or_else(|| vec![0; n])
    }

    fn put(&mut self, at: u64, bytes: &[u8]) {
        let Some((b, m)) = self.memory.range_mut(..=at).next_back() else { return self.wrong += 1 };
        match m.get_mut((at - b) as usize..(at - b) as usize + bytes.len()) {
            Some(m) => m.copy_from_slice(bytes),
            None => self.wrong += 1,
        }
    }

    fn u64(&mut self, at: u64) -> u64 {
        u64::from_le_bytes(self.get(at, 8).try_into().unwrap())
    }

    /// Die Firmware legt ein Paket in den nächsten freien Empfangspuffer.
    fn packet(&mut self, cmd: u8, group: u8, seq: u16, payload: &[u8]) {
        let info = self.reg(0x118) as u64 | (self.reg(0x11c) as u64) << 32;
        let (stts, used, scratch) = (self.u64(info + 16), self.u64(info + 60), self.u64(info + 88));
        let bd = self.u64(scratch + 48);
        let slot = self.get(bd + (self.taken % RX_SLOTS) as u64 * 16, 16);
        self.taken += 1;
        let buf = u64::from_le_bytes(slot[8..16].try_into().unwrap());
        let mut p = ((4 + payload.len()) as u32).to_le_bytes().to_vec();
        p.extend_from_slice(&[cmd, group]);
        p.extend_from_slice(&seq.to_le_bytes());
        p.extend_from_slice(payload);
        self.put(buf, &p);
        self.put(used + self.closed as u64 * 4, &slot[..2]);
        self.closed = (self.closed + 1) % RX_SLOTS as u16;
        let closed = self.closed;
        self.put(stts, &closed.to_le_bytes());
    }

    /// Befehle bis zum Schreibzeiger `end` beantworten.
    fn work(&mut self, end: usize) {
        let info = self.reg(0x118) as u64 | (self.reg(0x11c) as u64) << 32;
        let ring = self.u64(info + 52);
        while self.runs && self.done != end {
            let at = self.u64(ring + (self.done % CMD_SLOTS) as u64 * 256 + 4);
            self.done = (self.done + 1) % 65536;
            self.commands += 1;
            if matches!(self.bad, Bad::NoAnswer(n) if self.commands > n) {
                return;
            }
            let c = self.get(at, 4);
            self.packet(c[0], c[1], u16::from_le_bytes([c[2], c[3]]), &[0; 32]);
            if (c[1], c[0]) == (1, 0x6a) {
                self.packet(0x4, 0, 0x8000, &[0; 4]); // INIT_COMPLETE
            }
        }
    }

    fn control(&mut self, v: u32) {
        if v & GP_SW_RESET != 0 {
            let keep: Vec<_> = [CSR_HW_REV, 0x38, 0x3c].iter().map(|r| (*r, self.reg(*r))).collect();
            self.regs = keep.into_iter().collect();
            (self.runs, self.done, self.closed, self.taken) = (false, 0, 0, 0);
            return;
        }
        let mut now = v & !(GP_MAC_STATUS | GP_MASTER_IS_OFF);
        if v & (GP_MAC_INIT | GP_BZ_MAC_ACCESS_REQ) != 0 && self.bad != Bad::NoClock {
            now |= GP_MAC_STATUS;
        }
        if v & GP_MASTER_OFF != 0 && self.bad != Bad::MasterStuck {
            now |= GP_MASTER_IS_OFF;
            self.runs = false;
        }
        self.regs.insert(CSR_GP_CNTRL, now);
        if v & GP_ROM_START != 0 && v & GP_MASTER_OFF == 0 && !self.runs {
            self.runs = true;
            // (die Kontext-Information liest die Karte gleich)
            let info = self.reg(0x118) as u64 | (self.reg(0x11c) as u64) << 32;
            self.u64(info + 88);
            if self.bad != Bad::NoAlive {
                self.regs.insert(CSR_INT, 1);
            }
        }
    }
}

impl Platform for Bench {
    fn now_ms(&self) -> u64 {
        with(|s| {
            s.us += 1;
            s.us / 1000
        })
    }
    fn pause(&self) {
        with(|s| s.us += 100)
    }
    fn sleep_us(&self, us: u64) {
        with(|s| s.us += us)
    }
    fn log(&self, _: &str) {}
    fn read32(&self, off: u64) -> u32 {
        with(|s| if s.access() { u32::MAX } else { s.reg(off) })
    }
    fn write32(&self, off: u64, v: u32) {
        with(|s| {
            if s.access() {
                return;
            }
            match off {
                // Ursachen werden mit Einsen gelöscht
                CSR_INT | CSR_MSIX_HW_CAUSE => {
                    let old = s.reg(off);
                    s.regs.insert(off, old & !v);
                }
                0x000 if s.bad == Bad::NotReady => {
                    s.regs.insert(off, v & !0x0040_0000);
                }
                CSR_GP_CNTRL => s.control(v),
                // Schreibzeiger: Empfangspuffer (Warteschlange 512) oder Befehle (Warteschlange 0)
                0x460 if v >> 16 == 512 => {
                    if s.runs && s.taken == 0 {
                        s.packet(0x1, 0, 0x8000, &[0; 160]); // ALIVE
                    }
                }
                0x460 if v >> 16 == 0 => s.work(v as usize),
                _ => _ = s.regs.insert(off, v),
            }
        })
    }
    fn dma(&self, pages: usize) -> Option<u64> {
        with(|s| {
            let at = s.next;
            s.next += pages as u64 * 4096 + 4096;
            s.memory.insert(at, vec![0; pages * 4096]);
            Some(at)
        })
    }
    fn dma_reset(&self) {
        with(|s| {
            // eine laufende Karte verlöre den Speicher unter ihren Händen
            s.wrong += u32::from(s.runs);
            s.memory.clear();
        })
    }
    fn dma_write(&self, addr: u64, bytes: &[u8]) {
        with(|s| s.put(addr, bytes))
    }
    fn dma_read(&self, addr: u64, out: &mut [u8]) {
        let v = with(|s| s.get(addr, out.len()));
        out.copy_from_slice(&v);
    }
    fn restart(&self) {
        with(|s| s.restarts += 1)
    }
    fn wide(&self) -> bool {
        false
    }
}
