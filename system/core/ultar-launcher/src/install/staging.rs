//! The programs of a verified package on their way in: unpacked, checked, or discarded – and
//! what is said where the disk takes nothing.

use crate::appid::AppId;
use crate::config::Config;
use crate::error::{LaunchError, PackageError};
use crate::launcher::{lock, Launcher};
use crate::manifest::Manifest;
use crate::profile::ProfileName;
use crate::programs::{self, Staged};
use crate::store::{digest, Entry, StateError};
use std::path::Path;
use ultar_bus::messages::launcher::InstallReply;
use ultar_pkg::{PayloadLimits, SignedManifest, StreamedPackage};

/// Refuses `streamed` when the device has no room for its programs ([`crate::space`]). Asked
/// before the person is, so that nobody confirms what cannot be installed, and once more
/// before unpacking.
pub(super) fn room_for(config: &Config, streamed: &StreamedPackage) -> Result<(), PackageError> {
    let Some(root) = &config.paths.apps.programs_root else {
        return Ok(());
    };
    let unpacked = streamed.unpacked_hint();
    let unpacked = unpacked.unwrap_or_else(|| streamed.payload_len());
    crate::space::room(root, unpacked, config.install_reserve)
}

/// The second pass: the payload of `streamed` unpacked from the file for the app of `manifest` –
/// after the device was asked for room – and only kept if these were the bytes the signature
/// covers, and then only as [`usable`] says. `None`: the launcher keeps no programs.
pub(super) fn unpack(
    config: &Config,
    manifest: &Manifest,
    streamed: &mut StreamedPackage,
    report: &mut crate::progress::Report,
    mark: &crate::cancel::Mark<'_>,
) -> Result<Option<Staged>, LaunchError> {
    report.app(&manifest.id);
    let staged = match &config.paths.apps.programs_root {
        None => None,
        Some(root) => {
            let staged = room_for(config, streamed)
                .and_then(|()| unpacked(root, &manifest.id, streamed, report));
            Some(staged.map_err(LaunchError::Package)?)
        }
    };
    usable(manifest, staged, mark)
}

fn unpacked(
    root: &Path,
    id: &AppId,
    streamed: &mut StreamedPackage,
    report: &mut crate::progress::Report,
) -> Result<Staged, PackageError> {
    programs::stage_with(root, id, |dest| {
        streamed.unpack_payload_watched(dest, PayloadLimits::APP, &mut |done, of| {
            report.unpacked(done, of)
        })
    })
}

/// Hands `staged` on when it holds the programs of `manifest` and nobody cancelled the
/// installation meanwhile; otherwise what was unpacked is discarded.
fn usable(
    manifest: &Manifest,
    staged: Option<Staged>,
    mark: &crate::cancel::Mark<'_>,
) -> Result<Option<Staged>, LaunchError> {
    let checked = if programs::programs_present(manifest, staged.as_ref()) {
        mark.go_on()
    } else {
        Err(LaunchError::Package(PackageError::Program))
    };
    if let Err(refused) = checked {
        if let Some(staged) = staged {
            staged.discard();
        }
        return Err(refused);
    }
    Ok(staged)
}

impl Launcher {
    /// The answer where the disk takes nothing: an app that is installed exactly so already – the
    /// system's own are installed at every start – stays as it is, anything else is refused.
    /// `None`: it does take something.
    pub(super) fn stays_as_it_is(
        &self,
        config: &Config,
        manifest: &Manifest,
        signed: &SignedManifest,
        profile: ProfileName,
    ) -> Option<Result<InstallReply, LaunchError>> {
        let root = config.paths.apps.programs_root.as_ref()?;
        if !crate::space::only_read(root) {
            return None;
        }
        let core = lock(&self.core);
        let same = |e: &&Entry| {
            e.profile == profile
                && e.signer == signed.key_fingerprint
                && e.digest == digest(&signed.bytes)
        };
        let entry = core.installed(&manifest.id).ok().filter(same);
        let refused = StateError::Io(std::io::ErrorKind::ReadOnlyFilesystem);
        Some(
            entry
                .map(|entry| super::reply(manifest, entry))
                .ok_or(LaunchError::Storage(refused)),
        )
    }
}
