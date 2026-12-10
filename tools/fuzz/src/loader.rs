//! Target `loader`: the A/B loader (`kernel/ultar-loader`, the library its `main.rs` binds to UEFI)
//! on a start disk – the partition table (`ultar-slots` GPT, primary and backup), the slot table
//! copies and their durable write, the start loop, and each slot kernel's PE length and signature
//! trailer (`ultar-verity` kernsig/kerncert). Also the slot records the kernel reads. Flag bit 1:
//! 4096-byte blocks (else 512); flag bit 2: the checksums of both GPT headers and entry arrays, of
//! the slot table copies and of the slot records are made right after patching, so the fuzzer gets
//! past them to the fields behind.

use crate::image::{self, read_at};
use std::sync::OnceLock;
use ultar_loader::boot::{self, Start};
use ultar_loader::disk::{find_parts, Disk, DiskError, MAX_BLOCK};
use ultar_loader::image::{kernel_extent, read_kernel};
use ultar_slots::gpt::{build_entry, build_header, Header};
use ultar_slots::layout::{kernel_part, BOOTCTL_PART, META_OFFSETS, TABLE_COPY_OFFSETS};
use ultar_slots::meta::{SlotRecord, META_LEN};
use ultar_slots::{crc32, Slot, SlotFlags, SlotTable};
use ultar_verity::kernsig::{self, Role};
use ultar_verity::pe;

/// Largest disk.
pub const MAX: usize = 4 << 20;
/// Flag: 4096-byte blocks.
pub const BIG_BLOCKS: u8 = 2;
/// Flag: make the checksums right.
pub const FIX_CRC: u8 = 4;

const MIB: usize = 1 << 20;
const BOOTCTL_AT: usize = MIB;
const BOOTCTL_LEN: usize = 128 * 1024;

struct Mem {
    bs: usize,
    bytes: Vec<u8>,
}

impl Disk for Mem {
    fn block_size(&self) -> usize {
        self.bs
    }
    fn last_block(&self) -> u64 {
        (self.bytes.len() / self.bs) as u64 - 1
    }
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), DiskError> {
        let at = lba.checked_mul(self.bs as u64).ok_or(DiskError)?;
        read_at(&self.bytes, at, buf).then_some(()).ok_or(DiskError)
    }
    fn write(&mut self, lba: u64, buf: &[u8]) -> Result<(), DiskError> {
        let at = lba
            .checked_mul(self.bs as u64)
            .and_then(|a| usize::try_from(a).ok())
            .ok_or(DiskError)?;
        let end = at
            .checked_add(buf.len())
            .filter(|e| *e <= self.bytes.len())
            .ok_or(DiskError)?;
        self.bytes[at..end].copy_from_slice(buf);
        Ok(())
    }
    fn flush(&mut self) -> Result<(), DiskError> {
        Ok(())
    }
}

