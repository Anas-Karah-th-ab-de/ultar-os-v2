//! Reparieren: das System neu schreiben, die Daten behalten (PRE-PRODUCTION-READY P5.7).
//!
//! Für eine Platte, auf der Ultar schon installiert ist (alle sieben Partitionen des A/B-Layouts
//! nach Namen vorhanden): die Startpartition, `ULTAR-BOOTCTL` und beide Slots werden aus dem
//! Installationsmedium neu geschrieben, **an ihren bisherigen Stellen**; `ultar-data` wird weder
//! gelesen noch geschrieben – verschlüsselt oder nicht, samt LUKS2-Kopf. Die Partitionstabelle
//! bleibt Bit für Bit, wie sie ist (kein GPT-Schreiben). Damit bleiben die Daten auch dann heil,
//! wenn das Schreiben unterbrochen wird; das System danach startet über Slot A, ein halb
//! geschriebener Slot fällt beim geprüften Start auf die Rettung zurück.
//!
//! Regeln wie beim Installieren: nur [`execute_on`] schreibt, und nur mit einer
//! [`RepairConfirmation`] für genau diese Platte und Größe; die Tabelle auf der Platte muss noch
//! die geplante sein ([`EngineError::TargetChanged`] sonst). Reihenfolge: leere Slots B nullen, dann
//! System A, Kern A, Startpartition, zuletzt `ULTAR-BOOTCTL` (Werkszustand: Slot A).
//!
//! Was nicht neu wird: der im TPM versiegelte Datenschlüssel (NV-Index, an PCR 0/2/4/7 gebunden, nicht
//! an den Kern) öffnet `/data` weiter; die Untergrenze gegen ältere Fassungen (UEFI-Variable und TPM)
//! bleibt – ein Medium unter ihr startet nicht (`integration/boot-ab.md`). Die Antworten der
//! Ersteinrichtung bleiben leer: Konten und Einstellungen liegen auf `/data`.
//!
//! Die Tafel dazu (`design/entwuerfe`, `InstallerRepair`) ist ein Entwurf; der Assistent bietet den
//! Modus erst nach ihrer Freigabe an (OFFEN-PLAN P5.7).

use super::answers::Answers;
use super::device::{BlockDevice, FileDevice};
use super::write::Progress;
use super::{existing, read_gpt, read_source, same_device, DiskInfo, EngineError, Existing};
use std::path::{Path, PathBuf};
use ultar_slots::install::{self, Fill, Target};
use ultar_slots::layout;

/// Bytes copied per read/write.
const CHUNK: usize = 1 << 20;

/// What a repair writes where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepairPlan {
    /// Medium path.
    pub source: PathBuf,
    /// Target path.
    pub target: PathBuf,
    /// Target size when planned.
    pub target_bytes: u64,
    /// The partitions rewritten: what goes in (medium range or zero or boot control) at the place of
    /// the existing partition of the same name.
    pub parts: Vec<(Target, Existing)>,
    /// The data partition, left alone.
    pub data: Existing,
    /// The whole partition table as planned (checked again before writing).
    pub table: Vec<Existing>,
}

/// Proof that the user confirmed rewriting the system of exactly this target.
#[derive(Debug)]
pub struct RepairConfirmation {
    target: PathBuf,
    bytes: u64,
}

impl RepairPlan {
    /// The confirmation for this plan: only when the user typed the disk's name as it was shown
    /// (`typed == shown`), the same rule as the erase box of the installation.
    pub fn confirm(&self, shown: &str, typed: &str) -> Option<RepairConfirmation> {
        (!shown.is_empty() && typed == shown).then(|| RepairConfirmation {
            target: self.target.clone(),
            bytes: self.target_bytes,
        })
    }

    /// Bytes the repair copies.
    pub fn copy_bytes(&self) -> u64 {
        self.parts
            .iter()
            .map(|(t, _)| match t.fill {
                Fill::Copy((f, l)) => (l - f + 1) * 512,
                _ => 0,
            })
            .sum()
    }
}

/// Whether `target` carries an Ultar installation that [`plan`] can repair: every partition of the
/// layout by name, the data partition among them.
pub fn possible(target: &DiskInfo) -> bool {
    let Some(table) = &target.table else {
        return false;
    };
    needed_names()
        .iter()
        .all(|n| table.iter().filter(|e| e.name == *n).count() == 1)
}

fn needed_names() -> Vec<&'static str> {
    vec![
        layout::EFI_PART,
        layout::BOOTCTL_PART,
        layout::kernel_part(ultar_slots::Slot::A),
        layout::kernel_part(ultar_slots::Slot::B),
        layout::system_part(ultar_slots::Slot::A),
        layout::system_part(ultar_slots::Slot::B),
        layout::DATA_PART,
    ]
}

