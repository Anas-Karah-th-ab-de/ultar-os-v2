//! Installing a package: its signature, its identity and its place.
//!
//! An app is its id **and** the key that signed it (review L-1):
//!
//! * a store app's id is `<publisher>.<app>`, the publisher being the name
//!   of the store key's file (`acme.ed25519` → `acme.*`) and, if the
//!   manifest names one, its `publisher`; a system app's id has no
//!   publisher part – so no store package can name a system app;
//! * an id the launcher knows (installed, or removed with its user id and
//!   possibly its data kept) is only ever given to a package of the same
//!   signer, and never in a lower version than the one installed last. A publisher's
//!   new key is the same signer only when the old one signed so
//!   ([`ultar_pkg::handover`], OFFEN-PLAN 2.7).

mod signed;
mod staging;

use crate::appid::AppId;
use crate::config::Config;
use crate::datadir;
use crate::error::{LaunchError, PackageError};
use crate::launcher::{lock, states, Launcher};
use crate::manifest::{normalised_absolute, Manifest};
use crate::perm::{Permission, PermissionSet};
use crate::profile::ProfileName;
use crate::programs::Staged;
use crate::store::Entry;
use crate::version::order as version_order;
use signed::verify;
pub use signed::OwnKey;
use staging::{room_for, unpack};
use std::path::Path;
use ultar_bus::messages::launcher::{HistoryKind, InstallReply};
use ultar_pkg::SignedManifest;

/// Largest package file the launcher takes: 1 GiB, the most the store downloads and the
/// most a payload may hold unpacked ([`ultar_pkg::PayloadLimits::APP`]). The package is read
/// in pieces ([`ultar_pkg::open_stream`]), so this bounds time and disk, not memory.
pub const MAX_PACKAGE: u64 = 1 << 30;

/// The signer every app from another system is recorded with (`launcher.install_foreign`):
/// the SHA-256 of a fixed text, so no key of a package can ever be it.
pub fn foreign_signer() -> String {
    crate::store::digest(b"ultar.launcher.install_foreign.v1")
}

/// Whether the id fits who signed the package.
pub fn id_fits_signer(
    id: &AppId,
    publisher: Option<&str>,
    key_name: &str,
    profile: ProfileName,
) -> bool {
    match profile {
        ProfileName::System => !id.as_str().contains('.'),
        ProfileName::Standard => {
            // no store key may be named like the apps of other systems
            let key_ok = AppId::new(key_name)
                .is_ok_and(|k| !k.as_str().contains('.') && k.as_str() != crate::foreign::PREFIX);
            let prefix_ok = id
                .as_str()
                .split_once('.')
                .is_some_and(|(p, _)| p == key_name);
            key_ok && prefix_ok && publisher.is_none_or(|p| p == key_name)
        }
        ProfileName::Foreign => crate::foreign::is_foreign_id(id) && key_name.is_empty(),
    }
}

/// Whether `previous` (a stored signer) names the key of `fingerprint`: the
/// same full identity, or – an entry of state format 2 – its 16-digit short id.
fn same_signer(previous: &str, fingerprint: &str) -> bool {
    fingerprint.len() == 64
        && (previous == fingerprint || (previous.len() == 16 && fingerprint.starts_with(previous)))
}

/// Whether a package signed by the key `fingerprint` (full SHA-256) in
/// `version` may take over `previous`.
pub fn may_replace(previous: &Entry, fingerprint: &str, version: &str) -> Result<(), PackageError> {
    if !same_signer(&previous.signer, fingerprint) {
        return Err(PackageError::Signer);
    }
    not_downwards(previous, version)
}

/// Whether the hand-overs beside the store keys lead from the key `old` to the key `new` for the
/// publisher of the app `id` (`acme` of `acme.game`; a system app has none: its key changes with
/// the image, [`may_replace_system`]).
pub(crate) fn handed_over(config: &Config, id: &AppId, old: &str, new: &str) -> bool {
    let Some((publisher, _)) = id.as_str().split_once('.') else {
        return false;
    };
    let all = ultar_pkg::handover::in_dir(&config.paths.store_keys);
    ultar_pkg::handover::leads(&all, publisher, old, new)
}

