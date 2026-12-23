//! The device windows of the network driver services name one family of cards each: the kernel's
//! lists (`svcdev/pci/familien.rs`) are exactly the cards the driver programs take, no card is in two
//! families, and every shipped service has the window of its own family.

use std::collections::BTreeSet;
use ultar_netztreiber::{e1000, e610};

const KERNEL: &str = include_str!("../../../../kernel/ultar-kern/src/svcdev/pci/familien.rs");

/// Vendor, window part and cards of the kernel's family `name`.
fn family(name: &str) -> (u16, u16, BTreeSet<u16>) {
    let text = KERNEL
        .split_once(&format!("pub const {name}: "))
        .and_then(|(_, rest)| rest.split_once(" = ("))
        .and_then(|(_, rest)| rest.split_once("]);"))
        .map(|(list, _)| list)
        .unwrap_or_else(|| panic!("{name} missing"));
    let mut ids = hex(text).into_iter();
    let (vendor, part) = (ids.next().unwrap(), ids.next().unwrap());
    (vendor, part, ids.collect())
}

/// Every `0x….` number of `text`, in order.
fn hex(text: &str) -> Vec<u16> {
    text.split("0x")
        .skip(1)
        .filter_map(|t| u16::from_str_radix(t.get(..4)?, 16).ok())
        .collect()
}

/// The `geraete` line of a shipped service file.
fn window(service: &str) -> String {
    let path = format!(
        "{}/../../../rootfs/etc/ultar/services/{service}.toml",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let line = text.lines().find(|l| l.starts_with("geraete = "));
    line.expect("geraete").to_string()
}

#[test]
fn each_family_is_what_its_driver_takes() {
    let set = |lists: &[&[u16]]| lists.concat().into_iter().collect::<BTreeSet<_>>();
    let e1000_cards = set(&[&e1000::DEVICES, &e1000::DEVICES_8254X]);
    let igb_cards = set(&[&e1000::DEVICES_IGB, &e1000::DEVICES_I210]);
    assert_eq!(family("E1000").2, e1000_cards);
    assert_eq!(family("IGB").2, igb_cards);
    assert_eq!(family("IXGBE").2, set(&[&e610::DEVICES_LINKS]));
    let cards = include_str!("../../../../drivers/kernel/iwl-pcie/src/cards.rs");
    let known = cards
        .split_once("KNOWN")
        .and_then(|(_, r)| r.split_once("];"));
    assert_eq!(family("WLAN").2, set(&[&hex(known.expect("KNOWN").0)]));
    // Realtek: the driver also takes copies of other vendors; the window names Realtek's own
    let rtl = include_str!("../src/rtl8168.rs");
    let own = rtl
        .lines()
        .filter_map(|l| l.trim().strip_prefix("(0x10ec, "))
        .flat_map(hex)
        .collect::<Vec<_>>();
    assert_eq!(family("RTL8168").2, set(&[&own]));
}

#[test]
fn no_card_is_in_two_families() {
    let names = ["E1000", "IGB", "IXGBE", "WLAN"];
    let mut seen: BTreeSet<u16> = e610::DEVICES.into_iter().collect();
    for name in names {
        for card in family(name).2 {
            assert!(seen.insert(card), "{name}: {card:04x} twice");
        }
    }
}

#[test]
fn every_service_has_the_window_of_its_family() {
    for (service, name) in [
        ("netztreiber-e1000", "E1000"),
        ("netztreiber-igb", "IGB"),
        ("netztreiber-ixgbe", "IXGBE"),
        ("wlantreiber", "WLAN"),
        ("netztreiber-rtl8168", "RTL8168"),
    ] {
        let (vendor, part, _) = family(name);
        let want = format!("geraete = [\"{vendor:04x}:{part:04x}\"]");
        assert_eq!(window(service), want, "{service}");
    }
}
