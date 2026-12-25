//! Language packs through the launcher (UI plan §3.6, `docs/archiv/integration/sprachpakete.md`): a
//! package of kind `locale` from the Store or a USB stick is unpacked into
//! `<locales_root>/<tag>/` (`[paths] locales_root`, on the system `/data/ultar/locales`), where
//! every program reads it at run time – the shell and Settings without a restart. It is listed
//! with the apps (profile `locale`) and removed like an app.
//!
//! A language pack changes the words of every surface, the system dialogs too: only a package
//! signed with a **system** key is taken (a Store publisher's key is refused), its `lang.toml`
//! must name the tag of the package, and a lower version never replaces a higher one.

use crate::config::Config;
use crate::error::{LaunchError, PackageError};
use crate::launcher::{lock, Launcher};
use crate::names::{Named, Names};
use crate::profile::ProfileName;
use crate::version::order as version_order;
use serde::Deserialize;
use std::path::{Path, PathBuf};
use ultar_bus::messages::launcher::{AppStatus, InstallReply};
use ultar_pkg::{PayloadLimits, StreamedPackage};

/// The profile word a language pack is listed with.
pub const PROFILE: &str = "locale";
/// The bounds of a language pack's payload: texts, no programs.
const LIMITS: PayloadLimits = PayloadLimits {
    max_bytes: 16 << 20,
    max_entries: 1024,
};
/// The file in a pack folder that keeps the version of its package.
const VERSION_FILE: &str = ".version";

/// The parts of a package manifest that make it a language pack.
#[derive(Deserialize)]
struct Raw {
    id: String,
    version: String,
    kind: String,
    #[serde(default)]
    name: String,
}

/// A language pack package: its tag and its version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalePackage {
    /// The BCP-47 tag (= the pack folder's name).
    pub tag: String,
    /// The language's own name, as the package says it (else the tag).
    pub name: String,
    /// The package version.
    pub version: String,
}

/// The language pack a signed manifest describes (`kind = "locale"`), if it is one.
pub fn package_of(manifest: &[u8]) -> Option<LocalePackage> {
    let text = std::str::from_utf8(manifest).ok()?;
    let raw: Raw = toml::from_str(text).ok()?;
    let name = Names::plain(&raw.name).in_every_language();
    (raw.kind == "locale").then(|| LocalePackage {
        name: name.unwrap_or_else(|| raw.id.clone()),
        tag: raw.id,
        version: raw.version,
    })
}

/// `true` for a tag a pack folder may be named after (never a built-in language).
fn valid_tag(tag: &str) -> bool {
    ultar_i18n::langinfo::valid_tag(tag) && !["ar", "en"].contains(&tag)
}

fn pack_dir(config: &Config, tag: &str) -> Option<PathBuf> {
    let root = config.paths.apps.locales_root.as_ref()?;
    valid_tag(tag).then(|| root.join(tag))
}

fn installed_version(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join(VERSION_FILE)).ok()?;
    Some(text.trim().to_owned())
}

/// Whether the unpacked folder is a pack of `tag`.
fn pack_is_sound(dir: &Path, tag: &str) -> bool {
    let toml = std::fs::read_to_string(dir.join("lang.toml")).unwrap_or_default();
    ultar_i18n::LangInfo::parse(&toml).is_ok_and(|info| info.tag == tag)
}

/// The installed language pack `tag` as a question names it.
pub(crate) fn named(config: &Config, tag: &str) -> Option<Named> {
    let text = std::fs::read_to_string(pack_dir(config, tag)?.join("lang.toml")).ok()?;
    let info = ultar_i18n::LangInfo::parse(&text).ok()?;
    let name = Names::plain(info.name).in_every_language();
    Some(Named {
        name: name.unwrap_or_else(|| tag.to_owned()),
        id: tag.to_owned(),
    })
}

/// Whether the language pack `tag` is installed.
pub(crate) fn has_locale(config: &Config, tag: &str) -> bool {
    pack_dir(config, tag).is_some_and(|dir| installed_version(&dir).is_some())
}

fn remove(path: &Path) {
    let _ = std::fs::remove_dir_all(path);
}

