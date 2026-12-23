//! What an app in a cell means by a path (`launcher.install`).
//!
//! An app names a file as its cell shows it: its own data at `/data`, the person's areas at
//! `/areas/<name>`, the drives at `/areas/removable`. The launcher stands outside the cells, where
//! these paths do not exist: until 23.12.2026 every package the Store had loaded into its own data
//! was refused as "not readable" as soon as the Store ran in its cell. Here the name becomes the
//! place on the host – only below what the caller's own cell shows it ([`on_host`]), and never
//! through a link ([`without_links`]): the caller can plant links in its data, not in what the
//! launcher reads for it.

use crate::appid::AppId;
use crate::areas;
use crate::config::Paths;
use crate::error::LaunchError;
use crate::launcher::{lock, Launcher};
use crate::manifest::normalised_absolute;
use crate::platform::Feature;
use std::path::{Path, PathBuf};

/// The caller's own data directory in its cell.
const DATA: &str = "/data/";
/// The person's areas in a cell.
const AREAS: &str = "/areas/";

/// The host's directory and the rest of the path for `named`, as the cell of `app` with the
/// declared areas `files` shows it; `None`: nothing of its cell.
fn on_host(paths: &Paths, app: &str, files: &[String], named: &str) -> Option<(PathBuf, String)> {
    if !normalised_absolute(named) {
        return None;
    }
    if let Some(rest) = named.strip_prefix(DATA) {
        return Some((paths.data_root.join(app), rest.to_owned()));
    }
    let (area, rest) = named.strip_prefix(AREAS)?.split_once('/')?;
    let base = if area == areas::DRIVES {
        areas::wants_drives(files).then(|| paths.apps.drives_root.clone())??
    } else {
        let declared = areas::declared(files).iter().any(|(name, _)| name == area);
        areas::host(paths.areas_root.as_ref().filter(|_| declared)?, area)
    };
    Some((base, rest.to_owned()))
}

/// `base`/`rest` when no part of `rest` is a link.
fn without_links(base: &Path, rest: &str) -> Option<PathBuf> {
    let mut path = base.to_path_buf();
    for part in rest.split('/') {
        path.push(part);
        let meta = std::fs::symlink_metadata(&path).ok()?;
        if meta.file_type().is_symlink() {
            return None;
        }
    }
    Some(path)
}

impl Launcher {
    /// The file on the host that `caller` (a bus identity) names as `named`: for an installed app
    /// that runs in a cell the place its cell shows there, for everybody else the path itself.
    pub(crate) fn named_by(&self, caller: &str, named: &str) -> Result<PathBuf, LaunchError> {
        let itself = || Ok(PathBuf::from(named));
        let Some(id) = caller.strip_prefix("app.").and_then(|i| AppId::new(i).ok()) else {
            return itself();
        };
        let core = lock(&self.core);
        let accepted = &core.config.accept_missing;
        let in_cell = core.platform.require(Feature::Cell, accepted) == Ok(true);
        let Some(manifest) = core.manifest(&id).ok().filter(|_| in_cell) else {
            return itself();
        };
        on_host(&core.config.paths, id.as_str(), &manifest.files, named)
            .and_then(|(base, rest)| without_links(&base, &rest))
            .ok_or(LaunchError::Invalid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths() -> Paths {
        let text = include_str!("../../../../rootfs/etc/ultar/launcher.toml");
        crate::config::Config::parse(text).unwrap().paths
    }

    fn at(files: &[&str], named: &str) -> Option<PathBuf> {
        let files: Vec<String> = files.iter().map(|f| (*f).to_owned()).collect();
        on_host(&paths(), "store", &files, named).map(|(base, rest)| base.join(rest))
    }

    #[test]
    fn a_path_of_the_cell_is_the_place_it_shows() {
        let files = ["app:data:rw", "downloads:rw", "removable"];
        for (named, host) in [
            (
                "/data/catalog-cache/a.uap",
                "/data/ultar/appdata/store/catalog-cache/a.uap",
            ),
            (
                "/areas/downloads/a.uap",
                "/data/ultar/areas/downloads/a.uap",
            ),
            ("/areas/removable/STICK/a.uap", "/media/STICK/a.uap"),
        ] {
            assert_eq!(at(&files, named), Some(PathBuf::from(host)), "{named}");
        }
    }

    #[test]
    fn nothing_outside_the_callers_own_cell_is_named() {
        for named in [
            "/areas/documents/a.uap",            // not declared
            "/areas/removable/STICK/a.uap",      // not declared
            "/areas/downloads",                  // no file
            "/data/../launcher/a.uap",           // no plain path
            "/data/ultar/appdata/files/a.uap/.", // no plain path
            "/media/STICK/a.uap",                // a path of the host
            "/usr/lib/a.uap",
            "data/a.uap",
        ] {
            assert_eq!(at(&["app:data:rw", "downloads:rw"], named), None, "{named}");
        }
        // a host path below /data means the caller's own data, never somebody else's
        assert_eq!(
            at(&["app:data:rw"], "/data/ultar/appdata/files/a.uap"),
            Some("/data/ultar/appdata/store/ultar/appdata/files/a.uap".into())
        );
    }

    #[test]
    fn no_link_leads_out() {
        let base = std::env::temp_dir().join(format!("ultar-named-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("own/dir")).unwrap();
        std::fs::create_dir_all(base.join("other")).unwrap();
        std::fs::write(base.join("own/dir/a.uap"), b"a").unwrap();
        std::fs::write(base.join("other/b.uap"), b"b").unwrap();
        std::os::unix::fs::symlink(base.join("other"), base.join("own/way")).unwrap();
        std::os::unix::fs::symlink(base.join("other/b.uap"), base.join("own/b.uap")).unwrap();
        let own = base.join("own");
        assert_eq!(
            without_links(&own, "dir/a.uap"),
            Some(own.join("dir/a.uap"))
        );
        assert_eq!(without_links(&own, "way/b.uap"), None);
        assert_eq!(without_links(&own, "b.uap"), None);
        assert_eq!(without_links(&own, "dir/missing.uap"), None);
        let _ = std::fs::remove_dir_all(&base);
    }
}
