//! Tests of the AMD-Vi formats (amd.rs): device table entry, commands, interrupt entries, events, IVRS.

use super::*;

fn header(body: &[u8]) -> Vec<u8> {
    let mut t = vec![0u8; 48];
    t[..4].copy_from_slice(b"IVRS");
    t.extend_from_slice(body);
    let len = t.len() as u32;
    t[4..8].copy_from_slice(&len.to_le_bytes());
    t
}

fn ivhd10(base: u64, devid: u16, entries: &[u8]) -> Vec<u8> {
    let mut b = vec![0u8; 24];
    b[0] = 0x10;
    b[2..4].copy_from_slice(&((24 + entries.len()) as u16).to_le_bytes());
    b[4..6].copy_from_slice(&devid.to_le_bytes());
    b[6..8].copy_from_slice(&0x40u16.to_le_bytes());
    b[8..16].copy_from_slice(&base.to_le_bytes());
    b.extend_from_slice(entries);
    b
}

fn e4(kind: u8, id: u16) -> [u8; 4] {
    let i = id.to_le_bytes();
    [kind, i[0], i[1], 0]
}

/// The table QEMU 8.2 builds for q35 with `-device amd-iommu,intremap=on`: one select entry
/// per device, the special IOAPIC entry 00:14.0.
#[test]
fn qemu_table_is_read() {
    let mut ent = Vec::new();
    for id in [0x0000u16, 0x0008, 0x0010, 0x0018, 0x00f8, 0x00fa, 0x00fb] {
        ent.extend_from_slice(&e4(2, id));
    }
    ent.extend_from_slice(&[0x48, 0, 0, 0, 0, 0xa0, 0, 1]);
    let t = header(&ivhd10(0xfed8_0000, 0x0018, &ent));
    let r = parse(&t);
    assert_eq!(r.units.len(), 1);
    let u = &r.units[0];
    assert_eq!(
        (u.base, u.devid, u.cap, u.segment, u.kind),
        (0xfed8_0000, 0x18, 0x40, 0, 0x10)
    );
    assert!(u.covers(0x10) && u.covers(0xfb) && !u.covers(0x20) && !u.all);
    assert!(u.ioapic);
    assert_eq!(u.alias(0x10), 0x10);
}

#[test]
fn ranges_aliases_and_the_highest_block_type() {
    let mut ent = Vec::new();
    ent.extend_from_slice(&e4(3, 0x0100));
    ent.extend_from_slice(&e4(4, 0x01ff));
    // alias range: 02:00.0..=02:1f.7 carry 00:1e.0
    ent.extend_from_slice(&[0x43, 0x00, 0x02, 0, 0, 0xf0, 0x00, 0]);
    ent.extend_from_slice(&e4(4, 0x02ff));
    ent.extend_from_slice(&[0x42, 0x08, 0x03, 0, 0, 0x10, 0x03, 0]);
    let mut low = ivhd10(0xfeb8_0000, 2, &e4(1, 0));
    low[0] = 0x10;
    let mut high = ivhd10(0xfeb8_0000, 2, &[]);
    high[0] = 0x40;
    high.extend_from_slice(&[0; 16]); // type 0x40 has a 40-byte header
    high.extend_from_slice(&ent);
    let hl = high.len() as u16;
    high[2..4].copy_from_slice(&hl.to_le_bytes());
    let mut body = low.clone();
    body.extend_from_slice(&high);
    let r = parse(&header(&body));
    assert_eq!(r.units.len(), 1, "one unit, two blocks");
    let u = &r.units[0];
    assert_eq!(u.kind, 0x40);
    assert!(!u.all, "the ALL entry of the 0x10 block is not taken");
    assert!(u.covers(0x0100) && u.covers(0x01ff) && u.covers(0x0250) && u.covers(0x0308));
    assert!(!u.covers(0x0300) && !u.covers(0x0400));
    assert_eq!(u.alias(0x0250), 0x00f0);
    assert_eq!(u.alias(0x0308), 0x0310);
    assert_eq!(u.alias(0x0150), 0x0150);
    assert!(!u.ioapic);
}

#[test]
fn unity_regions_are_kept_others_not() {
    let ivmd = |kind: u8, flags: u8, id: u16, aux: u16, start: u64, len: u64| {
        let mut b = vec![0u8; 32];
        b[0] = kind;
        b[1] = flags;
        b[2..4].copy_from_slice(&32u16.to_le_bytes());
        b[4..6].copy_from_slice(&id.to_le_bytes());
        b[6..8].copy_from_slice(&aux.to_le_bytes());
        b[16..24].copy_from_slice(&start.to_le_bytes());
        b[24..32].copy_from_slice(&len.to_le_bytes());
        b
    };
    let mut body = ivmd(0x20, 0b0111, 0, 0, 0x9_d000, 0x3000);
    body.extend(ivmd(0x21, 0b0001, 0x0010, 0, 0x10_0000, 0x1000));
    body.extend(ivmd(0x22, 0b1000, 0x0100, 0x01ff, 0x20_0000, 0x1000));
    body.extend(ivmd(0x21, 0b0110, 0x0010, 0, 0x30_0000, 0x1000)); // neither unity nor exclusion
    body.extend(ivmd(0x21, 0b0001, 0x0010, 0, 0x40_0000, 0)); // empty
    let r = parse(&header(&body));
    assert_eq!(r.regions.len(), 3);
    assert_eq!(
        r.regions[0],
        Region {
            first: 0x9_d000,
            last: 0x9_ffff,
            devs: None
        }
    );
    assert!(r.regions[0].for_device(0x1234));
    assert!(r.regions[1].for_device(0x10) && !r.regions[1].for_device(0x11));
    assert!(r.regions[2].for_device(0x180) && !r.regions[2].for_device(0x200));
}

