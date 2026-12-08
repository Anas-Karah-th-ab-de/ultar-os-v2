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