/// A signed start image: a PE32+ header, one section, the trailer behind it.
pub fn kernel_image(version: u64) -> Vec<u8> {
    let mut b = vec![0u8; 4096];
    b[..2].copy_from_slice(b"MZ");
    b[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
    b[0x80..0x84].copy_from_slice(b"PE\0\0");
    let coff = 0x84;
    b[coff..coff + 2].copy_from_slice(&pe::MACHINE.to_le_bytes());
    b[coff + 2..coff + 4].copy_from_slice(&1u16.to_le_bytes());
    b[coff + 16..coff + 18].copy_from_slice(&240u16.to_le_bytes());
    let opt = coff + 20;
    b[opt..opt + 2].copy_from_slice(&0x20Bu16.to_le_bytes());
    b[opt + 60..opt + 64].copy_from_slice(&0x400u32.to_le_bytes());
    b[opt + 108..opt + 112].copy_from_slice(&16u32.to_le_bytes());
    let s = opt + 240;
    b[s..s + 5].copy_from_slice(b".text");
    b[s + 16..s + 20].copy_from_slice(&0xC00u32.to_le_bytes());
    b[s + 20..s + 24].copy_from_slice(&0x400u32.to_le_bytes());
    b[0x400..].fill(0xCC);
    let trailer = kernsig::trailer(&b, Role::Kernel, version, &crate::TEST_SECRET);
    b.extend_from_slice(&trailer);
    b
}

/// A start disk of 4 MiB: GPT (primary and backup) with `ULTAR-BOOTCTL` (factory table in both
/// copies, a slot record for A) and two kernel partitions holding signed images.
fn build(bs: usize) -> Vec<u8> {
    let mut d = vec![0u8; MAX];
    let b = |bytes: usize| (bytes / bs) as u64;
    let mut entries = vec![0u8; 128 * 128];
    let parts = [
        (BOOTCTL_PART, BOOTCTL_AT, BOOTCTL_AT + BOOTCTL_LEN),
        (kernel_part(Slot::A), 2 * MIB, 3 * MIB),
        (kernel_part(Slot::B), 3 * MIB, 4 * MIB - 64 * 1024),
    ];
    for (i, (name, first, end)) in parts.iter().enumerate() {
        build_entry(
            &mut entries[i * 128..],
            [0xAF; 16],
            [i as u8 + 1; 16],
            b(*first),
            b(*end) - 1,
            name,
        );
    }
    let ent_blocks = (entries.len() / bs) as u64;
    let last = b(MAX) - 1;
    let mut h = Header {
        my_lba: 1,
        alternate_lba: last,
        first_usable: 2 + ent_blocks,
        last_usable: last - 1 - ent_blocks,
        entries_lba: 2,
        entry_count: 128,
        entry_size: 128,
        entries_crc: crc32(&entries),
        disk_guid: [9; 16],
    };
    d[bs..bs + 512].copy_from_slice(&build_header(&h, &entries));
    d[2 * bs..2 * bs + entries.len()].copy_from_slice(&entries);
    h.my_lba = last;
    h.alternate_lba = 1;
    h.entries_lba = last - ent_blocks;
    let at = h.entries_lba as usize * bs;
    d[at..at + entries.len()].copy_from_slice(&entries);
    let at = last as usize * bs;
    d[at..at + 512].copy_from_slice(&build_header(&h, &entries));
    for off in TABLE_COPY_OFFSETS {
        let at = BOOTCTL_AT + off as usize;
        d[at..at + 64].copy_from_slice(&SlotTable::factory().encode());
    }
    let record = SlotRecord {
        slot: Slot::A,
        verity_root: Some([7; 32]),
    }
    .encode();
    let at = BOOTCTL_AT + META_OFFSETS[0] as usize;
    d[at..at + META_LEN].copy_from_slice(&record);
    for (at, version) in [(2 * MIB, 5), (3 * MIB, 4)] {
        let image = kernel_image(version);
        d[at..at + image.len()].copy_from_slice(&image);
    }
    d
}

fn base(bs: usize) -> &'static [u8] {
    static SMALL: OnceLock<Vec<u8>> = OnceLock::new();
    static BIG: OnceLock<Vec<u8>> = OnceLock::new();
    if bs == 512 { &SMALL } else { &BIG }.get_or_init(|| build(bs))
}

fn le32(b: &[u8], o: usize) -> usize {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) as usize
}

/// The checksums of the GPT header in block `lba` and of its entry array, if it has the signature.
fn fix_gpt(bytes: &mut [u8], bs: usize, lba: usize) {
    let at = lba * bs;
    if bytes.get(at..at + 8) != Some(b"EFI PART") {
        return;
    }
    let block = &bytes[at..at + bs];
    let size = le32(block, 12).clamp(92, bs);
    let entries_at = u64::from_le_bytes(block[72..80].try_into().unwrap_or_default());
    let len = le32(block, 80).saturating_mul(le32(block, 84));
    let entries = entries_at
        .checked_mul(bs as u64)
        .and_then(|a| usize::try_from(a).ok());
    if let Some(e) = entries.filter(|e| len <= 64 * 1024 && e.saturating_add(len) <= bytes.len()) {
        let crc = crc32(&bytes[e..e + len]);
        bytes[at + 88..at + 92].copy_from_slice(&crc.to_le_bytes());
    }
    bytes[at + 16..at + 20].fill(0);
    let crc = crc32(&bytes[at..at + size]);
    bytes[at + 16..at + 20].copy_from_slice(&crc.to_le_bytes());
}

/// The checksum (last 4 of 64 bytes) of the record at `at`, if it lies on the disk.
fn fix_record(bytes: &mut [u8], at: Option<u64>) {
    let Some(at) = at
        .and_then(|a| usize::try_from(a).ok())
        .filter(|a| a.saturating_add(64) <= bytes.len())
    else {
        return;
    };
    let crc = crc32(&bytes[at..at + 60]);
    bytes[at + 60..at + 64].copy_from_slice(&crc.to_le_bytes());
}

