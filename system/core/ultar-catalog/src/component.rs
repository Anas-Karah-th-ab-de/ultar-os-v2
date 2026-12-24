//! Runtime components in the catalogue (`[[component]]`): „Linux programs“, „Windows
//! programs“, „Android apps“ – the Linux area of the service `foreign` as an add-on
//! (`docs/archiv/integration/ultar-foreign.md`, „Der Linux-Bereich als Komponente“).
//!
//! A component is not an app package: it is **two files** next to the catalogue, the small
//! signed `.uap` (it pins the archive's size and SHA-256) and the archive of any size. The
//! signed catalogue pins both, so a Store can check a download before the service sees it.
//! Older Stores ignore the table.

use crate::model::{valid_catalog_id, valid_sha256, CatalogApp};
use serde::{Deserialize, Serialize};

/// The beginning of both file names of a component (the service looks for it).
pub const FILE_PREFIX: &str = "foreign.linux-runtime-";
/// The longest small signed file of a component (the service reads no more).
pub const MAX_COMPONENT_UAP: u64 = 4 << 20;
/// The parts of the Linux area besides the Linux programs themselves.
pub const PARTS: [&str; 2] = ["windows", "android"];

/// The archive of a component and what it must hash to.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ArchivePin {
    /// The archive file next to the catalogue (`foreign.linux-runtime-….tar.gz`).
    pub archive: String,
    /// Its size in bytes.
    pub size_archive: u64,
    /// Its SHA-256 (64 lowercase hex).
    pub sha256_archive: String,
}

/// One runtime component the catalogue offers.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Component {
    /// What the Store shows and the small signed file (`package`, `sha256`,
    /// `size_download`); `source` says which kind of programs it brings.
    #[serde(flatten)]
    pub entry: CatalogApp,
    /// The processor it is built for (`x86_64`, `aarch64`, as `std::env::consts::ARCH`).
    pub arch: String,
    /// The archive.
    #[serde(flatten)]
    pub archive: ArchivePin,
    /// The parts of the area this component has besides Linux programs ([`PARTS`]):
    /// installing it replaces the area, so a part it lacks would be gone.
    #[serde(default)]
    pub provides: Vec<String>,
}

impl Component {
    /// Whether the entry is complete and well formed: both files plainly named and pinned,
    /// a version, known parts. Anything else makes the catalogue damaged.
    pub fn is_valid(&self) -> bool {
        let e = &self.entry;
        let plain = |name: &str, end: &str| {
            valid_catalog_id(name) && name.starts_with(FILE_PREFIX) && name.ends_with(end)
        };
        valid_catalog_id(&e.id)
            && !e.name.ar.is_empty()
            && !e.name.en.is_empty()
            && e.version.as_deref().is_some_and(|v| !v.is_empty())
            && e.pin.package.as_deref().is_some_and(|p| plain(p, ".uap"))
            && e.pin.sha256.as_deref().is_some_and(valid_sha256)
            && e.size_download.is_some_and(|s| s <= MAX_COMPONENT_UAP)
            && plain(&self.archive.archive, ".tar.gz")
            && valid_sha256(&self.archive.sha256_archive)
            && matches!(self.arch.as_str(), "x86_64" | "aarch64")
            && self.provides.iter().all(|p| PARTS.contains(&p.as_str()))
    }

    /// Whether the component has this part of the area.
    pub fn has_part(&self, part: &str) -> bool {
        self.provides.iter().any(|p| p == part)
    }
}