/// Whether a system app (verified with a key of the system's own key directory) signed by
/// `fingerprint` in `version` may take over `previous`, a system app too. The same signer: never
/// downwards. Another signer only when the previous one is no longer a key of the system's key
/// directory (`trusted`: the full identities it holds now): the system key is part of the verified
/// system image and changes with it (a build without `SYSTEM_KEY` makes its own,
/// `docs/archiv/integration/release.md`); after an update its apps are signed by the new key, and refusing
/// them left every system app at the old version (OFFEN-PLAN 7.20, Beelink 10.12.2026). While the
/// previous key is still trusted, a second system key takes over nothing (L-1).
pub fn may_replace_system(
    previous: &Entry,
    fingerprint: &str,
    version: &str,
    trusted: &[String],
) -> Result<(), PackageError> {
    if !same_signer(&previous.signer, fingerprint)
        && trusted.iter().any(|k| same_signer(&previous.signer, k))
    {
        return Err(PackageError::Signer);
    }
    not_downwards(previous, version)
}

fn not_downwards(previous: &Entry, version: &str) -> Result<(), PackageError> {
    match version_order(version, &previous.version) {
        Some(std::cmp::Ordering::Less) => Err(PackageError::Downgrade),
        None if version != previous.version => Err(PackageError::Downgrade),
        _ => Ok(()),
    }
}

/// The manifest of a verified package, if its id fits its signer and its profile admits it.
fn admitted(signed: &SignedManifest, profile_name: ProfileName) -> Result<Manifest, PackageError> {
    let manifest = Manifest::parse(&signed.bytes).map_err(PackageError::Manifest)?;
    let publisher = manifest.publisher.as_deref();
    if !id_fits_signer(&manifest.id, publisher, &signed.key_name, profile_name) {
        return Err(PackageError::Publisher);
    }
    profile_name
        .profile()
        .admit(&manifest)
        .map_err(PackageError::Profile)?;
    Ok(manifest)
}

impl Launcher {
    /// Verifies the package at `package`, unpacks its payload as the app's program
    /// directory ([`crate::programs`]) and registers it. A device without room for it
    /// answers `PackageError::NoSpace` and keeps nothing ([`crate::space`]); how far it got
    /// goes out on `launcher.progress` ([`crate::progress`]).
    pub fn install(&self, package: &str) -> Result<InstallReply, LaunchError> {
        self.install_with(package, Path::new(package), None, None)
    }

    /// Like [`Self::install`], but asks first, as [`Self::install_for`] does for a caller.
    pub fn install_asking(
        &self,
        package: &str,
        ask: &dyn Fn(&crate::confirm::Change) -> bool,
    ) -> Result<InstallReply, LaunchError> {
        self.install_with(package, Path::new(package), None, Some(ask))
    }

    /// The installation `caller` asks for over the bus: `package` as the caller sees it
    /// (`crate::callerpath`). With `ask` a new app or language pack and an update that wants more
    /// than the installed version ([`crate::confirm::widens`]) are only installed when it
    /// says yes (the Store's call, [`crate::confirm`]). The package is verified before the
    /// question and stays open meanwhile: what is installed is what was asked about. `own`: the
    /// package is one this device made ([`OwnKey`]).
    pub(crate) fn install_for(
        &self,
        caller: &str,
        package: &str,
        own: Option<&OwnKey>,
        ask: Option<&dyn Fn(&crate::confirm::Change) -> bool>,
    ) -> Result<InstallReply, LaunchError> {
        self.install_with(package, &self.named_by(caller, package)?, own, ask)
    }

    /// `package`: as the caller named it (its progress says so); `file`: where it lies.
    fn install_with(
        &self,
        package: &str,
        file: &Path,
        own: Option<&OwnKey>,
        ask: Option<&dyn Fn(&crate::confirm::Change) -> bool>,
    ) -> Result<InstallReply, LaunchError> {
        if !normalised_absolute(package) {
            return Err(LaunchError::Invalid);
        }
        let mark = self.running.begin(package);
        // one installation at a time, and nothing is freed while it unpacks
        let programs = lock(&self.programs);
        let config = lock(&self.core).config.clone();
        let mut report = crate::progress::Report::new(self, package);
        let watch = &mut |done, of| report.checked(done, of);
        let (mut streamed, profile_name) =
            verify(&config, file, own, watch).map_err(LaunchError::Package)?;
        mark.go_on()?;
        let signed = streamed.manifest.clone();
        let locale = crate::locale::package_of(&signed.bytes);
        let manifest = match &locale {
            Some(_) => None,
            None => Some(admitted(&signed, profile_name).map_err(LaunchError::Package)?),
        };
        // the question waits without the lock: other installations and freeing go on
        let change = match ask {
            None => None,
            Some(_) => {
                let what = (locale.as_ref(), manifest.as_ref());
                self.change_of_package(&config, what, (&signed, profile_name))?
            }
        };
        let change = change.map(|c| c.made_here(own.is_some()));
        let _programs = match (ask, change) {
            (Some(ask), Some(change)) => {
                room_for(&config, &streamed).map_err(LaunchError::Package)?;
                drop(programs);
                if !ask(&change) {
                    return Err(LaunchError::Declined);
                }
                lock(&self.programs)
            }
            _ => programs,
        };
        mark.go_on()?;
        if let Some(pack) = locale {
            return self.install_locale(&config, &pack, &mut streamed, profile_name);
        }
        let Some(manifest) = manifest else {
            return Err(LaunchError::Invalid);
        };
        if let Some(said) = self.stays_as_it_is(&config, &manifest, &signed, profile_name) {
            return said;
        }
        let staged = unpack(&config, &manifest, &mut streamed, &mut report, &mark)?;
        let _finishing = report.finishing();
        self.register(&manifest, &signed, profile_name, staged)
            .map_err(crate::space::of_install)
    }

