//! What the drive says about itself, and that it erases itself (`rawpart/platte.rs`, OFFEN-PLAN 9.9a, 9.9c): IDENTIFY,
//! SMART, ATA Security (ACS-4; the values are in `ultar_ringe::pflege`). SECURITY ERASE UNIT takes minutes to hours: it
//! is sent and not waited for – the block layer's lock is free meanwhile – and every other command fails until the
//! drive has answered ([`Disk::stand`]).

use super::{r, w, wait, Disk, Ende, ATA_IDENTIFY, IS_TFES, P_CI, P_IS, P_TFD};
use crate::driver::Result;
use crate::rawpart::platte::{Art, Pflege};
use ultar_ringe::pflege as ata;

/// The device's last register FIS in the area for received FISes (AHCI 1.3.1, 4.2.1): LBA middle and high.
const D2H_LBA_MITTE: u64 = 0x400 + 0x40 + 5;

impl Disk {
    pub(super) fn pflege(&mut self, what: Pflege, data: &mut [u8]) -> Option<Result<usize>> {
        Some(match what {
            Pflege::Kennung => self.auskunft(ATA_IDENTIFY, 0, data.get_mut(..512)?),
            Pflege::Gesundheit => self.gesundheit(data.get_mut(..514)?),
            Pflege::Loeschen(Art::Ata(thorough)) => self.loeschen(thorough),
            Pflege::Stand => self.stand(),
            Pflege::Raum | Pflege::Saeuberung | Pflege::Loeschen(Art::Nvme(_)) => return None,
        })
    }

    fn auskunft(&mut self, cmd: u16, lba: u64, data: &mut [u8]) -> Result<usize> {
        self.ata(cmd, lba, 1, 512)?;
        // SAFETY: the command filled the first 512 bytes of this port's DMA buffer; it is over.
        unsafe { core::ptr::copy_nonoverlapping(self.data as *const u8, data.as_mut_ptr(), data.len().min(512)) };
        Ok(512)
    }

    /// The SMART data and, behind them, the drive's own verdict (LBA middle and high).
    fn gesundheit(&mut self, data: &mut [u8]) -> Result<usize> {
        self.auskunft(ata::ATA_SMART_DATEN, ata::ATA_SMART_LBA, &mut data[..512])?;
        self.ata(ata::ATA_SMART_URTEIL, ata::ATA_SMART_LBA, 0, 512)?;
        for (i, b) in data[512..514].iter_mut().enumerate() {
            // SAFETY: the port's page for received FISes (`clb`, mapped and DMA-coherent); no command runs.
            *b = unsafe { core::ptr::read_volatile((self.clb + D2H_LBA_MITTE + i as u64) as *const u8) };
        }
        Ok(514)
    }

    /// A command that gives the drive the block with the password.
    fn mit_kennwort(&mut self, thorough: bool) {
        let block = ata::ata_kennwort(thorough);
        // SAFETY: 512 bytes into the first page of this port's DMA buffer; no command runs.
        unsafe { core::ptr::copy_nonoverlapping(block.as_ptr(), self.data as *mut u8, block.len()) };
    }

    fn loeschen(&mut self, thorough: bool) -> Result<usize> {
        self.mit_kennwort(false);
        self.ata(ata::ATA_KENNWORT_SETZEN, 0, 0, 512)?;
        self.ata(ata::ATA_LOESCHEN_VORBEREITEN, 0, 0, 512)?;
        self.mit_kennwort(thorough);
        let p = self.port;
        if !wait(|| r(p + P_TFD) & super::TFD_BUSY == 0, 1000) {
            return Err("SATA: the drive is busy".into());
        }
        crate::kprintln!("[ahci] {}: erases itself", self.name);
        self.absenden(ata::ATA_LOESCHEN, 0, 0, 512);
        self.loescht = true;
        Ok(0)
    }

    /// 1: the drive still erases itself, 0: done (or it never did). After a failure its password is lifted again.
    fn stand(&mut self) -> Result<usize> {
        let p = self.port;
        if !self.loescht {
            return Ok(0);
        }
        if r(p + P_CI) & 1 != 0 && r(p + P_IS) & IS_TFES == 0 {
            return Ok(1);
        }
        let (is, tfd) = (r(p + P_IS), r(p + P_TFD));
        w(p + P_IS, is);
        if let Some((hba_is, bit)) = self.irq {
            w(hba_is, bit);
        }
        self.loescht = false;
        if is & IS_TFES == 0 && tfd & 1 == 0 {
            return Ok(0);
        }
        self.port_neu("secure erase")?;
        self.mit_kennwort(false);
        let _ = self.ata(ata::ATA_KENNWORT_AUFHEBEN, 0, 0, 512);
        Err(alloc::format!("ATA-Fehler (TFD {tfd:#x})"))
    }
}

/// Whether `cmd` gives data to the drive (the write bit of its command header).
pub(super) fn schreibt(cmd: u16) -> bool {
    matches!(cmd, super::ATA_WRITE_DMA_EXT | ata::ATA_KENNWORT_SETZEN | ata::ATA_LOESCHEN | ata::ATA_KENNWORT_AUFHEBEN)
}

impl From<Ende> for alloc::string::String {
    fn from(e: Ende) -> Self {
        match e {
            Ende::Fehler(tfd) => alloc::format!("ATA-Fehler (TFD {tfd:#x})"),
            Ende::Still(what) => what.into(),
        }
    }
}
