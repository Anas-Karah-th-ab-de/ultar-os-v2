use super::*;
use crate::boot::tests::disk;
use crate::disk::find_parts;

#[test]
fn slot_text_names_flags_trial_and_confirmation() {
    let f = SlotFlags {
        bootable: true,
        successful: false,
    };
    assert_eq!(
        slot(Slot::B, Some(f), true, false).as_str(),
        "ultar:slot:b bootable=1 successful=0 trial=1 confirmed=0"
    );
    let t = slot(Slot::A, None, false, true);
    assert_eq!(t.as_str(), "ultar:slot:a flags=unknown trial=0 confirmed=1");
    assert_eq!(t.name(), "ultar:slot:a");
}

#[test]
fn verity_text_for_every_record() {
    let mut root = [0u8; 32];
    root[0] = 0xAB;
    root[31] = 0x01;
    let t = verity(Slot::A, Record::Root(Some(root)));
    assert_eq!(
        t.as_str(),
        "ultar:verity:a root=ab00000000000000000000000000000000000000000000000000000000000001"
    );
    assert_eq!(
        verity(Slot::B, Record::Root(None)).as_str(),
        "ultar:verity:b root=none"
    );
    assert_eq!(
        verity(Slot::B, Record::Unknown).as_str(),
        "ultar:verity:b root=unknown"
    );
}

#[test]
fn options_text_leaves_out_only_the_time_stamp() {
    let opts = BootOptions {
        slot: Some(Slot::A),
        trial: false,
        loader_ticks: Some(123_456),
        disk: Some([0x11; 16]),
        rescue: false,
        floor: Some(7),
    };
    let t = options(&opts).unwrap();
    assert_eq!(
        t.as_str(),
        "ultar:options ultar.slot=a ultar.disk=11111111111111111111111111111111 ultar.floor=7"
    );
    assert_eq!(t.name(), "ultar:options");
    // another time stamp: the same text; another floor: another text
    let later = BootOptions {
        loader_ticks: Some(9),
        ..opts
    };
    assert_eq!(options(&later).unwrap().as_str(), t.as_str());
    let raised = BootOptions {
        floor: Some(8),
        ..opts
    };
    assert_ne!(options(&raised).unwrap().as_str(), t.as_str());
    // the longest options still fit whole
    let all = BootOptions {
        slot: Some(Slot::B),
        trial: true,
        loader_ticks: Some(u64::MAX),
        disk: Some([0xFF; 16]),
        rescue: false,
        floor: Some(u64::MAX),
    };
    assert!(options(&all)
        .unwrap()
        .as_str()
        .ends_with(" ultar.floor=18446744073709551615"));
    assert_eq!(
        options(&BootOptions::default()).unwrap().as_str(),
        "ultar:options"
    );
}

#[test]
fn facts_from_the_disk() {
    for bs in [512, 4096] {
        let mut d = disk(bs, 1 << 20);
        let mut scratch = vec![0u8; 64 * 1024];
        let parts = find_parts(&mut d, &mut scratch).unwrap();
        let mut block = vec![0u8; 32 * 1024];
        // factory table: A bootable and successful; no record written yet
        let (flags, record) = slot_facts(&mut d, &parts, &mut block, Slot::A);
        assert_eq!(
            flags,
            Some(SlotFlags {
                bootable: true,
                successful: true
            })
        );
        assert_eq!(record, Record::Unknown);
        // a record with a root for B
        let rec = SlotRecord {
            slot: Slot::B,
            verity_root: Some([7; 32]),
        };
        let at = (1 << 20) + META_OFFSETS[1] as usize;
        d.durable[at..at + META_LEN].copy_from_slice(&rec.encode());
        let (_, record) = slot_facts(&mut d, &parts, &mut block, Slot::B);
        assert_eq!(record, Record::Root(Some([7; 32])));
        // B's record is not A's
        let at_a = (1 << 20) + META_OFFSETS[0] as usize;
        d.durable[at_a..at_a + META_LEN].copy_from_slice(&rec.encode());
        let (_, record) = slot_facts(&mut d, &parts, &mut block, Slot::A);
        assert_eq!(record, Record::Unknown);
    }
}

#[test]
fn outcome_is_fail_closed_only_with_a_tpm() {
    // no TPM: the start goes on (a device without a TPM never stops here)
    assert_eq!(Outcome::of(None), Outcome::NoTpm);
    assert!(Outcome::of(None).may_start());
    assert_eq!(Outcome::of(Some(0)), Outcome::Measured);
    assert!(Outcome::of(Some(0)).may_start());
    // PCR extended, only the log is full: goes on (a verifier sees the gap)
    assert_eq!(Outcome::of(Some(VOLUME_FULL)), Outcome::LogFull);
    assert!(Outcome::of(Some(VOLUME_FULL)).may_start());
    // every other error of the firmware: the image is not started
    const ERR: u64 = 1 << 63;
    for code in [1u64, 2, 3, 7, 9, 14, 15, 26] {
        let status = ERR | code;
        assert_eq!(Outcome::of(Some(status)), Outcome::Failed(status));
        assert!(!Outcome::of(Some(status)).may_start(), "{code}");
    }
    // a warning (high bit clear, not 0) is not a success either
    assert!(!Outcome::of(Some(4)).may_start());
}

#[test]
fn a_start_with_one_failed_measurement_is_refused() {
    // the slot start measures four events; the image may start only when all four may
    let all = |statuses: [Option<u64>; 4]| statuses.iter().all(|s| Outcome::of(*s).may_start());
    assert!(all([Some(0); 4]));
    assert!(all([None; 4]));
    assert!(all([Some(0), Some(0), Some(VOLUME_FULL), Some(0)]));
    for failing in 0..4 {
        let mut s = [Some(0); 4];
        s[failing] = Some((1 << 63) | 7);
        assert!(!all(s), "event {failing}");
    }
}

#[test]
fn tpm_present_reads_both_structure_versions() {
    let mut caps = [0u8; CAPABILITY_LEN];
    caps[0] = CAPABILITY_LEN as u8;
    // 1.1: TPMPresentFlag at offset 16 (after the 32-bit bitmaps at 8 and 12)
    caps[1] = 1;
    caps[2] = 1;
    assert!(!tpm_present(Some(&caps)));
    caps[16] = 1;
    assert!(tpm_present(Some(&caps)));
    // a byte at offset 7 (padding in 1.1) does not count there
    let mut pad = [0u8; CAPABILITY_LEN];
    pad[1] = 1;
    pad[2] = 1;
    pad[7] = 1;
    assert!(!tpm_present(Some(&pad)));
    // 1.0: the flag at offset 7
    let mut old = [0u8; CAPABILITY_LEN];
    old[1] = 1;
    old[2] = 0;
    assert!(!tpm_present(Some(&old)));
    old[7] = 1;
    assert!(tpm_present(Some(&old)));
    // GetCapability failed: counts as present, the measurement decides (fail-closed)
    assert!(tpm_present(None));
}
