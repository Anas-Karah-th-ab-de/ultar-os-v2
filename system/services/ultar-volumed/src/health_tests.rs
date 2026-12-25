//! Tests of what disks say about themselves (included as `health::tests`): bytes laid out as the
//! standards say; real answers of QEMU's disks are read in `tools/kern-test/platten.sh`.

use super::*;

fn put(b: &mut [u8], at: usize, bytes: &[u8]) {
    b[at..at + bytes.len()].copy_from_slice(bytes);
}

/// An NVMe Identify Controller: what it can do is in `oacs`, `sanicap`, `fna`.
fn controller(oacs: u16, sanicap: u16, fna: u8) -> Vec<u8> {
    let mut b = vec![0u8; 4096];
    b[24..64].fill(b' ');
    put(&mut b, 24, b"Muster  SSD 990 PRO 1TB");
    put(&mut b, 256, &oacs.to_le_bytes());
    put(&mut b, 328, &sanicap.to_le_bytes());
    b[524] = fna;
    put(&mut b, 266, &(273u16 + 82).to_le_bytes());
    b
}

fn nvme_log(warning: u8, celsius: u16, worn: u8, errors: u8) -> Vec<u8> {
    let mut b = vec![0u8; 512];
    b[0] = warning;
    put(&mut b, 1, &(273 + celsius).to_le_bytes());
    (b[3], b[4], b[5]) = (100, 10, worn);
    put(&mut b, 48, &2_000_000u64.to_le_bytes());
    put(&mut b, 128, &12_345u64.to_le_bytes());
    b[160] = errors;
    b
}

#[test]
fn an_nvme_disk_names_itself_and_its_own_ways_of_erasing() {
    let ways = |oacs, sanicap, fna| identity(&controller(oacs, sanicap, fna)).erase;
    let (blocks, key) = (EraseWay::Blocks, EraseWay::Key);
    // Sanitize goes before Format: it also survives a power cut
    let sanitize = [
        (blocks, SelfErase::SanitizeBlocks),
        (key, SelfErase::SanitizeKey),
    ];
    assert_eq!(ways(2, 3, 4), sanitize);
    let format = [(blocks, SelfErase::FormatData), (key, SelfErase::FormatKey)];
    assert_eq!(ways(2, 0, 4), format);
    assert_eq!(ways(2, 0, 0), format[..1]);
    assert_eq!(ways(0, 0, 4), [], "no Format: its bits say nothing");
    let who = identity(&controller(2, 0, 0));
    assert_eq!(
        (who.model.as_str(), who.nvme),
        ("Muster SSD 990 PRO 1TB", true)
    );
    assert_eq!(identity(&[0; 100]), Identity::default());
}

#[test]
fn the_health_of_an_nvme_disk() {
    let who = identity(&controller(2, 0, 0));
    let of = |log: Vec<u8>| health(&who, &log);
    let good = of(nvme_log(0, 41, 3, 0));
    assert_eq!((good.condition, good.reasons.len()), (Condition::Good, 0));
    assert_eq!((good.celsius, good.worn_percent), (Some(41), Some(3)));
    assert_eq!(good.hours, Some(12_345));
    assert_eq!(good.written_bytes, Some(1_024_000_000_000));
    for (log, condition, reason) in [
        (nvme_log(8, 41, 3, 0), Condition::Failing, Reason::ReadOnly),
        (
            nvme_log(4, 41, 3, 0),
            Condition::Failing,
            Reason::OwnVerdict,
        ),
        (nvme_log(1, 41, 3, 0), Condition::Failing, Reason::Spare),
        (nvme_log(0, 41, 104, 0), Condition::Watch, Reason::Worn),
        (nvme_log(0, 41, 3, 2), Condition::Watch, Reason::BadSectors),
        (nvme_log(2, 41, 3, 0), Condition::Watch, Reason::Hot),
        // its own limit, not ours
        (nvme_log(0, 82, 3, 0), Condition::Watch, Reason::Hot),
    ] {
        let h = of(log);
        assert_eq!((h.condition, h.reasons), (condition, vec![reason]));
    }
    assert_eq!(of(nvme_log(0, 75, 3, 0)).condition, Condition::Good);
    assert_eq!(
        of(vec![0; 100]),
        Health::default(),
        "no answer, no judgement"
    );
}

