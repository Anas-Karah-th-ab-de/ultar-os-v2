//! Whether a component changes the Linux area: newer, or – when the caller named exactly
//! this one (the Ultar Store) – the same version with a part the area lacks („Windows
//! programs“, „Android apps“). A named component that lacks a part the area has is refused:
//! replacing the area with it would take that part away.

use super::{version_key, Manifest, Part, PREFIX};
use ultar_bus::messages::foreign::MAX_PACKAGE_NAME;

/// The installed Linux area.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Area {
    /// Its version.
    pub version: String,
    /// It has Wine.
    pub windows: bool,
    /// It has the Android runtime.
    pub android: bool,
}

/// What an update does with a component.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    /// It becomes the area.
    Install,
    /// The area is this or newer and lacks nothing of it.
    Unchanged,
    /// The area has a part this component lacks.
    Loses,
}

/// Whether the component has Wine.
pub fn has_windows(part: &Part) -> bool {
    part.components
        .split([',', ' '])
        .any(|c| c.trim() == "windows")
}

/// See the module documentation. `named`: the caller asked for exactly this component.
pub fn decide(area: Option<&Area>, found: &Manifest, named: bool) -> Decision {
    let Some(area) = area else {
        return Decision::Install;
    };
    let (windows, android) = (
        has_windows(&found.component),
        !found.component.android.is_empty(),
    );
    if named && ((area.windows && !windows) || (area.android && !android)) {
        return Decision::Loses;
    }
    let (new, old) = (version_key(&found.version), version_key(&area.version));
    let adds = named && new == old && ((windows && !area.windows) || (android && !area.android));
    if new > old || adds {
        Decision::Install
    } else {
        Decision::Unchanged
    }
}

/// Whether `name` is a file name a caller may name in `RuntimeUpdate::package` (empty: the
/// newest component).
pub fn package_ok(name: &str) -> bool {
    name.is_empty()
        || (name.starts_with(PREFIX)
            && name.ends_with(".uap")
            && name.len() <= MAX_PACKAGE_NAME
            && !name.contains("..")
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')))
}
