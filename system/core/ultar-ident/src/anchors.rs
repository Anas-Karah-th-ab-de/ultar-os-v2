//! Hardware anchors: properties of the machine (SMBIOS UUID, board serial, fixed network
//! address, disk serial, IMEI …) stored only as keyed hashes. Comparing the stored set with the
//! current one tells whether this installation still runs on the hardware it was set up on.
//!
//! Input is the kernel's `kind=value` text (`/proc/ultar/ident`); a kind may occur several times
//! (one line per network card or disk). Placeholder values of cheap firmware are ignored.

use crate::secret::Secret;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

const LABEL: &str = "ultar-anchor-v1";
/// Values firmware writes when it has none; they say nothing about the machine.
const PLACEHOLDERS: [&str; 8] = [
    "",
    "0",
    "none",
    "default string",
    "to be filled by o.e.m.",
    "system serial number",
    "not specified",
    "not applicable",
];

/// One anchor: its kind and the keyed hash of its value.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Anchor {
    /// Kind (`smbios_uuid`, `board_serial`, `mac`, `disk`, `imei`, …).
    pub kind: String,
    /// HMAC of kind and value under the installation secret.
    pub hash: [u8; 32],
}

/// All anchors of a machine.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AnchorSet(BTreeSet<Anchor>);

/// Result of comparing the stored anchors with the current ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnchorCheck {
    /// Nothing stored yet: first start of this installation.
    New,
    /// Every stored kind that is still present has a known value.
    Same,
    /// One kind changed (a disk or a network card was replaced): accepted, store the new set.
    PartChanged(Vec<String>),
    /// Two or more kinds changed: the installation was most likely copied onto other hardware.
    Foreign(Vec<String>),
}

fn meaningful(value: &str) -> bool {
    let v = value.trim().to_ascii_lowercase();
    let only = |c: char| !v.is_empty() && v.chars().all(|x| x == c || x == '-' || x == ':');
    !PLACEHOLDERS.contains(&v.as_str()) && !only('0') && !only('f')
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

pub(crate) fn unhex(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(text.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    Some(out)
}

impl AnchorSet {
    /// The anchors in the kernel text, hashed under `secret`. Raw values do not leave here.
    pub fn from_kernel(text: &str, secret: &Secret) -> Self {
        let anchors = text
            .lines()
            .filter_map(|line| line.split_once('='))
            .map(|(kind, value)| (kind.trim(), value.trim()))
            .filter(|(kind, value)| !kind.is_empty() && meaningful(value))
            .map(|(kind, value)| {
                let mut data = kind.as_bytes().to_vec();
                data.push(0);
                data.extend_from_slice(value.to_ascii_lowercase().as_bytes());
                Anchor {
                    kind: kind.to_string(),
                    hash: secret.derive(LABEL, &data),
                }
            })
            .collect();
        Self(anchors)
    }

    /// Reads the stored form (`kind hex` per line); unreadable lines are skipped.
    pub fn parse(text: &str) -> Self {
        let anchors = text
            .lines()
            .filter_map(|line| line.split_once(' '))
            .filter_map(|(kind, hash)| {
                Some(Anchor {
                    kind: kind.to_string(),
                    hash: unhex(hash.trim())?,
                })
            })
            .collect();
        Self(anchors)
    }

    /// The stored form.
    pub fn to_text(&self) -> String {
        self.0
            .iter()
            .map(|a| format!("{} {}\n", a.kind, hex(&a.hash)))
            .collect()
    }

    /// Whether there are no anchors.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Number of anchors.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    fn by_kind(&self) -> BTreeMap<&str, BTreeSet<[u8; 32]>> {
        let mut map: BTreeMap<&str, BTreeSet<[u8; 32]>> = BTreeMap::new();
        for a in &self.0 {
            map.entry(a.kind.as_str()).or_default().insert(a.hash);
        }
        map
    }

    /// Compares `self` (stored) with `current`. A kind counts as changed when it is present on
    /// both sides and shares no value; a kind that is missing now (disk unplugged) does not count.
    pub fn check(&self, current: &AnchorSet) -> AnchorCheck {
        if self.is_empty() {
            return AnchorCheck::New;
        }
        let now = current.by_kind();
        let changed: Vec<String> = self
            .by_kind()
            .into_iter()
            .filter(|(kind, stored)| {
                now.get(kind)
                    .is_some_and(|values| values.is_disjoint(stored))
            })
            .map(|(kind, _)| kind.to_string())
            .collect();
        match changed.len() {
            0 => AnchorCheck::Same,
            1 => AnchorCheck::PartChanged(changed),
            _ => AnchorCheck::Foreign(changed),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MACHINE: &str = "smbios_uuid=4C4C4544-0042-3010-8051-B4C04F4D3332\n\
                           board_serial=PF2ABCDE\nmac=00:1b:21:aa:bb:cc\nmac=00:1b:21:aa:bb:cd\n\
                           disk=S4EWNX0R123456\n";

    fn set(text: &str) -> AnchorSet {
        AnchorSet::from_kernel(text, &Secret::from_bytes([9; 32]))
    }

    #[test]
    fn stored_form_round_trips_without_raw_values() {
        let s = set(MACHINE);
        assert_eq!(s.len(), 5);
        let text = s.to_text();
        assert!(!text.to_lowercase().contains("pf2abcde"));
        assert_eq!(AnchorSet::parse(&text), s);
    }

    #[test]
    fn placeholders_are_ignored() {
        let s = set("smbios_uuid=00000000-0000-0000-0000-000000000000\nboard_serial=Default string\n\
                     product_serial=To Be Filled By O.E.M.\nsmbios_uuid=FFFFFFFF-FFFF-FFFF-FFFF-FFFFFFFFFFFF\n");
        assert!(s.is_empty());
    }

    #[test]
    fn verdicts() {
        let stored = set(MACHINE);
        assert_eq!(AnchorSet::default().check(&stored), AnchorCheck::New);
        assert_eq!(stored.check(&set(MACHINE)), AnchorCheck::Same);
        // one network card replaced, the other kept → mac still matches
        assert_eq!(
            stored.check(&set(&MACHINE.replace("aa:bb:cc", "11:22:33"))),
            AnchorCheck::Same
        );
        // new disk only
        let disk = MACHINE.replace("S4EWNX0R123456", "WD-NEW");
        assert_eq!(
            stored.check(&set(&disk)),
            AnchorCheck::PartChanged(vec!["disk".into()])
        );
        // disk unplugged: not a change
        assert_eq!(
            stored.check(&set(&MACHINE.replace("disk=S4EWNX0R123456\n", ""))),
            AnchorCheck::Same
        );
        // other machine
        let other = "smbios_uuid=11111111-2222-3333-4444-555555555555\nboard_serial=XYZ\nmac=aa:aa:aa:aa:aa:aa\n";
        assert!(matches!(stored.check(&set(other)), AnchorCheck::Foreign(k) if k.len() == 3));
    }

    #[test]
    fn hashes_depend_on_the_secret() {
        let other = AnchorSet::from_kernel(MACHINE, &Secret::from_bytes([8; 32]));
        assert_ne!(set(MACHINE), other);
    }
}
