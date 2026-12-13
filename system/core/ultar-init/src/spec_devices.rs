//! The key `geraete` of a service file: the PCI devices the right `device_handle` binds (Ultar
//! kernel, `kernel/ultar-kern/src/svcdev/pci.rs`; ADR `adr-treiber-benutzermodus`).

use crate::spec::{SpecError, DEVICE_HANDLE_SERVICES, MAX_DEVICES};

/// `"vvvv:dddd"` (vendor and device id in hex) as `vendor << 16 | device`; never 0.
fn device_id(text: &str) -> Option<u32> {
    let (v, d) = text.split_once(':')?;
    let ok = |s: &str| s.len() == 4 && s.bytes().all(|b| b.is_ascii_hexdigit());
    if !ok(v) || !ok(d) {
        return None;
    }
    let id = u32::from_str_radix(v, 16).ok()? << 16 | u32::from_str_radix(d, 16).ok()?;
    (id != 0).then_some(id)
}

/// The device window of `names` (`geraete`): at most [`MAX_DEVICES`] ids.
fn devices(names: &[String]) -> Option<[u32; 2]> {
    if names.is_empty() || names.len() > MAX_DEVICES {
        return None;
    }
    let mut out = [0; 2];
    for (slot, name) in out.iter_mut().zip(names) {
        *slot = device_id(name)?;
    }
    Some(out)
}

/// A device handle needs both: the right and the devices it reaches – and only the driver
/// processes of [`DEVICE_HANDLE_SERVICES`] may keep it.
pub fn check(rights: &[String], geraete: &[String], name: &str) -> Result<(), SpecError> {
    let handles = rights.iter().any(|r| r == "device_handle");
    if handles && !DEVICE_HANDLE_SERVICES.contains(&name) {
        return Err(SpecError::Right("device_handle".to_owned()));
    }
    if handles == geraete.is_empty() {
        return Err(SpecError::Bound("geraete and device_handle go together"));
    }
    Ok(())
}

/// The window of `geraete` (`None` when the file names none).
pub fn window(geraete: &[String]) -> Result<Option<[u32; 2]>, SpecError> {
    if geraete.is_empty() {
        return Ok(None);
    }
    devices(geraete)
        .map(Some)
        .ok_or(SpecError::Bound("geraete"))
}
