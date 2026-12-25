use super::*;

/// A block with its length in front, as a compiler writes it.
fn block(op: &[u8], body: &[u8]) -> Vec<u8> {
    let n = body.len();
    let len = match n {
        0..=0x3e => vec![(n + 1) as u8],
        0x3f..=0xffd => vec![0x40 | ((n + 2) & 0xf) as u8, ((n + 2) >> 4) as u8],
        _ => vec![0x80 | ((n + 3) & 0xf) as u8, ((n + 3) >> 4) as u8, ((n + 3) >> 12) as u8],
    };
    [op, &len, body].concat()
}
fn scope(name: &[u8], body: &[u8]) -> Vec<u8> {
    block(&[0x10], &[name, body].concat())
}
fn device(name: &[u8; 4], body: &[u8]) -> Vec<u8> {
    block(&[0x5b, 0x82], &[name, body].concat())
}
fn name(n: &[u8; 4], v: &[u8]) -> Vec<u8> {
    [&[0x08], &n[..], v].concat()
}
fn method(n: &[u8; 4], body: &[u8]) -> Vec<u8> {
    block(&[0x14], &[&n[..], &[0], body].concat())
}
fn read(t: &[u8]) -> Tree {
    let mut tree = Tree::default();
    tree.read(t);
    tree
}

const PNP0303: &[u8] = &[0x0c, 0x41, 0xd0, 0x03, 0x03];

#[test]
fn ids_are_spelled_out() {
    assert_eq!(eisa(0x0303_d041), "PNP0303");
    assert_eq!(eisa(0x0d0c_d041), "PNP0C0D");
    assert_eq!(eisa(0x080a_d041), "PNP0A08");
}

#[test]
fn a_keyboard_on_the_lpc_bridge() {
    let kbd = device(b"PS2K", &[name(b"_HID", PNP0303), name(b"_UID", &[0x01]), name(b"_CRS", &block(&[0x11], &[0x0a, 2, 0x79, 0]))].concat());
    let lpc = device(b"LPCB", &[name(b"_ADR", &[0x0c, 0, 0, 0x1f, 0]), kbd].concat());
    let t = read(&scope(b"\\_SB_", &device(b"PC00", &[name(b"_HID", &[0x0c, 0x41, 0xd0, 0x0a, 0x08]), name(b"_CID", &[0x0c, 0x41, 0xd0, 0x0a, 0x03]), lpc].concat())));
    assert_eq!(t.given_up, 0);
    let paths: Vec<&str> = t.devices.iter().map(|d| d.path.as_str()).collect();
    assert_eq!(paths, ["\\_SB_.PC00", "\\_SB_.PC00.LPCB", "\\_SB_.PC00.LPCB.PS2K"]);
    assert_eq!(t.devices[0].ids(), ["PNP0A08", "PNP0A03"]);
    assert_eq!(t.devices[1].adr, Some(Value::Number(0x1f_0000)));
    let k = &t.devices[2];
    assert_eq!((k.ids(), &k.uid, &k.crs, k.present()), (vec!["PNP0303".into()], &Some(Value::Number(1)), &Some(Value::Other), Some(true)));
}

#[test]
fn what_a_method_computes_stays_unknown() {
    // Method (_STA) { If (…) { Return (0x0F) } Return (Zero) } - its bytes are never looked at
    let t = read(&device(b"TPD0", &[name(b"_HID", b"\x0dELAN0001\0"), method(b"_STA", &[0xa0, 0xff, 0xff, 0xde, 0xad]), name(b"_CID", &block(&[0x12], &[2, 0x0c, 0x41, 0xd0, 0x0c, 0x50, 0x0d, b'X', 0]))].concat()));
    let d = &t.devices[0];
    assert_eq!((d.present(), d.ids()), (None, vec!["ELAN0001".into(), "PNP0C50".into(), "X".into()]));
    assert_eq!(t.given_up, 0);
    let off = read(&device(b"COM1", &name(b"_STA", &[0x00])));
    assert_eq!(off.devices[0].present(), Some(false));
}

