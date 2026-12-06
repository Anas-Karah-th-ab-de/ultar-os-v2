use super::*;
use crate::disk::{find_parts, LayoutError};
use ultar_slots::gpt::{build_entry, build_header, GptError, Header};
use ultar_slots::layout::{self, BOOTCTL_PART};
use ultar_slots::{crc32, SlotFlags};

/// An in-memory disk with a write cache that only `flush` makes durable, and faults.
pub struct MemDisk {
    pub bs: usize,
    pub durable: Vec<u8>,
    pub cache: Vec<(u64, Vec<u8>)>,
    pub fail_writes: bool,
    pub fail_flush: bool,
    pub flushes: usize,
}

impl Disk for MemDisk {
    fn block_size(&self) -> usize {
        self.bs
    }
    fn last_block(&self) -> u64 {
        (self.durable.len() / self.bs) as u64 - 1
    }
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), DiskError> {
        let at = lba as usize * self.bs;
        buf.copy_from_slice(self.durable.get(at..at + buf.len()).ok_or(DiskError)?);
        for (l, data) in &self.cache {
            // reads see cached writes (like a real drive)
            let c = *l as usize * self.bs;
            for (i, b) in data.iter().enumerate() {
                if (at..at + buf.len()).contains(&(c + i)) {
                    buf[c + i - at] = *b;
                }
            }
        }
        Ok(())
    }
    fn write(&mut self, lba: u64, buf: &[u8]) -> Result<(), DiskError> {
        if self.fail_writes {
            return Err(DiskError);
        }
        self.cache.push((lba, buf.to_vec()));
        Ok(())
    }
    fn flush(&mut self) -> Result<(), DiskError> {
        if self.fail_flush {
            return Err(DiskError);
        }
        for (lba, data) in self.cache.drain(..) {
            let at = lba as usize * self.bs;
            self.durable[at..at + data.len()].copy_from_slice(&data);
        }
        self.flushes += 1;
        Ok(())
    }
}

const MIB: u64 = 1024 * 1024;

/// A disk of 64 MiB with ULTAR-BOOTCTL (1 MiB) and two kernel partitions (8 MiB each).
pub fn disk(bs: usize, bootctl_bytes: u64) -> MemDisk {
    let blocks = (64 * MIB) as usize / bs;
    let mut d = MemDisk {
        bs,
        durable: vec![0u8; blocks * bs],
        cache: Vec::new(),
        fail_writes: false,
        fail_flush: false,
        flushes: 0,
    };
    let b = |bytes: u64| bytes / bs as u64;
    let mut entries = vec![0u8; 128 * 128];
    let parts = [
        (BOOTCTL_PART, b(MIB), b(MIB + bootctl_bytes) - 1),
        ("ultar-kernel-a", b(4 * MIB), b(12 * MIB) - 1),
        ("ultar-kernel-b", b(12 * MIB), b(20 * MIB) - 1),
    ];
    for (i, (name, first, last)) in parts.iter().enumerate() {
        build_entry(
            &mut entries[i * 128..],
            [0xAF; 16],
            [i as u8 + 1; 16],
            *first,
            *last,
            name,
        );
    }
    let ent_blocks = (entries.len() / bs) as u64;
    let last = blocks as u64 - 1;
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
    let primary = build_header(&h, &entries);
    d.durable[bs..bs + 512].copy_from_slice(&primary);
    d.durable[2 * bs..2 * bs + entries.len()].copy_from_slice(&entries);
    h.my_lba = last;
    h.alternate_lba = 1;
    h.entries_lba = last - ent_blocks;
    let backup = build_header(&h, &entries);
    let at = h.entries_lba as usize * bs;
    d.durable[at..at + entries.len()].copy_from_slice(&entries);
    d.durable[last as usize * bs..last as usize * bs + 512].copy_from_slice(&backup);
    let table = SlotTable::factory().encode();
    for off in TABLE_COPY_OFFSETS {
        let at = (MIB + off) as usize;
        d.durable[at..at + 64].copy_from_slice(&table);
    }
    d
}

fn set_table(d: &mut MemDisk, t: SlotTable) {
    let at = (MIB + TABLE_COPY_OFFSETS[1]) as usize;
    let mut t = t;
    t.seq = 50;
    d.durable[at..at + 64].copy_from_slice(&t.encode());
}

fn on_disk(d: &mut MemDisk) -> SlotTable {
    let mut scratch = vec![0u8; 64 * 1024];
    let parts = find_parts(d, &mut scratch).unwrap();
    let mut block = vec![0u8; d.bs];
    SlotTable::newest(read_copies(d, &parts, &mut block)).unwrap()
}