    /// What installing the verified package changes that the person is asked about: a language
    /// pack not installed yet, or what [`Self::change_of`] says for an app. Nobody is asked about
    /// an app that is refused anyway ([`Self::may_register`]).
    fn change_of_package(
        &self,
        config: &Config,
        (locale, manifest): (Option<&crate::locale::LocalePackage>, Option<&Manifest>),
        (signed, profile_name): (&SignedManifest, ProfileName),
    ) -> Result<Option<crate::confirm::Change>, LaunchError> {
        if let Some(manifest) = manifest {
            Self::may_register(&lock(&self.core), manifest, signed, profile_name)?;
        }
        Ok(match (locale, manifest) {
            (Some(pack), _) => (!crate::locale::has_locale(config, &pack.tag)).then(|| {
                crate::confirm::Change::Install {
                    app: crate::names::Named {
                        name: pack.name.clone(),
                        id: pack.tag.clone(),
                    },
                    version: pack.version.clone(),
                }
            }),
            (None, Some(manifest)) => self.change_of(manifest),
            (None, None) => None,
        })
    }

    /// What installing `manifest` changes that the person is asked about: a new app (also one
    /// removed earlier), or an update that wants more than the installed version; `None` for
    /// an update without new rights.
    fn change_of(&self, manifest: &Manifest) -> Option<crate::confirm::Change> {
        let core = lock(&self.core);
        let app = manifest.names.named(core.look.lang(), manifest.id.as_str());
        let version = manifest.version.clone();
        if core.installed(&manifest.id).is_err() {
            return Some(crate::confirm::Change::Install { app, version });
        }
        match core.manifest(&manifest.id) {
            Ok(old) if !crate::confirm::widens(&old, manifest) => None,
            _ => Some(crate::confirm::Change::Widen { app, version }),
        }
    }

    /// Registers an app from another system (`launcher.install_foreign`, only callers
    /// that hold `launcher.foreign`): its manifest, made by the service for such apps after
    /// the person confirmed, gets the profile `app.foreign`.
    pub fn install_foreign(&self, manifest: &str) -> Result<InstallReply, LaunchError> {
        let bytes = manifest.as_bytes();
        let parsed = crate::foreign::parse(bytes)
            .map_err(|e| LaunchError::Package(PackageError::Manifest(e)))?;
        let profile = ProfileName::Foreign;
        profile
            .profile()
            .admit(&parsed)
            .map_err(|e| LaunchError::Package(PackageError::Profile(e)))?;
        let fingerprint = foreign_signer();
        let signed = SignedManifest {
            bytes: bytes.to_vec(),
            key_id: fingerprint[..16].to_owned(),
            key_name: String::new(),
            key_fingerprint: fingerprint,
        };
        self.register(&parsed, &signed, profile, None)
    }