/// The seeds: both block sizes unchanged, a pending trial of B, a damaged primary table.
pub fn seeds() -> Vec<Vec<u8>> {
    let mut trial = SlotTable::factory();
    trial.flags[1] = SlotFlags {
        bootable: true,
        successful: false,
    };
    trial.trial = Some((Slot::B, 3));
    trial.seq = 9;
    let patch = |at: usize, bytes: &[u8]| {
        let mut s = image::unchanged(0);
        s.extend_from_slice(&(at as u32).to_le_bytes());
        s.extend_from_slice(&(bytes.len() as u16).to_le_bytes());
        s.extend_from_slice(bytes);
        s
    };
    vec![
        image::unchanged(0),
        image::unchanged(BIG_BLOCKS),
        patch(BOOTCTL_AT + TABLE_COPY_OFFSETS[1] as usize, &trial.encode()),
        patch(512 + 16, &[0xFF; 4]),
        {
            let mut s = patch(2 * 512 + 128 + 32, &[0x10, 0x10]);
            s[0] |= FIX_CRC;
            s
        },
    ]
}

/// Finds the partitions, reads the slot records, runs the start loop; every start checks the slot's
/// kernel as the loader does before it gives the image to the firmware.
pub fn run(data: &[u8]) {
    let flags = data.first().copied().unwrap_or(0);
    let bs = if flags & BIG_BLOCKS != 0 { 4096 } else { 512 };
    let mut bytes = image::decode(data, base(bs), MAX).bytes;
    bytes.truncate(bytes.len() / bs * bs);
    if bytes.is_empty() {
        return;
    }
    if flags & FIX_CRC != 0 {
        let last = bytes.len() / bs - 1;
        fix_gpt(&mut bytes, bs, 1);
        fix_gpt(&mut bytes, bs, last);
    }
    let mut disk = Mem { bs, bytes };
    let mut scratch = vec![0u8; 64 * 1024];
    let Ok(parts) = find_parts(&mut disk, &mut scratch) else {
        return;
    };
    if flags & FIX_CRC != 0 {
        let first = parts.bootctl.first_lba.checked_mul(bs as u64);
        for off in TABLE_COPY_OFFSETS.into_iter().chain(META_OFFSETS) {
            fix_record(&mut disk.bytes, first.and_then(|f| f.checked_add(off)));
        }
    }
    for (i, slot) in [Slot::A, Slot::B].into_iter().enumerate() {
        let at = parts
            .bootctl
            .first_lba
            .checked_mul(bs as u64)
            .and_then(|a| a.checked_add(META_OFFSETS[i]));
        let mut record = [0u8; META_LEN];
        if at.is_some_and(|at| read_at(&disk.bytes, at, &mut record)) {
            let _ = SlotRecord::decode(&record, slot);
        }
    }
    let keys = [kernsig::public_key(&crate::TEST_SECRET)];
    let mut block = vec![0u8; MAX_BLOCK];
    let mut head = vec![0u8; pe::HEADER_READ];
    let mut start = |d: &mut Mem, s: Start| {
        let Some(entry) = parts.kernel(s.slot) else {
            return;
        };
        let Ok(ext) = kernel_extent(d, &entry, &mut head) else {
            return;
        };
        if ext.read <= d.bytes.len() {
            let mut buf = vec![0u8; ext.read];
            let _ = read_kernel(d, &entry, ext, &mut buf, &keys);
        }
    };
    let _ = boot::run(&mut disk, &parts, &mut block, &mut start);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_base_disks_start_a_signed_kernel() {
        for bs in [512, 4096] {
            let mut disk = Mem {
                bs,
                bytes: base(bs).to_vec(),
            };
            let mut scratch = vec![0u8; 64 * 1024];
            let parts = find_parts(&mut disk, &mut scratch).unwrap();
            let mut block = vec![0u8; MAX_BLOCK];
            let start = boot::decide(&mut disk, &parts, &mut block).unwrap();
            assert_eq!(start.slot, Slot::A);
            let entry = parts.kernel(Slot::A).unwrap();
            let mut head = vec![0u8; pe::HEADER_READ];
            let ext = kernel_extent(&mut disk, &entry, &mut head).unwrap();
            let mut buf = vec![0u8; ext.read];
            let keys = [kernsig::public_key(&crate::TEST_SECRET)];
            assert_eq!(
                read_kernel(&mut disk, &entry, ext, &mut buf, &keys)
                    .unwrap()
                    .version,
                5
            );
        }
        for s in seeds() {
            run(&s);
        }
    }
}