/// ATA IDENTIFY with the words that count here.
fn ata(features: u16, security: u16) -> Vec<u8> {
    let mut b = vec![0u8; 512];
    b[54..94].fill(b' ');
    // the high byte of every word comes first
    let words = b"QEMU HARDDISK ".chunks(2);
    let swapped: Vec<u8> = words.flat_map(|w| [w[1], w[0]]).collect();
    put(&mut b, 54, &swapped);
    put(&mut b, 164, &features.to_le_bytes());
    put(&mut b, 256, &security.to_le_bytes());
    b
}

fn smart(attributes: &[(u8, u8, u64)], verdict: (u8, u8)) -> Vec<u8> {
    let mut b = vec![0u8; 514];
    for (i, (id, value, raw)) in attributes.iter().enumerate() {
        let at = 2 + i * 12;
        (b[at], b[at + 3]) = (*id, *value);
        put(&mut b, at + 5, &raw.to_le_bytes()[..6]);
    }
    (b[512], b[513]) = verdict;
    b
}

#[test]
fn an_ata_disk_erases_itself_only_when_its_security_is_free() {
    let ways = |features, security| identity(&ata(features, security)).erase;
    assert_eq!(ways(2, 0x01), [(EraseWay::Blocks, SelfErase::AtaErase)]);
    assert_eq!(ways(2, 0x21), [(EraseWay::Blocks, SelfErase::AtaEnhanced)]);
    // not there, in use, locked, frozen by the firmware, too many tries
    for (features, security) in [
        (0, 0x01),
        (2, 0),
        (2, 0x03),
        (2, 0x05),
        (2, 0x09),
        (2, 0x11),
    ] {
        assert_eq!(ways(features, security), [], "{security:#x}");
    }
    let who = identity(&ata(0, 0));
    assert_eq!((who.model.as_str(), who.nvme), ("QEMU HARDDISK", false));
}

#[test]
fn the_health_of_an_ata_disk() {
    const GOOD: (u8, u8) = (0x4F, 0xC2);
    let who = identity(&ata(1, 0));
    let of = |a: &[(u8, u8, u64)], v| health(&who, &smart(a, v));
    // the upper bytes of the temperature are the least and the most it ever had
    let warm = (194, 60, 0x0028_000F_0024);
    let h = of(&[(5, 100, 0), (9, 98, 4_000), warm, (231, 88, 0)], GOOD);
    assert_eq!(h.condition, Condition::Good);
    assert_eq!((h.celsius, h.hours), (Some(36), Some(4_000)));
    assert_eq!((h.worn_percent, h.bad_sectors), (Some(12), Some(0)));
    assert_eq!(h.written_bytes, None, "every maker counts in another unit");
    let h = of(&[(5, 100, 3), (197, 100, 2)], GOOD);
    assert_eq!((h.condition, h.bad_sectors), (Condition::Watch, Some(5)));
    assert_eq!(h.reasons, [Reason::BadSectors]);
    let h = of(&[(5, 100, 0)], (0xF4, 0x2C));
    assert_eq!(
        (h.condition, h.reasons),
        (Condition::Failing, vec![Reason::OwnVerdict])
    );
    let h = of(&[], GOOD);
    assert_eq!((h.condition, h.bad_sectors), (Condition::Good, None));
}

#[test]
fn how_far_a_sanitize_is() {
    let log = |progress: u16, status: u16| {
        let mut b = vec![0u8; 512];
        put(&mut b, 0, &progress.to_le_bytes());
        put(&mut b, 2, &status.to_le_bytes());
        sanitizing(&b)
    };
    assert_eq!(log(0x8000, 2), Sanitizing::Running(50));
    assert_eq!(log(0xFFFF, 0x101), Sanitizing::Done);
    assert_eq!(log(0, 3), Sanitizing::Failed);
    assert_eq!(log(0, 0), Sanitizing::Failed, "it never began");
}
