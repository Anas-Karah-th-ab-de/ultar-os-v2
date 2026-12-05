//! Installation in the A/B layout (`ultar_slots::layout`): the medium carries the loader on
//! `ULTAR-EFI`, the kernel image on `ultar-kernel`, the system on `ultar-compat` and the data
//! partition `ultar-data`. On the target this becomes:
//!
//! ```text
//! ULTAR-EFI       copy of the medium's (loader only)
//! ULTAR-BOOTCTL   1 MiB: factory slot table in both copies, empty slot records
//! ultar-kernel-a  copy of ultar-kernel          ultar-kernel-b  same size, start zeroed
//! ultar-system-a  copy of ultar-compat          ultar-system-b  same size, start zeroed
//! ultar-data      copy of the medium's
//! ```
//!
//! Slot sizes leave room for later releases: a kernel slot is at least 32 MiB, a system slot
//! twice the medium's system (at least 64 MiB). An installation from before A/B on the target
//! disk is replaced as a whole after the confirmation screen (which says the disk is erased);
//! there is no in-place migration (see docs/integration/boot-ab.md).

use super::{t, Platte, Ui, BLOCK, BLOCK_SEKT};
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use ultar_slots::gpt::Header;
use ultar_slots::install::{self, Fill, Source, SourceError, Target, BACK_BYTES, FRONT_BYTES, MIB, PARTS, SRC_KERNEL};
use ultar_slots::layout::BOOTCTL_INSTALL_BYTES;

/// Whether the medium carries an A/B installation.
pub(super) fn is_source(q: &Platte) -> bool {
    q.teile.iter().any(|t| t.name == SRC_KERNEL)
}

/// The target layout for medium `q` (`ultar_slots::install::plan`); `Err` names what the medium lacks.
pub(super) fn plan(q: &Platte) -> Result<[Target; PARTS], String> {
    Source::find(|name| q.teile.iter().find(|t| t.name == name).map(|t| (t.first, t.last)))
        .map(|source| install::plan(&source))
        .map_err(|e| match e {
            SourceError::Missing(name) => alloc::format!("medium without {name}"),
            SourceError::Inverted(name) => alloc::format!("medium: {name} ends before it starts"),
        })
}

/// The 1 MiB image of `ULTAR-BOOTCTL`: the factory table in both copies, empty records.
fn bootctl_image() -> Vec<u8> {
    let mut img = vec![0u8; BOOTCTL_INSTALL_BYTES as usize];
    install::bootctl_image(&mut img);
    img
}

/// Protective MBR + primary GPT (front, LBA 0..33) and backup GPT (back) for `plan` on a disk
/// of `n` sectors; returns (front, back, first sector of back). `None`: the disk is too small.
fn gpt(plan: &[Target; PARTS], n: u64) -> Option<(Vec<u8>, Vec<u8>, u64)> {
    let mut guids = [[0u8; 16]; PARTS];
    for guid in guids.iter_mut() {
        *guid = super::zufall16();
    }
    let (mut front, mut back) = (vec![0u8; FRONT_BYTES], vec![0u8; BACK_BYTES]);
    let back_lba = install::gpt(plan, n, &guids, super::zufall16(), front.first_chunk_mut()?, back.first_chunk_mut()?)?;
    Some((front, back, back_lba))
}

impl Ui {
    /// Copies and verifies one medium range to the target (progress shown on the way).
    fn ab_copy(&mut self, q: &Platte, z: &Platte, part: &Target, range: (u64, u64), done: &mut u64, total: u64) -> Result<(), String> {
        for verify in [false, true] {
            self.phase_setzen(alloc::format!("{} {}", t(self.lang, if verify { "ph_verify" } else { "ph_copy" }), part.name));
            let mut lba = range.0;
            while lba <= range.1 {
                let n = (range.1 - lba + 1).min(BLOCK_SEKT);
                let mut buf = vec![0u8; n as usize * 512];
                let target = part.first + (lba - range.0);
                let mut b = BLOCK.lock();
                b[q.idx].read(lba, &mut buf).map_err(|e| alloc::format!("{} read: {e}", q.name))?;
                if verify {
                    let mut back = vec![0u8; buf.len()];
                    b[z.idx].read(target, &mut back).map_err(|e| alloc::format!("{} read: {e}", z.name))?;
                    if back != buf {
                        return Err(alloc::format!("verification failed: {}, sector {lba}", part.name));
                    }
                } else {
                    b[z.idx].write(target, &buf).map_err(|e| alloc::format!("{} write: {e}", z.name))?;
                }
                drop(b);
                lba += n;
                *done += n;
            }
            self.fortschritt = (*done, total);
        }
        Ok(())
    }

    /// Writes `data` at the start of `t` and reads it back.
    fn ab_write(&mut self, z: &Platte, t: &Target, data: &[u8]) -> Result<(), String> {
        let mut b = BLOCK.lock();
        b[z.idx].write(t.first, data).map_err(|e| alloc::format!("{}: {e}", t.name))?;
        let mut back = vec![0u8; data.len()];
        b[z.idx].read(t.first, &mut back).map_err(|e| alloc::format!("{}: {e}", t.name))?;
        if back != data {
            return Err(alloc::format!("verification failed: {}", t.name));
        }
        Ok(())
    }

    /// The A/B installation: partitions, boot control, partition table, device flush.
    pub(super) fn installieren_ab(&mut self, q: Platte, z: Platte) -> Result<(), String> {
        let plan = plan(&q)?;
        if z.sectors < install::needed(&plan) {
            return Err(alloc::format!("target disk too small ({} MB)", z.mb));
        }
        crate::kprintln!("[installation] A/B: {} -> {} ({} MB)", q.name, z.name, z.mb);
        let total: u64 = install::parts(&plan).map(|t| if let Fill::Copy((f, l)) = t.fill { 2 * (l - f + 1) } else { 0 }).sum::<u64>() + 1;
        let mut done = 0u64;
        // an interrupted installation must not look valid: old partition table first
        self.ab_write(&z, &Target { name: "GPT", first: 0, sectors: 34, type_guid: [0; 16], fill: Fill::Zero }, &vec![0u8; 34 * 512])?;
        for part in install::parts(&plan) {
            match part.fill {
                Fill::Copy(range) => self.ab_copy(&q, &z, part, range, &mut done, total)?,
                Fill::Zero => self.ab_write(&z, part, &vec![0u8; (part.sectors.min(MIB) * 512) as usize])?,
                Fill::BootCtl => self.ab_write(&z, part, &bootctl_image())?,
            }
        }
        self.phase_setzen(String::from(t(self.lang, "ph_gpt")));
        let (front, back, back_lba) = gpt(&plan, z.sectors).ok_or("partition table does not fit the disk")?;
        {
            let mut b = BLOCK.lock();
            b[z.idx].write(back_lba, &back).map_err(|e| alloc::format!("GPT back: {e}"))?;
            b[z.idx].write(0, &front).map_err(|e| alloc::format!("GPT front: {e}"))?;
            if let Err(e) = b[z.idx].flush() {
                crate::kprintln!("[installation] {}: no cache flush ({e}) - writes may still be in the drive cache", z.name);
            }
        }
        let h = super::rd(z.idx, 1, 1).ok_or("GPT read back failed")?;
        Header::parse(&h, 1).map_err(|_| String::from("GPT invalid after writing"))?;
        self.fortschritt = (total, total);
        crate::kprintln!("[installation] fertig: A/B layout, {} partitions, slot A active", install::parts(&plan).count());
        Ok(())
    }
}