/// A component version as numbers (`26.04-20261120` < `26.04-20261201`), compared the way
/// the service compares them.
pub fn version_key(version: &str) -> Vec<u64> {
    version
        .split(|c: char| !c.is_ascii_digit())
        .filter(|p| !p.is_empty())
        .map(|p| p.parse().unwrap_or(u64::MAX))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Catalog, Source};
    use crate::source::SourceError;

    pub(crate) fn text(extra: &str) -> String {
        let hash = "ab".repeat(32);
        format!(
            "format_version = 1\n[[component]]\nid = \"foreign.windows-programs\"\n\
             category = \"compat\"\nsource = \"windows\"\nicon = \"package\"\n\
             publisher = \"KM Code Craft\"\nversion = \"26.04-20261201\"\narch = \"x86_64\"\n\
             package = \"foreign.linux-runtime-26.04-20261201-windows-amd64.uap\"\n\
             size_download = 2048\nsha256 = \"{hash}\"\n\
             archive = \"foreign.linux-runtime-26.04-20261201-windows-amd64.tar.gz\"\n\
             size_archive = 5000000000\nsha256_archive = \"{hash}\"\nsize_installed = 7\n\
             provides = [\"windows\"]\n{extra}\
             [component.name]\nar = \"برامج Windows\"\nen = \"Windows programs\"\n\
             [component.summary]\nar = \"a\"\nen = \"s\"\n\
             [component.description]\nar = \"a\"\nen = \"d\"\n"
        )
    }

    #[test]
    fn a_component_is_read_with_both_pins() {
        let catalog = Catalog::parse(&text("")).unwrap();
        assert!(catalog.apps.is_empty());
        let c = &catalog.components[0];
        assert_eq!(c.entry.source, Source::Windows);
        assert_eq!(c.entry.size_download, Some(2048));
        assert_eq!(c.archive.size_archive, 5_000_000_000);
        assert!(c.has_part("windows") && !c.has_part("android"));
        assert_eq!(c.entry.name.en, "Windows programs");
    }

    #[test]
    fn an_incomplete_or_odd_component_damages_the_catalogue() {
        let good = text("");
        for (from, to) in [
            ("-windows-amd64.tar.gz", "-windows-amd64.zip"),
            ("archive = \"foreign.", "archive = \"../foreign."),
            ("package = \"foreign.linux-runtime-", "package = \"other-"),
            ("size_download = 2048", "size_download = 5000000"),
            ("arch = \"x86_64\"", "arch = \"mips\""),
            ("provides = [\"windows\"]", "provides = [\"macos\"]"),
            ("version = \"26.04-20261201\"\n", ""),
            ("size_archive = 5000000000\n", ""),
        ] {
            assert!(good.contains(from), "{from}");
            assert_eq!(
                Catalog::parse(&good.replace(from, to)),
                Err(SourceError::Damaged),
                "{from} -> {to}"
            );
        }
    }

    #[test]
    fn ids_are_unique_across_apps_and_components() {
        let twice = format!(
            "{}[[app]]\nid = \"foreign.windows-programs\"\ncategory = \"c\"\nsource = \"ultar\"\n\
             icon = \"i\"\npublisher = \"p\"\n[app.name]\nar = \"a\"\nen = \"e\"\n\
             [app.summary]\nar = \"a\"\nen = \"e\"\n[app.description]\nar = \"a\"\nen = \"e\"\n",
            text("")
        );
        assert_eq!(Catalog::parse(&twice), Err(SourceError::Damaged));
    }

    #[test]
    fn versions_compare_by_their_numbers() {
        assert!(version_key("26.04-20261201") > version_key("26.04-20261128"));
        assert!(version_key("26.10-1") > version_key("26.04-99999999"));
        assert_eq!(version_key("26.04-1"), version_key("26.04-1"));
    }

    /// The release's own entries (`tools/release/catalog/foreign.*.toml`) are ones this
    /// parser takes once the release server filled in its values.
    #[test]
    fn the_release_templates_are_components_this_store_reads() {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tools/release/catalog");
        let mut text = String::from("format_version = 1\n");
        for name in ["linux", "windows", "android"] {
            let file = dir.join(format!("foreign.{name}-runtime.toml"));
            text.push_str(&std::fs::read_to_string(file).unwrap());
        }
        let hash = "cd".repeat(32);
        for (from, to) in [
            ("@VERSION@", "26.04-20261201"),
            ("@ARCH@", "x86_64"),
            ("@DEBARCH@", "amd64"),
            ("@SIZE:package@", "3072"),
            ("@SIZE:archive@", "734003200"),
            ("@UNPACKED@", "1288490188"),
            ("@SHA256:package@", hash.as_str()),
            ("@SHA256:archive@", hash.as_str()),
        ] {
            text = text.replace(from, to);
        }
        let catalog = Catalog::parse(&text).unwrap();
        let sources: Vec<Source> = catalog.components.iter().map(|c| c.entry.source).collect();
        assert_eq!(sources, [Source::Linux, Source::Windows, Source::Android]);
        let android = &catalog.components[2];
        assert_eq!(
            android.archive.archive,
            "foreign.linux-runtime-26.04-20261201-android-amd64.tar.gz"
        );
        assert!(android.has_part("windows"));
        assert!(catalog.components.iter().all(|c| c.entry.name.de.is_some()));
    }
}