fn trial_b() -> SlotTable {
    let mut t = SlotTable::factory();
    t.flags[1] = SlotFlags {
        bootable: true,
        successful: false,
    };
    t.trial = Some((Slot::B, 3));
    t
}

fn decide_on(d: &mut MemDisk) -> Result<Start, Rescue> {
    let mut scratch = vec![0u8; 64 * 1024];
    let parts = find_parts(d, &mut scratch).unwrap();
    let mut block = vec![0u8; d.bs];
    decide(d, &parts, &mut block)
}

#[test]
fn factory_disk_starts_a_without_writing() {
    for bs in [512, 4096] {
        let mut d = disk(bs, MIB);
        assert_eq!(
            decide_on(&mut d),
            Ok(Start {
                slot: Slot::A,
                trial: false,
                stored: true
            })
        );
        assert_eq!(d.flushes, 0, "nothing changed, nothing written");
    }
}

#[test]
fn trial_counts_down_durably_then_falls_back() {
    for bs in [512, 4096] {
        let mut d = disk(bs, MIB);
        set_table(&mut d, trial_b());
        for left in [2u8, 1, 0] {
            assert_eq!(
                decide_on(&mut d),
                Ok(Start {
                    slot: Slot::B,
                    trial: true,
                    stored: true
                })
            );
            assert!(d.cache.is_empty(), "flushed before the start");
            assert_eq!(on_disk(&mut d).trial, Some((Slot::B, left)));
        }
        assert_eq!(
            decide_on(&mut d),
            Ok(Start {
                slot: Slot::A,
                trial: false,
                stored: true
            })
        );
        let t = on_disk(&mut d);
        assert_eq!(
            (t.trial, t.slot(Slot::B).bootable, t.last_booted),
            (None, false, Some(Slot::A))
        );
    }
}

#[test]
fn a_trial_that_cannot_be_recorded_is_not_started() {
    let mut d = disk(512, MIB);
    set_table(&mut d, trial_b());
    d.fail_writes = true;
    assert_eq!(
        decide_on(&mut d),
        Ok(Start {
            slot: Slot::A,
            trial: false,
            stored: false
        })
    );
    d.fail_writes = false;
    d.fail_flush = true;
    assert_eq!(
        decide_on(&mut d),
        Ok(Start {
            slot: Slot::A,
            trial: false,
            stored: false
        })
    );
    d.fail_flush = false;
    d.cache.clear(); // power loss: the unflushed write is gone
    assert_eq!(
        on_disk(&mut d).trial,
        Some((Slot::B, 3)),
        "no attempt was used"
    );
}

#[test]
fn torn_write_keeps_the_current_copy() {
    let mut d = disk(512, MIB);
    set_table(&mut d, trial_b());
    // power loss in the middle of the write of copy 0 (the non-current one)
    let at = (MIB + TABLE_COPY_OFFSETS[0]) as usize;
    d.durable[at + 10..at + 40].fill(0xEE);
    assert_eq!(on_disk(&mut d).trial, Some((Slot::B, 3)));
    assert_eq!(decide_on(&mut d).unwrap().slot, Slot::B);
    assert_eq!(on_disk(&mut d).trial, Some((Slot::B, 2)));
}

#[test]
fn start_loop_spends_the_tries_then_starts_the_old_slot() {
    let mut d = disk(512, MIB);
    set_table(&mut d, trial_b());
    let mut scratch = vec![0u8; 64 * 1024];
    let parts = find_parts(&mut d, &mut scratch).unwrap();
    let mut block = vec![0u8; 512];
    let mut seen = Vec::new();
    let r = run(&mut d, &parts, &mut block, &mut |_, s| {
        seen.push((s.slot, s.trial))
    });
    assert_eq!(
        seen,
        [
            (Slot::B, true),
            (Slot::B, true),
            (Slot::B, true),
            (Slot::A, false)
        ]
    );
    assert_eq!(r, Rescue::KernelUnusable(Slot::A));
    assert!(!on_disk(&mut d).slot(Slot::B).bootable);
}

