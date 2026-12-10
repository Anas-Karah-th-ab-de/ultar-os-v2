//! Contract of the App-Builder's helper service (`ultar-appbuilder-agent`, in the cell of the
//! app `km-code-craft.appbuilder`): the three agent actions of its manifest – check an app
//! project, build its signed package, install that package on this device for testing
//! (docs/APP-RULES.md §9, WERKSTATT-PLAN).
//!
//! A project is a folder of the person's documents, named as `files://documents/<path>`; the
//! package a build made is named the same way (`…/out/<id>-<version>.uap`). The service signs
//! with the developer key in the app's own data area – the key never leaves it – and installs
//! through the launcher, which checks the signature again and asks an administrator.
//!
//! Who may call is the bus policy's matter (the helper only); what the person confirms is
//! the helper's: `check_project` only looks, `build_package` and `install_package` are
//! confirmed in the system dialog first (manifest `[agent] confirm`).

use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// Name of the service on the bus.
pub const SERVICE: &str = "appbuilder";
/// The app whose cell offers the service (the launcher's id).
pub const APP: &str = "km-code-craft.appbuilder";
/// The only area projects and packages are taken from (the app's `documents:rw`).
pub const AREA: &str = "documents";
/// The ending of a package.
pub const PACKAGE_END: &str = ".uap";
/// How long a caller waits for an answer (an install waits up to a minute for the launcher).
pub const CALL_TIMEOUT_MS: u64 = 90_000;
/// Most findings of a check passed on.
pub const MAX_ISSUES: usize = 32;

/// `Service(code)`: the place is not a folder (or, to install, a `.uap` file) of the
/// person's documents.
pub const ERROR_PLACE: u32 = 1;
/// `Service(code)`: the developer key could not be read or made.
pub const ERROR_KEY: u32 = 2;
/// `Service(code)`: packing, signing, verifying or writing the package failed; nothing kept.
pub const ERROR_PACK: u32 = 3;
/// `Service(code)`: no launcher answered.
pub const ERROR_LAUNCHER: u32 = 4;
/// `Service(code)`: the launcher refused the package (an untrusted key, no administrator).
pub const ERROR_REFUSED: u32 = 5;

/// `appbuilder.check_project` – checks the manifest and the payload of a project.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct CheckProject {
    /// The project folder, `files://documents/<path>`.
    pub project: String,
}

/// Reply to [`CheckProject`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct ProjectReport {
    /// The app id (empty when the check found problems).
    pub id: String,
    /// Its version (the same).
    pub version: String,
    /// What is wrong, one short word each (`no-manifest`, `bad-id`, …; at most
    /// [`MAX_ISSUES`]); empty: the project passed.
    pub issues: Vec<String>,
}

/// `appbuilder.build_package` – checks the project, then packs and signs it with the
/// developer key and verifies the result; kept only when whole.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct BuildPackage {
    /// The project folder, as in [`CheckProject`].
    pub project: String,
}

/// Reply to [`BuildPackage`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct PackageBuilt {
    /// The package, `files://documents/<path>/out/<id>-<version>.uap` (empty when the check
    /// found problems: nothing was built).
    pub package: String,
    /// The id of the key that signed it (what an administrator trusts).
    pub key: String,
    /// What the check found, as in [`ProjectReport::issues`].
    pub issues: Vec<String>,
}

/// `appbuilder.install_package` – installs a package a build made, for testing.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct InstallPackage {
    /// The package, as [`PackageBuilt::package`] names it.
    pub package: String,
}

/// Reply to [`InstallPackage`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct PackageInstalled {
    /// The installed app's id.
    pub app: String,
}

macro_rules! message {
    ($($t:ty),*) => {$(
        impl Message for $t {
            const VERSION: u16 = 1;
        }
    )*};
}

message!(
    CheckProject,
    ProjectReport,
    BuildPackage,
    PackageBuilt,
    InstallPackage,
    PackageInstalled
);

impl Call for CheckProject {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "check_project";
    type Reply = ProjectReport;
}

impl Call for BuildPackage {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "build_package";
    type Reply = PackageBuilt;
}

impl Call for InstallPackage {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "install_package";
    type Reply = PackageInstalled;
}

/// The folders (and name) below the documents that `place` names, decoded; `None` for
/// anything else – another area or scheme, `.`, `..`, a hidden name, an encoded `/`, a
/// control character, too long or too deep (the rules of
/// [`super::mesh_received::inbox_folders`]), or the documents themselves.
pub fn in_documents(place: &str) -> Option<Vec<String>> {
    let (area, parts) = super::mesh_received::inbox_folders(place)?;
    (area == AREA && !parts.is_empty()).then_some(parts)
}

/// Whether `place` can name a project ([`in_documents`]).
pub fn project_ok(place: &str) -> bool {
    in_documents(place).is_some()
}

/// Whether `place` can name a package: a project's place ending in [`PACKAGE_END`].
pub fn package_ok(place: &str) -> bool {
    let named = in_documents(place);
    named.is_some_and(|parts| {
        parts
            .last()
            .is_some_and(|n| n.len() > PACKAGE_END.len() && n.ends_with(PACKAGE_END))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_folders_and_packages_of_the_documents_are_named() {
        assert_eq!(
            in_documents("files://documents/Apps/Notiz%20App/"),
            Some(vec!["Apps".into(), "Notiz App".into()])
        );
        for bad in [
            "",
            "files://documents/",
            "files://home/notes",
            "files://downloads/notes",
            "/areas/documents/notes",
            "files://documents/../etc",
            "files://documents/.ssh",
            "files://documents/a%2Fb",
            "files://documents/a%0Ab",
        ] {
            assert!(!project_ok(bad), "{bad}");
        }
        assert!(package_ok(
            "files://documents/notes/out/acme.notes-1.2.3.uap"
        ));
        for bad in [
            "files://documents/notes",
            "files://documents/notes/out/.uap",
            "files://documents/notes/out/x.uap.part",
            "files://home/out/acme.notes-1.2.3.uap",
        ] {
            assert!(!package_ok(bad), "{bad}");
        }
        assert_eq!(CheckProject::METHOD, "check_project");
        assert_eq!(BuildPackage::METHOD, "build_package");
        assert_eq!(InstallPackage::METHOD, "install_package");
    }
}