/// `_DSD` as firmware writes it: two groups, each behind its UUID (a buffer).
fn dsd(outside: u8) -> Vec<u8> {
    let uuid = |b: u8| block(&[0x11], &[&[0x0a, 16][..], &[b; 16]].concat());
    let pair = |n: &[u8], v: u8| block(&[0x12], &[&[2, 0x0d], n, &[0, 0x0a, v]].concat());
    let group = |p: &[Vec<u8>]| block(&[0x12], &[&[p.len() as u8][..], &p.concat()].concat());
    let all = [uuid(1), group(&[pair(b"HotPlugSupportInD3", 1)]), uuid(2), group(&[pair(b"ExternalFacingPort", outside), pair(b"UID", 0)])];
    name(b"_DSD", &block(&[0x12], &[&[4][..], &all.concat()].concat()))
}

#[test]
fn a_port_to_the_outside_says_so() {
    let adr = |d: u8, f: u8| name(b"_ADR", &[0x0c, f, 0, d, 0]);
    let ports = [device(b"TRP0", &[adr(7, 0), dsd(1)].concat()), device(b"TRP1", &[adr(7, 1), dsd(0)].concat()), device(b"RP01", &adr(0x1c, 0))];
    let t = read(&scope(b"\\_SB_", &device(b"PC00", &ports.concat())));
    let of = |i: usize| (t.devices[i].function(), t.devices[i].outside);
    assert_eq!((of(1), of(2), of(3)), ((Some((7, 0)), true), (Some((7, 1)), false), (Some((0x1c, 0)), false)));
    assert_eq!((t.devices[0].function(), t.given_up), (None, 0));
}

#[test]
fn a_later_table_adds_to_a_device_of_an_earlier_one() {
    let mut t = Tree::default();
    t.read(&scope(b"\\_SB_", &device(b"PC00", &device(b"I2C1", &[]))));
    // Scope (\_SB.PC00.I2C1) { Name (_ADR, 0x00150001) Device (TPL1) {} }
    let long = b"\\/\x03_SB_PC00I2C1";
    t.read(&scope(long, &[name(b"_ADR", &[0x0c, 1, 0, 0x15, 0]), device(b"TPL1", &[])].concat()));
    assert_eq!(t.devices[1].adr, Some(Value::Number(0x15_0001)));
    assert_eq!(t.devices[2].path, "\\_SB_.PC00.I2C1.TPL1");
    // and names that go up: Scope (\_SB.PC00) { Name (^I2C1._UID …) } does not exist in practice, ^ does
    t.read(&scope(b"\\._SB_PC00", &[&[0x08, b'^', b'^'][..], b"_SB_", &[0x01]].concat()));
    assert_eq!(t.given_up, 0);
}

#[test]
fn declarations_between_devices_are_passed_over() {
    let region = [&[0x5b, 0x80][..], b"ERAM", &[3, 0x00, 0x0b, 0xff, 0x00]].concat();
    let computed = [&[0x5b, 0x80][..], b"GNVS", &[0, 0x72], b"NVSA", &[0x0a, 4, 0x00, 0x0b, 0, 8]].concat();
    let field = block(&[0x5b, 0x81], &[&b"ERAM"[..], &[1, 0, 0x10]].concat());
    let mutex = [&[0x5b, 0x01][..], b"MUT0", &[0]].concat();
    let event = [&[0x5b, 0x02][..], b"EVT0"].concat();
    let external = [&[0x15][..], b"\\._SB_PC00", &[6, 0]].concat();
    let alias = [&[0x06][..], b"ABCD", b"EFGH"].concat();
    let power = block(&[0x5b, 0x84], &[&b"PWRR"[..], &[0, 0, 0]].concat());
    let cpu = block(&[0x5b, 0x83], &[&b"CPU0"[..], &[1, 0x10, 4, 0, 0, 6]].concat());
    let list = [region, computed, field, mutex, event, external, alias, power, cpu, name(b"OSYS", &[0x0b, 0xdf, 7]), device(b"LAST", &[])].concat();
    let t = read(&list);
    assert_eq!((t.given_up, t.devices.len()), (0, 1), "{t:?}");
}