#[test]
fn rescue_cases() {
    let mut d = disk(512, MIB);
    for off in TABLE_COPY_OFFSETS {
        let at = (MIB + off) as usize;
        d.durable[at] ^= 1;
    }
    assert_eq!(decide_on(&mut d), Err(Rescue::NoTable));
    let mut d = disk(512, MIB);
    let mut t = SlotTable::factory();
    t.flags = [SlotFlags::default(); 2];
    set_table(&mut d, t);
    assert_eq!(decide_on(&mut d), Err(Rescue::NoBootableSlot));
    let mut scratch = vec![0u8; 64 * 1024];
    let parts = find_parts(&mut d, &mut scratch).unwrap();
    let mut block = vec![0u8; 512];
    assert_eq!(
        run(&mut d, &parts, &mut block, &mut |_, _| panic!(
            "nothing may start"
        )),
        Rescue::NoBootableSlot
    );
}

#[test]
fn partition_table_checks() {
    let mut scratch = vec![0u8; 64 * 1024];
    let mut d = disk(512, MIB);
    let p = find_parts(&mut d, &mut scratch).unwrap();
    assert_eq!(p.bootctl.first_lba, 2048);
    assert_eq!(p.kernel(Slot::B).unwrap().first_lba, 12 * 2048);
    assert_eq!(p.disk_guid, [9; 16]);
    // damaged primary header: the backup table is used
    d.durable[512 + 30] ^= 0xFF;
    assert_eq!(find_parts(&mut d, &mut scratch).unwrap(), p);
    // both damaged
    let last = d.durable.len() - 512;
    d.durable[last + 30] ^= 0xFF;
    assert!(matches!(
        find_parts(&mut d, &mut scratch),
        Err(LayoutError::Gpt(_))
    ));
    // too small a boot control partition
    let mut d = disk(512, layout::BOOTCTL_MIN_BYTES - 512);
    assert_eq!(
        find_parts(&mut d, &mut scratch),
        Err(LayoutError::NoBootControl)
    );
    let mut d = disk(512, MIB);
    d.bs = 1000;
    assert_eq!(
        find_parts(&mut d, &mut scratch),
        Err(LayoutError::BlockSize)
    );
    // damaged entry array in the primary table only: backup used
    let mut d = disk(512, MIB);
    d.durable[2 * 512 + 60] ^= 1;
    assert!(find_parts(&mut d, &mut scratch).is_ok());
    assert_eq!(GptError::EntryCrc, GptError::EntryCrc);
}

#[test]
fn missing_boot_control_is_reported() {
    let mut d = disk(512, MIB);
    // rename ULTAR-BOOTCTL in both tables → not found
    let mut scratch = vec![0u8; 64 * 1024];
    for lba in [1u64, d.last_block()] {
        let mut hb = vec![0u8; 512];
        d.read(lba, &mut hb).unwrap();
        let mut h = Header::parse(&hb, lba).unwrap();
        let mut entries = vec![0u8; h.entries_len()];
        d.read(h.entries_lba, &mut entries).unwrap();
        entries[56] = b'X';
        h.entries_crc = crc32(&entries);
        let at = h.entries_lba as usize * 512;
        d.durable[at..at + entries.len()].copy_from_slice(&entries);
        let nb = build_header(&h, &entries);
        d.durable[lba as usize * 512..lba as usize * 512 + 512].copy_from_slice(&nb);
    }
    assert_eq!(
        find_parts(&mut d, &mut scratch),
        Err(LayoutError::NoBootControl)
    );
}

// ---- start-image signature (P3.2/P3.5) and the fallback of a regular start ----

use crate::image::{self, ImageError};
use ultar_verity::kernsig::{self, KernSigError, Keys, Role};

const KEY: [u8; 32] = [5; 32];

fn test_keys() -> Keys {
    let mut k = Keys::empty();
    assert!(k.add(kernsig::public_key(&KEY)));
    k
}

