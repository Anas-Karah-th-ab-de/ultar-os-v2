//! What the drive says about itself, and that it erases itself (`rawpart/platte.rs`, OFFEN-PLAN 9.9a, 9.9c): the few
//! admin commands of `ultar_ringe::pflege`. A Format NVM takes as long as the drive needs (seconds, on some minutes):
//! it is sent and not waited for – the block layer's lock is free meanwhile – and every other command to this drive
//! fails until its completion was found ([`Nvme::stand`]).

use super::{r32, rd, w32, Ende, Nvme, QN};
use crate::driver::Result;
use crate::rawpart::platte::{Art, Pflege};
use core::sync::atomic::{fence, Ordering};
use ultar_ringe::nvme::{einordnen, Eintrag};
use ultar_ringe::pflege::{nvme_identify, nvme_loeschen, nvme_protokoll, NvmeArt};

/// Command ids of this module (the driver's own admin commands use 1 to 4).
const CID_AUSKUNFT: u32 = 0x10 << 16;
const CID_LOESCHEN: u16 = 0x11;

impl Nvme {
    pub(super) fn pflege(&mut self, what: Pflege, data: &mut [u8]) -> Option<Result<usize>> {
        let (cmd, len) = match what {
            Pflege::Kennung => (nvme_identify(1, 0), 4096),
            Pflege::Raum => (nvme_identify(0, self.nsid), 4096),
            Pflege::Gesundheit => (nvme_protokoll(0x02, 512), 512),
            Pflege::Saeuberung => (nvme_protokoll(0x81, 512), 512),
            Pflege::Loeschen(Art::Nvme(art)) => return Some(self.loeschen(art)),
            Pflege::Loeschen(Art::Ata(_)) => return None,
            Pflege::Stand => return Some(self.stand()),
        };
        Some(self.auskunft(cmd, data.get_mut(..len)?))
    }

    /// Runs `cmd`, whose answer is at most one page, and copies it to `data`.
    fn auskunft(&mut self, mut cmd: [u32; 16], data: &mut [u8]) -> Result<usize> {
        // the 17th page of `data`, which the start used for Identify
        let page = self.data + 16 * 4096;
        cmd[0] |= CID_AUSKUNFT;
        cmd[6] = page as u32;
        cmd[7] = (page >> 32) as u32;
        self.sicher(|n| n.admin.run(&cmd))?;
        let len = data.len().min(4096);
        // SAFETY: `page` is a page of this controller's DMA buffer; its command completed (`run` waited).
        unsafe { core::ptr::copy_nonoverlapping(page as *const u8, data.as_mut_ptr(), len) };
        Ok(len)
    }

    fn loeschen(&mut self, art: NvmeArt) -> Result<usize> {
        // the block size and layout the name space has now stay (Identify Namespace, FLBAS)
        let mut raum = [0u8; 32];
        self.auskunft(nvme_identify(0, self.nsid), &mut raum)?;
        let mut cmd = nvme_loeschen(art, self.nsid, raum[26]);
        cmd[0] |= u32::from(CID_LOESCHEN) << 16;
        crate::kprintln!("[nvme] {}: erases itself ({art:?})", self.name);
        if matches!(art, NvmeArt::BloeckeLoeschen | NvmeArt::SchluesselVernichten) {
            // answered at once and goes on by itself; how far it is says log page 81h
            return self.sicher(|n| n.admin.run(&cmd)).map(|_| 0);
        }
        self.sicher(|n| {
            n.admin.put(&cmd);
            fence(Ordering::SeqCst);
            w32(n.admin.sq_db, n.admin.sq_tail as u32);
            Ok(())
        })?;
        self.steuerung.loescht = true;
        Ok(0)
    }

    /// 1: the drive still erases itself, 0: done (or it never did).
    fn stand(&mut self) -> Result<usize> {
        if !self.steuerung.loescht {
            return Ok(0);
        }
        let q = &mut self.admin;
        for _ in 0..QN {
            let c = q.cq + q.cq_head as u64 * 16;
            if (rd::<u16>(c + 14) & 1 == 1) != q.phase {
                return Ok(1);
            }
            let entry = einordnen(r32(c), r32(c + 8), r32(c + 12), CID_LOESCHEN, q.qid, QN);
            q.weiter();
            if let Eintrag::Meiner(a) = entry {
                self.steuerung.loescht = false;
                return if a.status == 0 { Ok(0) } else { Err(Ende::Fehler(a.status).into()) };
            }
        }
        Ok(1)
    }
}
