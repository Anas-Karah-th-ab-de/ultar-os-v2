//! ACPI-Tabellen der Firmware: eine Tabelle über RSDP und RSDT/XSDT finden, die Prozessorkerne der MADT.
//! Aus `apic.rs` herausgelöst (unverändert); genutzt von APIC/SMP, PCI (MCFG), IOMMU (DMAR) und Ausschalten (FACP).
//!
//! Alle Funktionen lesen physischen Speicher über die Identitätsabbildung des Kerns (`paging::init` bildet
//! mindestens die ersten 4 GiB ab, wo die Firmware die ACPI-Tabellen ablegt).

// SAFETY: (for the callers) `p` must be the address of at least 4 readable, identity-mapped bytes.
unsafe fn sig(p: u64) -> [u8; 4] {
    core::ptr::read_unaligned(p as *const [u8; 4])
}
// SAFETY: (for the callers) `p` must be the address of 4 readable, identity-mapped bytes; any alignment.
unsafe fn u32at(p: u64) -> u32 {
    core::ptr::read_unaligned(p as *const u32)
}
// SAFETY: (for the callers) `p` must be the address of 8 readable, identity-mapped bytes; any alignment.
unsafe fn u64at(p: u64) -> u64 {
    core::ptr::read_unaligned(p as *const u64)
}

/// ACPI-Tabelle mit Signatur suchen
// SAFETY: (for the callers) `rsdp` is 0 or the RSDP the firmware handed over (`efi::Boot::rsdp`); the RSDT/XSDT
// and the tables it lists then lie in identity-mapped firmware memory with the lengths their headers give.
pub unsafe fn find_table(rsdp: u64, want: &[u8; 4]) -> Option<u64> {
    if rsdp == 0 {
        return None;
    }
    let rev = *((rsdp + 15) as *const u8);
    let (root, wide) = if rev >= 2 && u64at(rsdp + 24) != 0 {
        (u64at(rsdp + 24), true)
    } else {
        (u32at(rsdp + 16) as u64, false)
    };
    let len = u32at(root + 4) as u64;
    let n = (len - 36) / if wide { 8 } else { 4 };
    for i in 0..n {
        let t = if wide {
            u64at(root + 36 + i * 8)
        } else {
            u32at(root + 36 + i * 4) as u64
        };
        if t != 0 && &sig(t) == want {
            return Some(t);
        }
    }
    None
}

/// APIC-Kennungen aller eingeschalteten Prozessorkerne laut MADT
// SAFETY: (for the callers) as for `find_table`; the MADT's entries lie within the length of its header.
pub unsafe fn madt_cpus(rsdp: u64) -> alloc::vec::Vec<u32> {
    let mut v = alloc::vec::Vec::new();
    let Some(m) = find_table(rsdp, b"APIC") else {
        return v;
    };
    let len = u32at(m + 4) as u64;
    let mut p = m + 44;
    while p + 2 <= m + len {
        let typ = *(p as *const u8);
        let l = *((p + 1) as *const u8) as u64;
        if l < 2 {
            break;
        }
        match typ {
            0 => {
                let fl = u32at(p + 4);
                if fl & 3 != 0 {
                    v.push(*((p + 3) as *const u8) as u32);
                }
            }
            9 => {
                let fl = u32at(p + 8);
                if fl & 3 != 0 {
                    v.push(u32at(p + 4));
                }
            }
            _ => {}
        }
        p += l;
    }
    v
}