#[test]
fn a_device_inside_a_condition_is_marked() {
    // If (CondRefOf (\_SB.PC00)) { Device (HUB0) {} } Else { Device (HUB1) {} } Device (HUB2) {}
    let cond = [&[0x5b, 0x12][..], b"\\._SB_PC00", &[0]].concat();
    let t = read(&[block(&[0xa0], &[cond, device(b"HUB0", &[])].concat()), block(&[0xa1], &device(b"HUB1", &[])), device(b"HUB2", &[])].concat());
    let marks: Vec<bool> = t.devices.iter().map(|d| d.conditional).collect();
    assert_eq!((marks, t.given_up), (vec![true, true, false], 0));
    // LEqual (OSYS, 0x07DF)
    let t = read(&block(&[0xa0], &[&[0x93][..], b"OSYS", &[0x0b, 0xdf, 7], &device(b"DEV0", &[])].concat()));
    assert_eq!(t.devices.len(), 1);
}

#[test]
fn a_call_ends_its_block_and_nothing_else() {
    // Scope (\_SB) { FOO0 (One) Device (LOST) {} } Device (KEPT) {}
    let t = read(&[scope(b"\\_SB_", &[&b"FOO0"[..], &[1], &device(b"LOST", &[])].concat()), device(b"KEPT", &[])].concat());
    assert_eq!(t.devices.iter().map(|d| d.path.as_str()).collect::<Vec<_>>(), ["\\KEPT"]);
    assert!(t.given_up > 0);
}

#[test]
fn long_blocks_and_many_devices() {
    let many: Vec<u8> = (0..2000u32).flat_map(|i| device(&[b'D', b'0' + (i / 100 % 10) as u8, b'0' + (i / 10 % 10) as u8, b'0' + (i % 10) as u8], &[])).collect();
    let t = read(&scope(b"\\_SB_", &many));
    assert_eq!((t.devices.len(), t.given_up), (1000, 0));
    let mut deep = device(b"DEEP", &[]);
    for _ in 0..200 {
        deep = device(b"MORE", &deep);
    }
    let t = read(&deep);
    assert!(t.devices.len() <= DEEPEST && t.given_up > 0);
}

#[test]
fn whatever_stands_in_a_table_the_reading_ends() {
    // real structure with random damage, cut anywhere: no panic, no endless loop, bounded results
    let good = scope(b"\\_SB_", &[device(b"PC00", &[name(b"_HID", PNP0303), method(b"_STA", &[0xa4, 0x01]), device(b"SUB0", &name(b"_ADR", &[0x0a, 3]))].concat()), name(b"PKG0", &block(&[0x12], &[3, 0x0a, 1, 0x0d, b'a', 0, 0x0b, 1, 2]))].concat());
    let mut x = 0x1234_5678_9abc_def1u64;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    for _ in 0..200_000 {
        let mut t = good.clone();
        for _ in 0..1 + next() % 6 {
            let at = next() as usize % t.len();
            t[at] = next() as u8;
        }
        t.truncate(1 + next() as usize % t.len());
        let tree = read(&t);
        assert!(tree.devices.len() <= MOST);
    }
    for _ in 0..50_000 {
        let t: Vec<u8> = (0..next() % 200).map(|_| next() as u8).collect();
        read(&t);
    }
}

/// The tables of a real computer: `ACPI_TABLES=<directory with DSDT, SSDT1 …>` (never part of the repository:
/// they are the firmware maker's). Prints what was found.
#[test]
fn the_tables_of_a_real_computer() {
    let Ok(dir) = std::env::var("ACPI_TABLES") else { return };
    let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).collect();
    files.sort();
    let mut tree = Tree::default();
    let mut bytes = 0;
    for f in files {
        let Ok(raw) = std::fs::read(&f) else { continue };
        let Some(t) = crate::table::read(&raw).filter(|t| [*b"DSDT", *b"SSDT"].contains(&t.signature)) else { continue };
        let (devices, up) = (tree.devices.len(), tree.given_up);
        tree.read(t.body);
        bytes += t.body.len();
        println!("{}: {} bytes, {} devices, {} bytes given up", f.file_name().unwrap().to_string_lossy(), t.body.len(), tree.devices.len() - devices, tree.given_up - up);
    }
    let count = |f: &dyn Fn(&Device) -> bool| tree.devices.iter().filter(|d| f(d)).count();
    println!("{bytes} bytes: {} devices, {} with an id, {} whose presence only code knows, {} inside a condition, {} bytes given up", tree.devices.len(), count(&|d| !d.ids().is_empty()), count(&|d| d.present().is_none()), count(&|d| d.conditional), tree.given_up);
    assert!(!tree.devices.is_empty() && tree.given_up * 10 < bytes, "more than a tenth unread");
}
