//! Start-image signature (P3.2/P3.5) and the fallback of a regular start, on the in-memory disk of
//! `boot_tests.rs`.

use super::*;

use crate::image::{self, ImageError};
use ultar_verity::kerncert;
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
            Err(ImageError::Signature(KernSigError::UnknownRoot))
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
            Err(ImageError::Signature(KernSigError::UnknownRoot))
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
        assert_eq!(r, Err(KernSigError::UnknownRoot));
    }
    assert!(kernsig::check(&region, Role::Kernel, Keys::builtin(true).as_slice()).is_ok());
}

/// Kernel image signed by the subkey `[8; 32]` under a certificate of `root` for `from..=until`
/// (the image's version is 42).
fn chained_kernel(root: &[u8; 32], from: u64, until: u64) -> Vec<u8> {
    let sub = [8u8; 32];
    let cert = kerncert::certificate(root, &kernsig::public_key(&sub), 1, from, until);
    let mut b = pe_image(0x4000);
    let t = kernsig::trailer_with(&b, Role::Kernel, 42, &sub, &cert);
    b.extend_from_slice(&t);
    b
}

#[test]
fn a_kernel_of_a_certified_subkey_starts_only_inside_its_versions() {
    let keys = test_keys();
    let mut d = disk(512, MIB);
    put_kernel(&mut d, Slot::A, &chained_kernel(&KEY, 40, 50));
    assert_eq!(load(&mut d, Slot::A, &keys), Ok(0x4000));
    // the version 42 is past the certificate's last version: the subkey is dead
    put_kernel(&mut d, Slot::A, &chained_kernel(&KEY, 1, 41));
    assert_eq!(
        load(&mut d, Slot::A, &keys),
        Err(ImageError::Signature(KernSigError::CertRange))
    );
    // a certificate of a root this loader does not trust
    put_kernel(&mut d, Slot::A, &chained_kernel(&[6; 32], 0, u64::MAX));
    assert_eq!(
        load(&mut d, Slot::A, &keys),
        Err(ImageError::Signature(KernSigError::UnknownRoot))
    );
}
