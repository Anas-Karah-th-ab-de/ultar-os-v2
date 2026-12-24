//! The packs on the drives and on the device, as the state shows them.

use std::path::Path;
use ultar_bus::messages::model::{self as bus, Pack, Place, MAX_PACKS};
use ultar_modelpack::source::{find, Found};
use ultar_modelpack::store::Store;
use ultar_modelpack::{choose, Device, Fit, Manifest};

/// What one look at the drives found.
#[derive(Debug, Default)]
pub struct Look {
    /// The signed packs on the drives (in the order of [`Look::packs`] where offered).
    pub found: Vec<Found>,
    /// The packs as the state shows them.
    pub packs: Vec<Pack>,
    /// Manifests no trusted key signed or that are damaged.
    pub refused: u32,
}

/// The state's word for a fit.
pub fn fit_of(fit: Fit) -> bus::Fit {
    match fit {
        Fit::Fits { best: true } => bus::Fit::Best,
        Fit::Fits { best: false } => bus::Fit::Fits,
        Fit::Memory(_) => bus::Fit::Memory,
        Fit::Graphics => bus::Fit::Graphics,
        Fit::Space(_) => bus::Fit::Space,
        Fit::Addition => bus::Fit::Addition,
    }
}

/// Whether a pack with this fit may be installed.
pub fn installable(fit: bus::Fit) -> bool {
    matches!(fit, bus::Fit::Fits | bus::Fit::Best)
}

/// The licences of a pack's files, once each.
fn licences(m: &Manifest) -> String {
    let mut all: Vec<&str> = m.files.iter().map(|f| f.licence.as_str()).collect();
    all.dedup();
    all.join(", ")
}

/// One pack of the state.
pub fn pack_of(m: &Manifest, fit: Fit, installed: bool) -> Pack {
    Pack {
        id: m.id.clone(),
        version: m.version.clone(),
        name: m.name_in("en").to_owned(),
        tier: m.tier.id().to_owned(),
        size: m.total_size(),
        licence: licences(m),
        ram_mb: m.needs.ram_mb,
        fit: if installed {
            bus::Fit::Fits
        } else {
            fit_of(fit)
        },
        place: Place::Stick,
        installed,
    }
}

/// Looks at the drives below `media` (packs signed by a key in `trusted`) and at the record
/// of `store`; installed packs that are on no drive are listed too (without a manifest).
/// `online`: the signed packs the server offered when it was last asked.
pub fn look(
    media: &Path,
    trusted: &Path,
    store: &Store,
    device: &Device,
    online: &[Found],
) -> Look {
    let (mut found, bad) = find(media, trusted);
    found.extend_from_slice(online);
    // the same pack twice: the first one, a drive before the server
    let mut seen = std::collections::BTreeSet::new();
    found.retain(|f| seen.insert((f.manifest.id.clone(), f.manifest.version.clone())));
    found.truncate(MAX_PACKS);
    let manifests: Vec<Manifest> = found.iter().map(|f| f.manifest.clone()).collect();
    let fits = choose(device, &manifests);
    let mut packs: Vec<Pack> = manifests
        .iter()
        .zip(fits)
        .map(|(m, fit)| pack_of(m, fit, store.installed(m)))
        .collect();
    for (pack, from) in packs.iter_mut().zip(&found) {
        if from.server.is_some() {
            pack.place = Place::Server;
        }
    }
    for (id, version) in store.record() {
        let listed = packs.iter().any(|p| p.id == id && p.version == version);
        if !listed && packs.len() < MAX_PACKS {
            packs.push(Pack {
                id,
                version,
                fit: bus::Fit::Fits,
                place: Place::Installed,
                installed: true,
                ..Pack::default()
            });
        }
    }
    let refused = u32::try_from(bad.len()).unwrap_or(u32::MAX);
    Look {
        found,
        packs: ordered(packs),
        refused,
    }
}

/// Installed packs first, then the one to take, then the others that fit, then the rest.
pub fn ordered(mut packs: Vec<Pack>) -> Vec<Pack> {
    let rank = |p: &Pack| match (p.installed, p.fit) {
        (true, _) => 0,
        (false, bus::Fit::Best) => 1,
        (false, bus::Fit::Fits) => 2,
        _ => 3,
    };
    packs.sort_by_key(|p| (rank(p), std::cmp::Reverse(p.size)));
    packs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack(id: &str, fit: bus::Fit, installed: bool, size: u64) -> Pack {
        Pack {
            id: id.into(),
            fit,
            installed,
            size,
            ..Pack::default()
        }
    }

    #[test]
    fn only_a_fitting_pack_may_be_installed() {
        assert!(installable(fit_of(Fit::Fits { best: true })));
        assert!(installable(fit_of(Fit::Fits { best: false })));
        for no in [Fit::Memory(1), Fit::Graphics, Fit::Space(1), Fit::Addition] {
            assert!(!installable(fit_of(no)), "{no:?}");
        }
    }

    #[test]
    fn installed_packs_come_first_then_the_one_to_take() {
        let packs = ordered(vec![
            pack("small", bus::Fit::Fits, false, 1),
            pack("big", bus::Fit::Memory, false, 9),
            pack("best", bus::Fit::Best, false, 5),
            pack("mine", bus::Fit::Fits, true, 2),
        ]);
        let ids: Vec<&str> = packs.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["mine", "best", "small", "big"]);
    }

    #[test]
    fn an_empty_drive_folder_shows_nothing_and_refuses_nothing() {
        let media = tempfile::tempdir().unwrap();
        let trusted = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let device = Device {
            ram_mb: 1024,
            gpu: ultar_modelpack::Gpu::None,
            free: 1 << 40,
        };
        let look = look(
            media.path(),
            trusted.path(),
            &Store::new(data.path()),
            &device,
            &[],
        );
        assert!(look.packs.is_empty() && look.found.is_empty());
        assert_eq!(look.refused, 0);
    }

    #[test]
    fn an_unsigned_manifest_on_a_drive_is_refused() {
        let media = tempfile::tempdir().unwrap();
        let folder = media.path().join("usb0-2048").join("ultar-models");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("x.modelpack.toml"), "format = \"x\"\n").unwrap();
        let trusted = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let device = Device {
            ram_mb: 1024,
            gpu: ultar_modelpack::Gpu::None,
            free: 1 << 40,
        };
        let look = look(
            media.path(),
            trusted.path(),
            &Store::new(data.path()),
            &device,
            &[],
        );
        assert!(look.packs.is_empty());
        assert_eq!(look.refused, 1);
    }
}
