//! The confinement of a service file (part of [`super`]): ids, rights, windows, limits.

use super::{paths, rights_mask, ConfineFile, Confinement, SpecError};

/// `"lo-hi"` with `lo <= hi < 2^31` (the kernel reports the window as one positive number).
fn id_window(text: &str) -> Option<(u32, u32)> {
    let (lo, hi) = text.split_once('-')?;
    let (lo, hi): (u32, u32) = (lo.trim().parse().ok()?, hi.trim().parse().ok()?);
    (lo <= hi && hi < 1 << 31).then_some((lo, hi))
}

/// Checks the confinement keys of a file and builds what the launcher applies.
pub(super) fn confinement(confine: ConfineFile) -> Result<Confinement, SpecError> {
    Ok(Confinement {
        uid: confine.user,
        gid: confine.group.or(confine.user),
        groups: confine.groups,
        rights: rights_mask(&confine.rights)?,
        all_rights: confine.rights.iter().any(|name| name == "all"),
        id_window: match &confine.id_window {
            None => None,
            Some(text) => Some(id_window(text).ok_or(SpecError::Bound("id_window"))?),
        },
        // only beside a window: alone it would mean "every id", the opposite of what it says
        id_window_cell_root: match (confine.id_window_cell_root, &confine.id_window) {
            (true, None) => return Err(SpecError::Bound("id_window_cell_root")),
            (on, _) => on,
        },
        id_window_files: match (confine.id_window_files, &confine.id_window) {
            (true, None) => return Err(SpecError::Bound("id_window_files")),
            (on, _) => on,
        },
        devices: crate::spec_devices::window(&confine.geraete)?,
        slice: confine.slice,
        limits: confine.cgroup,
        dirs: paths(confine.dirs),
        public_dirs: paths(confine.public_dirs),
        root_on_linux: confine.root_on_linux,
        syscalls: match &confine.syscalls {
            None => None,
            Some(word) => Some(
                ultar_sys::sysfilter::Profil::aus_wort(word).ok_or(SpecError::Bound("syscalls"))?,
            ),
        },
        netz: confine.netz,
    })
}
