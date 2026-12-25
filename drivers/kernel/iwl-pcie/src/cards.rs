//! The Intel Wi-Fi cards of the families 22000/AX210/BZ this driver knows, and which firmware file
//! of `/lib/firmware` each one takes – the same for the kernel driver and the driver process.

use alloc::string::String;

/// PCI device id (vendor 8086), name, prefix of its firmware files.
pub const KNOWN: &[(u16, &str, &str)] = &[
    (0x272b, "Wi-Fi 7 BE200", "iwlwifi-gl-"),
    (0x2725, "Wi-Fi 6E AX210", "iwlwifi-ty-a0-gf-a0-"),
    (0x2723, "Wi-Fi 6 AX200", "iwlwifi-cc-a0-"),
    (0x7af0, "Wi-Fi 6E AX211 (CNVi)", "iwlwifi-so-a0-gf-a0-"),
    (0x51f0, "Wi-Fi 6E AX211 (CNVi)", "iwlwifi-so-a0-gf-a0-"),
    (0x7e40, "Wi-Fi 7 BE201 (CNVi)", "iwlwifi-ma-b0-fm-c0-"),
    (0xa840, "Wi-Fi 7 BE201 (CNVi)", "iwlwifi-bz-b0-fm-c0-"),
];

/// Cards that start without a developer file (proven on the device).
pub const AUTO_START: &[&str] = &["Wi-Fi 7 BE200"];

/// Newest core release (`-cNNN.ucode`) the driver is built and checked against; a newer one is
/// not taken (`tools/vm/intel-firmware.sh` IWL_CORE_MAX, docs/archiv/integration/wlan.md).
pub const IWL_CORE_MAX: u32 = 107;

/// The card with PCI device id `device`: name and firmware prefix.
pub fn known(device: u16) -> Option<(&'static str, &'static str)> {
    KNOWN.iter().find(|k| k.0 == device).map(|k| (k.1, k.2))
}

/// Order of a firmware name: core release `cNNN` (up to [`IWL_CORE_MAX`]) before an API number.
fn api(name: &str) -> Option<u32> {
    let v = name.rsplit('-').next().unwrap_or("").trim_end_matches(".ucode");
    match v.strip_prefix('c') {
        Some(core) => core.parse::<u32>().ok().filter(|c| *c <= IWL_CORE_MAX).map(|c| c + 1000),
        None => v.parse().ok(),
    }
}

/// Of the file names `names`, the newest `.ucode` with `prefix` the driver takes.
pub fn newest<'a>(names: impl IntoIterator<Item = &'a str>, prefix: &str) -> Option<String> {
    names.into_iter().filter(|n| n.starts_with(prefix) && n.ends_with(".ucode")).filter(|n| api(n).is_some()).max_by_key(|n| api(n)).map(String::from)
}

/// Of the file names `names`, the first `.pnvm` with `prefix` (sorted).
pub fn pnvm<'a>(names: impl IntoIterator<Item = &'a str>, prefix: &str) -> Option<String> {
    names.into_iter().filter(|n| n.starts_with(prefix) && n.ends_with(".pnvm")).min().map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_core_release_up_to_the_checked_one_wins() {
        let names = ["iwlwifi-gl-c0-fm-c0-98.ucode", "iwlwifi-gl-c0-fm-c0-c101.ucode", "iwlwifi-gl-c0-fm-c0-c107.ucode", "iwlwifi-gl-c0-fm-c0-c110.ucode", "iwlwifi-gl-c0-fm-c0.pnvm", "iwlwifi-ty-a0-gf-a0-89.ucode"];
        assert_eq!(newest(names, "iwlwifi-gl-").as_deref(), Some("iwlwifi-gl-c0-fm-c0-c107.ucode"));
        assert_eq!(newest(names, "iwlwifi-ty-a0-gf-a0-").as_deref(), Some("iwlwifi-ty-a0-gf-a0-89.ucode"));
        assert_eq!(newest(names, "iwlwifi-cc-a0-"), None);
        assert_eq!(pnvm(names, "iwlwifi-gl-").as_deref(), Some("iwlwifi-gl-c0-fm-c0.pnvm"));
        assert_eq!(known(0x272b), Some(("Wi-Fi 7 BE200", "iwlwifi-gl-")));
        assert_eq!(known(0x1234), None);
    }
}