    /// Records the app; `staged`: its unpacked payload, which becomes its program
    /// directory once every check passed – and only stays when the state was written.
    fn register(
        &self,
        manifest: &Manifest,
        signed: &SignedManifest,
        profile_name: ProfileName,
        staged: Option<Staged>,
    ) -> Result<InstallReply, LaunchError> {
        let mut core = lock(&self.core);
        let allowed = Self::may_register(&core, manifest, signed, profile_name);
        let swapped = match (allowed, staged) {
            (Err(e), staged) => {
                if let Some(staged) = staged {
                    staged.discard();
                }
                return Err(e);
            }
            (Ok(()), None) => None,
            (Ok(()), Some(staged)) => {
                // a running app keeps the version it was started from until it ends
                let staged = if core.live(&manifest.id) {
                    staged.while_running()
                } else {
                    staged
                };
                Some(staged.swap().map_err(|e| match e.kind() {
                    std::io::ErrorKind::ResourceBusy => LaunchError::Busy,
                    kind => LaunchError::Storage(crate::store::StateError::Io(kind)),
                })?)
            }
        };
        let (before, kept) = crate::previous::kept_before(&core, manifest);
        let recorded = Self::record(&mut core, manifest, signed, profile_name);
        core.sizes.forget(&manifest.id);
        match (&recorded, swapped) {
            (Ok(_), Some(swapped)) => swapped.keep_previous(kept.as_ref()),
            (Err(_), Some(swapped)) => swapped.undo(),
            (_, None) => {}
        }
        if recorded.is_ok() {
            let kind = match &before {
                None => HistoryKind::Installed,
                Some(_) => HistoryKind::Updated,
            };
            crate::previous::note(
                &core.config.paths.state_dir,
                &manifest.id,
                kind,
                &manifest.version,
            );
            drop(core);
            self.note("launcher.installed", &manifest.id);
        }
        recorded
    }

    /// Whether the package may become the app `manifest.id` now.
    fn may_register(
        core: &crate::launcher::Core,
        manifest: &Manifest,
        signed: &SignedManifest,
        profile_name: ProfileName,
    ) -> Result<(), LaunchError> {
        if core.stopping {
            return Err(LaunchError::ShuttingDown);
        }
        if let Some(previous) = core.store.state.get(&manifest.id) {
            // an app of one profile never takes over the id of another profile's app
            if previous.profile != profile_name {
                return Err(LaunchError::Package(PackageError::Signer));
            }
            // apps from other systems follow their package manager's versions
            let version = if profile_name == ProfileName::Foreign {
                &previous.version
            } else {
                &manifest.version
            };
            // both are system apps here (same profile): the key of a new system image takes over
            // the apps of a key the image no longer holds, never those of a key it still trusts
            let allowed = if profile_name == ProfileName::System {
                let trusted = ultar_pkg::trusted_fingerprints(&core.config.paths.system_keys);
                may_replace_system(previous, &signed.key_fingerprint, version, &trusted)
            } else {
                let (old, new) = (&previous.signer, &signed.key_fingerprint);
                match handed_over(&core.config, &manifest.id, old, new) {
                    true => not_downwards(previous, version),
                    false => may_replace(previous, new, version),
                }
            };
            allowed.map_err(LaunchError::Package)?;
        }
        Ok(())
    }

    fn record(
        core: &mut crate::launcher::Core,
        manifest: &Manifest,
        signed: &SignedManifest,
        profile_name: ProfileName,
    ) -> Result<InstallReply, LaunchError> {
        let id = manifest.id.clone();
        let previous = core.store.state.get(&id).cloned();
        let uid = core.store.state.uid_for(&id)?;
        let owner = core.owner(uid)?;
        datadir::ensure_app_dir(&core.config.paths.data_root, id.as_str(), owner)
            .map_err(|_| LaunchError::StartFailed)?;
        let granted = granted_after(manifest, profile_name, previous);
        let digest = core.store.save_manifest(&id, &signed.bytes)?;
        let entry = Entry {
            uid,
            profile: profile_name,
            installed: true,
            version: manifest.version.clone(),
            digest,
            granted,
            signer: signed.key_fingerprint.clone(),
        };
        core.store.state.put(id, entry.clone());
        core.store.save()?;
        core.write_rights_or_withdraw()?;
        Ok(reply(manifest, &entry))
    }
}

/// What the caller hears about the installed app.
fn reply(manifest: &Manifest, entry: &Entry) -> InstallReply {
    InstallReply {
        app: manifest.id.to_string(),
        uid: entry.uid,
        profile: entry.profile.word().to_owned(),
        declared: states(manifest.declared, entry.granted),
    }
}

