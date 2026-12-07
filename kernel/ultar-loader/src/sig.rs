//! The start-image check of the loader: which keys this build trusts, and its build mark.

use ultar_verity::kernsig::{self, KernSigError, Keys, Role, Signed};

/// This is a laboratory loader (feature `labor`): it also trusts the open development key.
pub const LAB: bool = cfg!(feature = "labor");

/// Mark of the build in the loader file, read by `tools/release/check-loader.sh`.
#[cfg(not(feature = "labor"))]
pub static KENNUNG: [u8; 27] = *b"ULTAR-KENNUNG:LADER=PFLICHT";
/// Mark of the build in the loader file, read by `tools/release/check-loader.sh`.
#[cfg(feature = "labor")]
pub static KENNUNG: [u8; 25] = *b"ULTAR-KENNUNG:LADER=LABOR";

/// The keys this build trusts: the release key; a laboratory build adds the development key.
pub fn keys() -> Keys {
    Keys::builtin(LAB)
}

/// Checks `region` (the PE image followed by its trailer) as an image of `role`.
pub fn check(region: &[u8], role: Role) -> Result<Signed, KernSigError> {
    kernsig::check(region, role, keys().as_slice())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mark_names_the_build() {
        let mark = core::str::from_utf8(&KENNUNG).unwrap();
        assert_eq!(mark.ends_with("LABOR"), LAB);
        assert_eq!(keys().as_slice().len(), if LAB { 2 } else { 1 });
    }
}