/// Plans the repair of the Ultar installation on `target` from `source` (both only read).
pub fn plan(source: &Path, target: &DiskInfo) -> Result<RepairPlan, EngineError> {
    if same_device(source, &target.path) {
        return Err(EngineError::TargetIsSource);
    }
    let table = target.table.clone().ok_or(EngineError::NoTable)?;
    if !possible(target) {
        return Err(EngineError::Repair("installer.repair.not_ultar"));
    }
    let mut src = FileDevice::open_read(source)?;
    let wanted = install::plan(&read_source(&mut src)?);
    let by_name = |n: &str| table.iter().find(|e| e.name == n).cloned();
    let mut parts = Vec::new();
    for t in install::parts(&wanted) {
        if t.name == layout::DATA_PART {
            continue;
        }
        let e = by_name(t.name).ok_or(EngineError::Repair("installer.repair.not_ultar"))?;
        // what goes in must fit the existing partition (an empty slot and the boot control only
        // need their first MiB / their image)
        let need = match t.fill {
            Fill::Copy((f, l)) => (l - f + 1) * 512,
            Fill::Zero => (t.sectors.min(install::MIB)) * 512,
            Fill::BootCtl => layout::BOOTCTL_MIN_BYTES,
        };
        if e.bytes() < need {
            return Err(EngineError::TooSmall(need, e.bytes()));
        }
        parts.push((*t, e));
    }
    let data =
        by_name(layout::DATA_PART).ok_or(EngineError::Repair("installer.repair.not_ultar"))?;
    // the order of writing: empty slots, system, kernel, start partition, boot control last
    let rank = |t: &Target| match t.fill {
        Fill::Zero => 0,
        Fill::Copy(_) if t.name == layout::system_part(ultar_slots::Slot::A) => 1,
        Fill::Copy(_) if t.name == layout::kernel_part(ultar_slots::Slot::A) => 2,
        Fill::Copy(_) => 3,
        Fill::BootCtl => 4,
    };
    parts.sort_by_key(|(t, _)| rank(t));
    Ok(RepairPlan {
        source: source.to_path_buf(),
        target: target.path.clone(),
        target_bytes: target.bytes,
        parts,
        data,
        table,
    })
}

fn verified(
    dst: &mut dyn BlockDevice,
    at: u64,
    data: &[u8],
    what: &'static str,
) -> Result<(), EngineError> {
    dst.write_at(at, data)?;
    let mut back = vec![0u8; data.len()];
    dst.read_at(at, &mut back)?;
    if back != data {
        return Err(EngineError::Verify(what));
    }
    Ok(())
}

/// Writes `plan` from `src` onto `dst`; the data partition and the partition table are not touched.
pub fn execute_on(
    plan: &RepairPlan,
    confirm: &RepairConfirmation,
    src: &mut dyn BlockDevice,
    dst: &mut dyn BlockDevice,
    progress: &mut dyn Progress,
) -> Result<(), EngineError> {
    if confirm.target != plan.target
        || confirm.bytes != plan.target_bytes
        || dst.len() != plan.target_bytes
    {
        return Err(EngineError::TargetChanged);
    }
    let now = read_gpt(dst)
        .map(|(h, e)| existing(&h, &e))
        .ok_or(EngineError::TargetChanged)?;
    if now != plan.table {
        return Err(EngineError::TargetChanged);
    }
    let total = plan.copy_bytes().max(1);
    let mut done = 0u64;
    for (t, e) in &plan.parts {
        write_part(t, e, src, dst, (&mut done, total), progress)?;
    }
    dst.flush()?;
    progress.step(total, total);
    Ok(())
}

/// Writes one partition of the plan at the place of the existing one, read back.
fn write_part(
    t: &Target,
    e: &Existing,
    src: &mut dyn BlockDevice,
    dst: &mut dyn BlockDevice,
    count: (&mut u64, u64),
    progress: &mut dyn Progress,
) -> Result<(), EngineError> {
    let mut buf = vec![0u8; CHUNK];
    let at = e.first * 512;
    match t.fill {
        Fill::Copy((f, l)) => {
            let bytes = (l - f + 1) * 512;
            let mut off = 0u64;
            while off < bytes {
                let n = (bytes - off).min(CHUNK as u64) as usize;
                src.read_at(f * 512 + off, &mut buf[..n])?;
                verified(dst, at + off, &buf[..n], t.name)?;
                off += n as u64;
                *count.0 += n as u64;
                progress.step(*count.0, count.1);
            }
            if t.name == layout::EFI_PART {
                let mut first = [0u8; 1];
                dst.read_at(at, &mut first)?;
                if let Some(b) = ultar_slots::park::unpark(first[0]) {
                    verified(dst, at, &[b], t.name)?;
                }
            }
        }
        Fill::Zero => {
            let n = (t.sectors.min(install::MIB) * 512).min(e.bytes()) as usize;
            verified(dst, at, &vec![0u8; n], t.name)?;
        }
        Fill::BootCtl => {
            let len = (layout::BOOTCTL_INSTALL_BYTES).min(e.bytes()) as usize;
            let mut img = vec![0u8; len];
            if !install::bootctl_image(&mut img) {
                return Err(EngineError::TooSmall(layout::BOOTCTL_MIN_BYTES, e.bytes()));
            }
            // no answers: accounts and settings stay on /data
            let record = Answers::default().encode();
            let end = super::answers::OFFSET + record.len();
            if end <= img.len() {
                img[super::answers::OFFSET..end].copy_from_slice(&record);
            }
            verified(dst, at, &img, t.name)?;
        }
    }
    Ok(())
}

/// Opens medium (read) and target (write) and runs [`execute_on`].
pub fn execute(
    plan: &RepairPlan,
    confirm: &RepairConfirmation,
    progress: &mut dyn Progress,
) -> Result<(), EngineError> {
    if same_device(&plan.source, &plan.target) {
        return Err(EngineError::TargetIsSource);
    }
    let mut src = FileDevice::open_read(&plan.source)?;
    let mut dst = FileDevice::open_write(&plan.target)?;
    execute_on(plan, confirm, &mut src, &mut dst, progress)
}
