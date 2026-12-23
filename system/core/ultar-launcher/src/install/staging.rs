//! The programs of a verified package on their way in: unpacked, checked, or discarded.

use crate::appid::AppId;
use crate::config::Config;
use crate::error::{LaunchError, PackageError};
use crate::manifest::Manifest;
use crate::programs::{self, Staged};
use ultar_pkg::{PayloadLimits, StreamedPackage};

/// The second pass: the payload of `streamed` unpacked from the file for `id` – after the
/// device was asked for room – and only kept if these were the bytes the signature covers.
/// `None`: the launcher keeps no programs.
pub(super) fn unpack(
    config: &Config,
    id: &AppId,
    streamed: &mut StreamedPackage,
    report: &mut crate::progress::Report,
) -> Result<Option<Staged>, PackageError> {
    let Some(root) = &config.paths.apps.programs_root else {
        return Ok(None);
    };
    let unpacked = streamed
        .unpacked_hint()
        .unwrap_or_else(|| streamed.payload_len());
    crate::space::room(root, unpacked, config.install_reserve)?;
    programs::stage_with(root, id, |dest| {
        streamed.unpack_payload_watched(dest, PayloadLimits::APP, &mut |done, of| {
            report.unpacked(done, of)
        })
    })
    .map(Some)
}

/// Hands `staged` on when it holds the programs of `manifest` and nobody cancelled the
/// installation meanwhile; otherwise what was unpacked is discarded.
pub(super) fn usable(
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
