//! ACPI-Tabellen der Firmware: eine Tabelle über RSDP und RSDT/XSDT finden, die Prozessorkerne der MADT.
//! Aus `apic.rs` herausgelöst; genutzt von APIC/SMP, PCI (MCFG), IOMMU (DMAR), Ausschalten (FACP) und der Liste der
//! Geräte, die die Firmware beschreibt (`devices/acpi.rs`, alle Tabellen).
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
    addresses(rsdp).find(|t| &sig(*t) == want)
}

/// Adressen aller Tabellen, die RSDT/XSDT nennen
// SAFETY: (for the callers) as for `find_table`.
unsafe fn addresses(rsdp: u64) -> impl Iterator<Item = u64> {
    let (mut root, mut wide, mut n) = (0, false, 0);
    if rsdp != 0 {
        let rev = *((rsdp + 15) as *const u8);
        (root, wide) = if rev >= 2 && u64at(rsdp + 24) != 0 { (u64at(rsdp + 24), true) } else { (u32at(rsdp + 16) as u64, false) };
        n = (u32at(root + 4) as u64).saturating_sub(36) / if wide { 8 } else { 4 };
    }
    // SAFETY: entry `i` < `n` lies within the length the root table names (contract).
    (0..n).map(move |i| unsafe { if wide { u64at(root + 36 + i * 8) } else { u32at(root + 36 + i * 4) as u64 } }).filter(|t| *t != 0)
}

/// Alle Tabellen ganz, so lang wie ihr Kopf sagt; die DSDT (die FACP nennt sie) zuerst, denn die SSDT bauen auf ihr auf
// SAFETY: (for the callers) as for `find_table`; the firmware's tables are never written again.
pub unsafe fn tables(rsdp: u64) -> alloc::vec::Vec<&'static [u8]> {
    let dsdt = find_table(rsdp, b"FACP").map(|f| {
        let far = if u32at(f + 4) >= 148 { u64at(f + 140) } else { 0 };
        if far != 0 { far } else { u32at(f + 40) as u64 }
    });
    dsdt.into_iter().chain(addresses(rsdp)).filter_map(|t| whole(t)).collect()
}

/// Die Tabelle bei `t`, wenn ihre Länge eine sein kann
// SAFETY: (for the callers) `t` is 0 or the address of a table as `find_table` describes it.
unsafe fn whole(t: u64) -> Option<&'static [u8]> {
    if t == 0 {
        return None;
    }
    // what `paging::init` maps ends at the memory's top or 4 GiB; a firmware may keep a table above that
    if t >= 1 << 32 {
        crate::paging::map_identity(t, t + 36, false);
    }
    let len = ultar_acpi::table::length(core::slice::from_raw_parts(t as *const u8, 8))?;
    if t + len as u64 > 1 << 32 {
        crate::paging::map_identity(t, t + len as u64, false);
    }
    Some(core::slice::from_raw_parts(t as *const u8, len))
}

/// APIC-Kennungen aller eingeschalteten Prozessorkerne laut MADT
// SAFETY: (for the callers) as for `find_table`; the MADT's entries lie within the length of its header.
pub unsafe fn madt_cpus(rsdp: u64) -> alloc::vec::Vec<u32> {
    let mut v = alloc::vec::Vec::new();
    let Some(m) = find_table(rsdp, b"APIC") else { return v };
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
