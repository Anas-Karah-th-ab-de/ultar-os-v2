//! The confinement of a service file (part of [`super`]): ids, rights, windows, limits.

use super::{paths, rights_mask, ConfineFile, Confinement, IdWindow, SpecError};

/// `"lo-hi"` with `lo <= hi < 2^31` (the kernel reports the window as one positive number).
fn id_window(text: &str) -> Option<(u32, u32)> {
    let (lo, hi) = text.split_once('-')?;
    let (lo, hi): (u32, u32) = (lo.trim().parse().ok()?, hi.trim().parse().ok()?);
    (lo <= hi && hi < 1 << 31).then_some((lo, hi))
}

/// The id window and the two keys that go only beside it: alone they would mean "every id", the
/// opposite of what they say.
fn window(confine: &ConfineFile) -> Result<Option<IdWindow>, SpecError> {
    let ids = match &confine.id_window {
        None if confine.id_window_cell_root => return Err(SpecError::Bound("id_window_cell_root")),
        None if confine.id_window_files => return Err(SpecError::Bound("id_window_files")),
        None => return Ok(None),
        Some(text) => id_window(text).ok_or(SpecError::Bound("id_window"))?,
    };
    Ok(Some(IdWindow {
        ids,
        cell_root: confine.id_window_cell_root,
        files: confine.id_window_files,
    }))
}

/// Checks the confinement keys of a file and builds what the launcher applies.
pub(super) fn confinement(confine: ConfineFile) -> Result<Confinement, SpecError> {
    let rights = rights_mask(&confine.rights)?;
    let id_window = window(&confine)?;
    Ok(Confinement {
        uid: confine.user,
        gid: confine.group.or(confine.user),
        groups: confine.groups,
        rights,
        all_rights: confine.rights.iter().any(|name| name == "all"),
        id_window,
        devices: crate::spec_devices::window(&confine.geraete)?,
        slice: confine.slice,
        limits: confine.cgroup,
        dirs: paths(confine.folders.dirs),
        public_dirs: paths(confine.folders.public_dirs),
        owners_kept: paths(confine.folders.owners_kept),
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
