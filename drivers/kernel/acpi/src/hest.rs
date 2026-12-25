//! HEST, the firmware's list of error sources (ACPI 6.5 §18.3): whether it wants the errors of the PCIe ports first.
//! Then their registers are the firmware's (it gets them through an interrupt of its own, below the kernel), and the
//! kernel leaves them alone.

/// PCIe root port, device and bridge.
const PCIE: [u16; 3] = [6, 7, 8];
/// Flag: the firmware handles the errors first.
const FIRMWARE_FIRST: u8 = 1;

/// Bytes of the structure of an error source of kind `kind`, where the specification gives it a fixed size.
fn size(kind: u16, s: &[u8]) -> Option<usize> {
    Some(match kind {
        // machine checks: a fixed part and one entry of 28 bytes for each bank
        0 => 40 + 28 * *s.get(32)? as usize,
        1 => 48 + 28 * *s.get(44)? as usize,
        2 => 20,
        6 => 48,
        7 => 44,
        8 => 56,
        9 => 64,
        10 => 92,
        11 => 48 + 28 * *s.get(44)? as usize,
        _ => return None,
    })
}

/// Whether an error source of the PCIe kinds in the table body `body` has the flag FIRMWARE_FIRST.
pub fn firmware_first(body: &[u8]) -> bool {
    let n = body.get(..4).and_then(|b| b.try_into().ok()).map_or(0, u32::from_le_bytes);
    let mut at = 4;
    for _ in 0..n.min(1024) {
        let Some(s) = body.get(at..).filter(|s| s.len() >= 8) else { return false };
        let kind = u16::from_le_bytes([s[0], s[1]]);
        // flags: byte 6 of the PCIe kinds (type, source id, reserved, flags, enabled …)
        if PCIE.contains(&kind) && s[6] & FIRMWARE_FIRST != 0 {
            return true;
        }
        let Some(len) = size(kind, s) else { return false };
        at += len;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(kind: u16, flags: u8) -> Vec<u8> {
        let mut s = vec![0u8; 256];
        s[..2].copy_from_slice(&kind.to_le_bytes());
        s[6] = flags;
        let len = size(kind, &s).unwrap();
        s.truncate(len);
        s
    }

    fn body(sources: &[Vec<u8>]) -> Vec<u8> {
        [(sources.len() as u32).to_le_bytes().to_vec(), sources.concat()].concat()
    }

    #[test]
    fn found_behind_other_sources() {
        let mut mc = source(0, 0);
        mc[32] = 3; // three banks behind the fixed part
        mc.extend(vec![0; 3 * 28]);
        assert!(firmware_first(&body(&[mc.clone(), source(9, 0), source(6, 1)])));
        assert!(!firmware_first(&body(&[mc, source(9, 0), source(6, 0), source(7, 2)])));
    }

    #[test]
    fn a_broken_or_empty_table_wants_nothing() {
        assert!(!firmware_first(&[]));
        assert!(!firmware_first(&u32::MAX.to_le_bytes()));
        assert!(!firmware_first(&body(&[source(2, 0)])[..10]));
        // a kind nobody knows: what comes after it cannot be found
        let mut unknown = source(2, 0);
        unknown[0] = 0x55;
        assert!(!firmware_first(&body(&[unknown, source(6, 1)])));
    }
}