/// A PE32+ image of `len` bytes for this processor.
fn pe_image(len: usize) -> Vec<u8> {
    let mut b = vec![0u8; len];
    b[..2].copy_from_slice(b"MZ");
    b[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
    b[0x80..0x84].copy_from_slice(b"PE\0\0");
    let coff = 0x84;
    b[coff..coff + 2].copy_from_slice(&crate::pe::MACHINE.to_le_bytes());
    b[coff + 2..coff + 4].copy_from_slice(&1u16.to_le_bytes());
    b[coff + 16..coff + 18].copy_from_slice(&240u16.to_le_bytes());
    let opt = coff + 20;
    b[opt..opt + 2].copy_from_slice(&0x20Bu16.to_le_bytes());
    b[opt + 60..opt + 64].copy_from_slice(&0x400u32.to_le_bytes());
    b[opt + 108..opt + 112].copy_from_slice(&16u32.to_le_bytes());
    let s = opt + 240;
    b[s + 16..s + 20].copy_from_slice(&((len - 0x400) as u32).to_le_bytes());
    b[s + 20..s + 24].copy_from_slice(&0x400u32.to_le_bytes());
    for (i, x) in b[0x400..].iter_mut().enumerate() {
        *x = (i % 253) as u8;
    }
    b
}

/// Puts `bytes` at the start of the kernel partition of `slot` (4 MiB / 12 MiB, 8 MiB each).
fn put_kernel(d: &mut MemDisk, slot: Slot, bytes: &[u8]) {
    let at = if slot == Slot::A { 4 * MIB } else { 12 * MIB } as usize;
    d.durable[at..at + 8 * MIB as usize].fill(0);
    d.durable[at..at + bytes.len()].copy_from_slice(bytes);
}

fn signed_kernel(len: usize, role: Role, secret: &[u8; 32]) -> Vec<u8> {
    let mut b = pe_image(len);
    let t = kernsig::trailer(&b, role, 42, secret);
    b.extend_from_slice(&t);
    b
}

/// What the loader's `start_slot` does up to `LoadImage`: read and check the slot's kernel.
fn load(d: &mut MemDisk, slot: Slot, keys: &Keys) -> Result<usize, ImageError> {
    let mut scratch = vec![0u8; 64 * 1024];
    let parts = find_parts(d, &mut scratch).unwrap();
    let entry = parts.kernel(slot).unwrap();
    let ext = image::kernel_extent(d, &entry, &mut scratch)?;
    let mut buf = vec![0u8; ext.read];
    image::read_kernel(d, &entry, ext, &mut buf, keys.as_slice()).map(|s| s.len)
}

#[test]
fn a_kernel_starts_only_with_a_valid_signature() {
    for bs in [512, 4096] {
        let keys = test_keys();
        let mut d = disk(bs, MIB);
        let good = signed_kernel(0x5000, Role::Kernel, &KEY);
        put_kernel(&mut d, Slot::A, &good);
        assert_eq!(load(&mut d, Slot::A, &keys), Ok(0x5000));
        // one changed byte of the image
        let mut bad = good.clone();
        bad[0x4321] ^= 0x10;
        put_kernel(&mut d, Slot::A, &bad);
        assert_eq!(
            load(&mut d, Slot::A, &keys),
            Err(ImageError::Signature(KernSigError::ImageChanged))
        );
        // unsigned: the image alone, the rest of the partition zero
        put_kernel(&mut d, Slot::A, &pe_image(0x5000));
        assert_eq!(
            load(&mut d, Slot::A, &keys),
            Err(ImageError::Signature(KernSigError::Missing))
        );
        // signed with another key, or as the rescue image
        put_kernel(
            &mut d,
            Slot::A,
            &signed_kernel(0x5000, Role::Kernel, &[6; 32]),
        );
        assert_eq!(
            load(&mut d, Slot::A, &keys),
            Err(ImageError::Signature(KernSigError::UnknownKey))
        );
        put_kernel(&mut d, Slot::A, &signed_kernel(0x5000, Role::Rescue, &KEY));
        assert_eq!(
            load(&mut d, Slot::A, &keys),
            Err(ImageError::Signature(KernSigError::WrongRole))
        );
        // the release key alone does not know the test key; an empty partition is no image
        put_kernel(&mut d, Slot::A, &good);
        assert_eq!(
            load(&mut d, Slot::A, &Keys::builtin(false)),
            Err(ImageError::Signature(KernSigError::UnknownKey))
        );
        put_kernel(&mut d, Slot::A, &[]);
        assert_eq!(
            load(&mut d, Slot::A, &keys),
            Err(ImageError::Signature(KernSigError::Image))
        );
    }
}

#[test]
fn an_image_whose_trailer_does_not_fit_the_partition_is_truncated() {
    // image ends 64 bytes before the end of an 8 MiB partition: no room for the trailer
    let ext = image::extent(&pe_image(0x1000), 0x1000 + 64, 512);
    assert_eq!(ext, Err(ImageError::Signature(KernSigError::Truncated)));
    let ext = image::extent(&pe_image(0x1000), 8 * MIB, 512).unwrap();
    assert_eq!((ext.len, ext.read), (0x1000, 0x1200));
    let ext = image::extent(&pe_image(0x1000), 8 * MIB, 4096).unwrap();
    assert_eq!(ext.read, 0x2000);
    // a trailer read short (a buffer that ends inside it)
    let good = signed_kernel(0x1000, Role::Kernel, &KEY);
    let ext = image::Extent {
        len: 0x1000,
        read: good.len(),
    };
    assert_eq!(
        image::check(
            &good[..good.len() - 1],
            ext,
            Role::Kernel,
            test_keys().as_slice()
        ),
        Err(ImageError::Buffer)
    );
    assert!(image::check(&good, ext, Role::Kernel, test_keys().as_slice()).is_ok());
}

fn both_confirmed() -> SlotTable {
    let mut t = SlotTable::factory();
    t.flags = [SlotFlags {
        bootable: true,
        successful: true,
    }; 2];
    t
}

/// The start loop with kernels on the disk: a start "runs" when its kernel passes the check
/// (recorded as `true`; in the loader it never returns then).
fn run_with_kernels(d: &mut MemDisk) -> (Vec<(Slot, bool, bool)>, Rescue) {
    let keys = test_keys();
    let mut scratch = vec![0u8; 64 * 1024];
    let parts = find_parts(d, &mut scratch).unwrap();
    let mut block = vec![0u8; d.bs];
    let mut seen = Vec::new();
    let r = run(d, &parts, &mut block, &mut |disk, s| {
        let ok = load(disk, s.slot, &keys).is_ok();
        seen.push((s.slot, s.trial, ok));
    });
    (seen, r)
}

#[test]
fn a_refused_regular_kernel_falls_back_to_the_confirmed_other_slot_then_to_rescue() {
    let mut d = disk(512, MIB);
    set_table(&mut d, both_confirmed());
    let good = signed_kernel(0x3000, Role::Kernel, &KEY);
    let mut bad = good.clone();
    bad[0x2000] ^= 1;
    put_kernel(&mut d, Slot::A, &bad);
    put_kernel(&mut d, Slot::B, &good);
    let before = on_disk(&mut d);
    let (seen, _) = run_with_kernels(&mut d);
    assert_eq!(seen, [(Slot::A, false, false), (Slot::B, false, true)]);
    assert_eq!(on_disk(&mut d), before, "the fallback writes nothing");
    // both refused: the rescue path follows
    put_kernel(&mut d, Slot::B, &pe_image(0x3000));
    let (seen, r) = run_with_kernels(&mut d);
    assert_eq!(seen, [(Slot::A, false, false), (Slot::B, false, false)]);
    assert_eq!(r, Rescue::KernelUnusable(Slot::A));
    // an unconfirmed other slot (installed, never started successfully) is not tried
    let mut t = both_confirmed();
    t.flags[1].successful = false;
    set_table(&mut d, t);
    put_kernel(&mut d, Slot::B, &good);
    let (seen, r) = run_with_kernels(&mut d);
    assert_eq!(seen, [(Slot::A, false, false)]);
    assert_eq!(r, Rescue::KernelUnusable(Slot::A));
}

#[test]
fn a_changed_trial_kernel_spends_its_attempts_and_the_old_slot_starts() {
    let mut d = disk(512, MIB);
    set_table(&mut d, trial_b());
    let good = signed_kernel(0x3000, Role::Kernel, &KEY);
    let mut bad = good.clone();
    bad[0x1800] ^= 0x40;
    put_kernel(&mut d, Slot::A, &good);
    put_kernel(&mut d, Slot::B, &bad);
    let (seen, _) = run_with_kernels(&mut d);
    assert_eq!(
        seen,
        [
            (Slot::B, true, false),
            (Slot::B, true, false),
            (Slot::B, true, false),
            (Slot::A, false, true)
        ]
    );
    let t = on_disk(&mut d);
    assert!(!t.slot(Slot::B).bootable && t.trial.is_none());
}

#[test]
fn the_laboratory_loader_alone_trusts_the_development_key() {
    let dev = include_str!("../../../system/core/ultar-secure/keys/verity-dev.secret");
    let line = dev
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'))
        .unwrap();
    let mut secret = [0u8; 32];
    assert!(ultar_verity::hex::decode_into(line, &mut secret));
    let region = signed_kernel(0x2000, Role::Kernel, &secret);
    let r = crate::sig::check(&region, Role::Kernel);
    if crate::sig::LAB {
        assert!(r.is_ok());
    } else {
        assert_eq!(r, Err(KernSigError::UnknownKey));
    }
    assert!(kernsig::check(&region, Role::Kernel, Keys::builtin(true).as_slice()).is_ok());
}