/// What the app holds once installed: an update keeps what the user granted, as far as it
/// is still declared, and the profile adds what it grants at once.
pub(crate) fn granted_after(
    manifest: &Manifest,
    profile_name: ProfileName,
    previous: Option<Entry>,
) -> PermissionSet {
    let kept = previous
        .filter(|e| e.installed)
        .map_or(PermissionSet::EMPTY, |e| e.granted);
    let initial = profile_name.profile().initial_grants(manifest);
    PermissionSet::of(
        &manifest
            .declared
            .iter()
            .filter(|p| kept.has(*p) || initial.has(*p))
            .collect::<Vec<Permission>>(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::digest;

    fn id(text: &str) -> AppId {
        AppId::new(text).unwrap()
    }

    #[test]
    fn ids_fit_their_signer() {
        let (system, store) = (ProfileName::System, ProfileName::Standard);
        assert!(id_fits_signer(&id("camera"), None, "km", system));
        assert!(!id_fits_signer(&id("acme.camera"), None, "km", system));
        assert!(id_fits_signer(&id("acme.game"), None, "acme", store));
        assert!(id_fits_signer(
            &id("acme.game"),
            Some("acme"),
            "acme",
            store
        ));
        assert!(!id_fits_signer(
            &id("acme.game"),
            Some("other"),
            "acme",
            store
        ));
        assert!(
            !id_fits_signer(&id("camera"), None, "acme", store),
            "a store app cannot take a system id"
        );
        assert!(!id_fits_signer(&id("other.game"), None, "acme", store));
        assert!(!id_fits_signer(&id("acme.game"), None, "Acme", store));
        assert!(!id_fits_signer(&id("acme.game"), None, "", store));
    }

    /// 7.20 and L-1: a system app changes signer only with a new system image.
    #[test]
    fn a_new_system_key_takes_over_only_from_a_retired_one() {
        let full = "0123456789abcdef".repeat(4);
        let previous = Entry {
            uid: 20000,
            profile: ProfileName::System,
            installed: false,
            version: "1.4.0".into(),
            digest: digest(b"m"),
            granted: PermissionSet::EMPTY,
            signer: full.clone(),
        };
        // a system app after an update: the new system key takes over the apps of a key the
        // image no longer holds, never downwards (7.20)
        let other = "fedcba9876543210".repeat(4);
        assert_eq!(
            may_replace(&previous, &other, "1.5"),
            Err(PackageError::Signer)
        );
        let new_image = [other.clone()];
        assert_eq!(
            may_replace_system(&previous, &other, "1.5", &new_image),
            Ok(())
        );
        assert_eq!(
            may_replace_system(&previous, &other, "1.4.0", &new_image),
            Ok(())
        );
        assert_eq!(
            may_replace_system(&previous, &other, "1.3.9", &new_image),
            Err(PackageError::Downgrade)
        );
        // L-1: while the previous key is still a system key, a second one takes over nothing
        let both = [full.clone(), other.clone()];
        assert_eq!(
            may_replace_system(&previous, &other, "2.0", &both),
            Err(PackageError::Signer)
        );
        assert_eq!(may_replace_system(&previous, &full, "1.5", &both), Ok(()));
    }

    #[test]
    fn only_the_same_signer_replaces_and_never_downwards() {
        let full = "0123456789abcdef".repeat(4);
        let mut previous = Entry {
            uid: 20000,
            profile: ProfileName::System,
            installed: false,
            version: "1.4.0".into(),
            digest: digest(b"m"),
            granted: PermissionSet::EMPTY,
            signer: full.clone(),
        };
        assert_eq!(may_replace(&previous, &full, "1.4.0"), Ok(()));
        assert_eq!(may_replace(&previous, &full, "1.10"), Ok(()));
        // R2-2: a key whose short id is the same but whose full identity differs is another signer
        let twin = format!("0123456789abcdef{}", "f".repeat(48));
        assert_eq!(
            may_replace(&previous, &twin, "9.0"),
            Err(PackageError::Signer)
        );
        assert_eq!(
            may_replace(&previous, &"fedcba9876543210".repeat(4), "9.0"),
            Err(PackageError::Signer)
        );
        assert_eq!(
            may_replace(&previous, &full, "1.3.9"),
            Err(PackageError::Downgrade)
        );
        assert_eq!(
            may_replace(&previous, &full, "1.4.x"),
            Err(PackageError::Downgrade)
        );
        // an entry of state format 2 holds the short id: its own key still replaces it
        previous.signer = "0123456789abcdef".into();
        assert_eq!(may_replace(&previous, &full, "1.5"), Ok(()));
        assert_eq!(
            may_replace(&previous, "0123456789abcdef", "1.5"),
            Err(PackageError::Signer),
            "a short id is never the new signer"
        );
    }
}