impl Launcher {
    /// Installs a verified language pack package (see the module documentation).
    pub(crate) fn install_locale(
        &self,
        config: &Config,
        package: &LocalePackage,
        streamed: &mut StreamedPackage,
        profile: ProfileName,
    ) -> Result<InstallReply, LaunchError> {
        let refuse = |e| Err(LaunchError::Package(e));
        if profile != ProfileName::System {
            return refuse(PackageError::Publisher);
        }
        let Some(dir) = pack_dir(config, &package.tag) else {
            return refuse(PackageError::Manifest(crate::manifest::ManifestError::Id));
        };
        if let Some(installed) = installed_version(&dir) {
            if version_order(&package.version, &installed) == Some(std::cmp::Ordering::Less) {
                return refuse(PackageError::Downgrade);
            }
        }
        let root = dir.parent().unwrap_or(&dir).to_path_buf();
        let fresh = root.join(format!(".{}.new", package.tag));
        let old = root.join(format!(".{}.old", package.tag));
        remove(&fresh);
        if std::fs::create_dir_all(&fresh).is_err() {
            return refuse(PackageError::NoSpace);
        }
        let unpacked = streamed.unpack_payload(&fresh, LIMITS).is_ok()
            && pack_is_sound(&fresh, &package.tag)
            && std::fs::write(fresh.join(VERSION_FILE), &package.version).is_ok();
        if !unpacked {
            remove(&fresh);
            return refuse(PackageError::Payload);
        }
        remove(&old);
        let _ = std::fs::rename(&dir, &old);
        if std::fs::rename(&fresh, &dir).is_err() {
            let _ = std::fs::rename(&old, &dir);
            remove(&fresh);
            return refuse(PackageError::Payload);
        }
        remove(&old);
        ultar_i18n::registry::rescan();
        self.note_locale("launcher.locale_installed", &package.tag);
        self.tell_locales(&package.tag, true);
        Ok(InstallReply {
            app: package.tag.clone(),
            uid: 0,
            profile: PROFILE.to_owned(),
            declared: Vec::new(),
        })
    }

    /// Removes the language pack `tag`; `None` when `tag` is no installed pack (then it may
    /// be an app).
    pub(crate) fn uninstall_locale(&self, config: &Config, tag: &str) -> Option<u32> {
        let dir = pack_dir(config, tag)?;
        installed_version(&dir)?;
        remove(&dir);
        ultar_i18n::registry::rescan();
        self.note_locale("launcher.locale_removed", tag);
        self.tell_locales(tag, false);
        Some(0)
    }

    /// The installed language packs, as list entries.
    pub(crate) fn locale_list(config: &Config) -> Vec<AppStatus> {
        let Some(root) = &config.paths.apps.locales_root else {
            return Vec::new();
        };
        let Ok(entries) = std::fs::read_dir(root) else {
            return Vec::new();
        };
        let mut packs: Vec<AppStatus> = entries
            .flatten()
            .filter_map(|e| {
                let tag = e.file_name().to_str()?.to_owned();
                let version = installed_version(&e.path()).filter(|_| valid_tag(&tag))?;
                Some(AppStatus {
                    app: tag,
                    uid: 0,
                    profile: PROFILE.to_owned(),
                    version,
                    instances: Vec::new(),
                    size_bytes: None,
                })
            })
            .collect();
        packs.sort_by(|a, b| a.app.cmp(&b.app));
        packs
    }

    /// Tells the programs that show text (`launcher.locales`, OFFEN-PLAN 1.10): they read
    /// their packs again and leave a removed language at once. Without a bus nothing is said.
    fn tell_locales(&self, tag: &str, installed: bool) {
        if let Some(bus) = lock(&self.bus).as_ref() {
            let _ = bus.publish_unconfirmed(&ultar_bus::messages::launcher::LocalesChanged {
                tag: tag.to_owned(),
                installed,
            });
        }
    }

    fn note_locale(&self, key: &'static str, tag: &str) {
        if let Ok(id) = crate::appid::AppId::new(tag) {
            self.note(key, &id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_locale_manifests_are_language_packs() {
        let pack = package_of(b"id = \"fa\"\nversion = \"1.2\"\nkind = \"locale\"\nname = \"x\"\n");
        assert_eq!(
            pack,
            Some(LocalePackage {
                name: "x".into(),
                tag: "fa".into(),
                version: "1.2".into()
            })
        );
        assert_eq!(
            package_of(b"id = \"a.b\"\nversion = \"1\"\nkind = \"native\"\n"),
            None
        );
        assert_eq!(package_of(b"\xff"), None);
        assert!(valid_tag("ku-Arab") && valid_tag("fa"));
        assert!(!valid_tag("ar") && !valid_tag("en") && !valid_tag("../x") && !valid_tag(""));
    }
}