#[test]
fn broken_tables_stop_reading_without_reaching_past_them() {
    // a block longer than the table, a device entry cut off, a length of zero
    let mut b = ivhd10(0xfed8_0000, 0x18, &e4(2, 0x10));
    b[2..4].copy_from_slice(&200u16.to_le_bytes());
    assert!(parse(&header(&b)).units.is_empty());
    let mut cut = ivhd10(0xfed8_0000, 0x18, &[2, 0x10, 0, 0, 0x42, 0x08]);
    cut[2..4].copy_from_slice(&30u16.to_le_bytes());
    let r = parse(&header(&cut));
    assert!(r.units[0].covers(0x10) && !r.units[0].covers(0x308));
    let mut zero = header(&[0x10, 0, 0, 0]);
    zero.extend_from_slice(&[0xff; 8]);
    assert!(parse(&zero).units.is_empty());
    // the length field of the table is shorter than the bytes handed over
    let mut t = header(&ivhd10(0xfed8_0000, 0x18, &e4(2, 0x10)));
    t[4..8].copy_from_slice(&48u32.to_le_bytes());
    assert!(parse(&t).units.is_empty());
    assert!(parse(&[]).units.is_empty());
}

#[test]
fn device_table_entries_never_pass_dma_untranslated() {
    let own = dte(Some((0x1234_5000, 4)), 7, Interrupts::Remap(0x8_0040));
    assert_eq!(
        own[0],
        0x1234_5000 | 0b11 | (4 << 9) | (1 << 61) | (1 << 62)
    );
    assert_eq!(own[1], 7);
    assert_eq!(own[2], 1 | (8 << 1) | 0x8_0040 | (2 << 60));
    assert_eq!(own[3], 0);
    let blocked = dte(None, 1, Interrupts::Abort);
    assert_eq!(
        blocked,
        [0b11, 1, 1, 0],
        "V and TV, mode 0 without IR/IW: every DMA aborted"
    );
    assert_eq!(dte(None, 1, Interrupts::Pass)[2], 0);
    // the reserved bits QEMU checks stay clear
    for e in [own, blocked] {
        assert_eq!(e[0] & 0x8030_0000_0000_00fc, 0);
        assert_eq!(e[2] & 0x08f0_0000_0000_0000, 0);
    }
}

#[test]
fn commands_carry_their_operands() {
    assert_eq!(
        completion_wait(0x1000_0008, 0xabc),
        [0x1000_0008 | 1 | (1 << 60), 0xabc]
    );
    assert_eq!(inval_dte(0x00f8), [0x00f8 | (2 << 60), 0]);
    let p = inval_domain(0x1234);
    assert_eq!(p[0] >> 60, 3);
    assert_eq!((p[0] >> 32) & 0xffff, 0x1234);
    assert_eq!(p[0] & 0x0fff_0000_fff0_0000, 0, "reserved bits clear");
    assert_eq!(p[1] & 0xff8, 0, "reserved bits clear");
    assert_eq!(p[1] & 0b11, 0b11, "S and PDE");
    assert_eq!(inval_irt(0x10), [0x10 | (5 << 60), 0]);
    assert_eq!(inval_all(), [8 << 60, 0]);
    assert_eq!(ring_next(0xff0, CMD_LOG2), 0);
    assert_eq!(ring_next(0x10, CMD_LOG2), 0x20);
    assert_eq!(
        ring_reg(0x1_2345_6000, EVT_LOG2),
        0x1_2345_6000 | (12 << 56)
    );
    assert_eq!(dev_table_reg(0x20_0000), 0x20_0000 | 0x1ff);
}

#[test]
fn interrupt_entries_and_messages() {
    assert_eq!(irte(0x41, 3), Some(1 | (3 << 8) | (0x41 << 16)));
    assert_eq!(irte(0x41, 256), None);
    assert_eq!(msi(0x41, 3), (0xfee0_3000, 0x41));
    // data bits 10:8 (delivery mode for the unit) stay 0 = fixed
    assert_eq!(msi(0xff, 0).1 & 0x700, 0);
    assert_eq!(devid(0, 0x1f, 7), 0xff);
    assert_eq!(devid(3, 1, 0), 0x308);
}

#[test]
fn events_become_fault_records() {
    // page fault of 00:03.0, domain 5, write at 0x1234_5678
    let lo = 0x0018 | (5u64 << 32) | (1 << 53) | (2u64 << 60);
    let e = event(lo, 0x1234_5678).unwrap();
    assert_eq!(
        (e.code, e.devid, e.domain, e.write, e.interrupt),
        (2, 0x18, 5, true, false)
    );
    let f = e.fault();
    assert_eq!((f.sid, f.addr, f.write), (0x18, 0x1234_5000, true));
    assert_eq!(reason(f.reason), Some("page fault"));
    // an interrupt request to the window
    let i = event(0x0018 | (1 << 51) | (2u64 << 60), 0xfee0_0000).unwrap();
    assert!(i.interrupt);
    assert!(reason(i.fault().reason)
        .unwrap()
        .starts_with("interrupt message blocked"));
    // I set, but a memory address: a DMA fault
    assert!(
        !event(0x0018 | (1 << 51) | (2u64 << 60), 0x1000)
            .unwrap()
            .interrupt
    );
    assert_eq!(event(0, 0x1000), None);
    assert_eq!(reason(0x22), None, "VT-d reasons are not AMD-Vi ones");
    assert_eq!(
        reason(event(5u64 << 60, 0).unwrap().fault().reason),
        Some("illegal command")
    );
}
