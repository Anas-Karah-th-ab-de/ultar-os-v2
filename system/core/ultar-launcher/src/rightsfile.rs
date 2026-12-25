//! The compositor's rights for app user ids.
//!
//! The compositor tells clients apart by the kernel's peer credentials
//! (`SO_PEERCRED`) and looks up their rights by user id. Since every app
//! has its own id, its per-uid limits apply per app (closing compositor
//! findings N7/K9), and its `ui.*` permissions become lines of this file:
//!
//! ```text
//! 20003 = "ui.capture,ui.overlay"
//! ```
//!
//! The compositor reads the file (`--app-rights`) whenever it changed,
//! accepts only ids inside the app range (`--app-uids`) and only a file
//! owned by the launcher that nobody else may write; a bad file gives no
//! app any right (fail closed). Written atomically, mode `0644`.

use crate::perm::PermissionSet;
use std::path::Path;

/// First line of the file.
const HEADER: &str = "# Written by ultar-launcher: ui permissions of app user ids. Do not edit.\n";

/// The file's text for `(uid, granted)` pairs (only `ui.*` permissions;
/// ids without one are left out).
pub fn render(apps: &[(u32, PermissionSet)]) -> String {
    let mut lines: Vec<(u32, String)> = apps
        .iter()
        .filter_map(|(uid, granted)| {
            let names: Vec<&str> = granted
                .iter()
                .filter(|p| p.is_ui())
                .map(|p| p.name())
                .collect();
            (!names.is_empty()).then(|| (*uid, names.join(",")))
        })
        .collect();
    lines.sort_unstable();
    let mut text = HEADER.to_owned();
    for (uid, names) in lines {
        text.push_str(&format!("{uid} = \"{names}\"\n"));
    }
    text
}

/// Writes the file at `path`.
pub fn write(path: &Path, apps: &[(u32, PermissionSet)]) -> std::io::Result<()> {
    crate::atomic::write(path, render(apps).as_bytes(), 0o644)
}

/// Removes the file at `path` (when it could not be written): the
/// compositor gives no app a right while it is absent. A file that cannot
/// be removed either is left to the compositor's own checks.
pub fn withdraw(path: &Path) {
    if std::fs::symlink_metadata(path).is_ok_and(|m| !m.file_type().is_dir()) {
        let _ = std::fs::remove_file(path);
    }
}

/// First line of the compositor's origins file.
const ORIGINS_HEADER: &str =
    "# Written by ultar-launcher: where the apps of app user ids come from (origin badges). Do not edit.\n";

/// Name of the origins file, beside the compositor's rights file (the compositor reads it
/// from there, `app_origin.rs`).
pub const ORIGINS_FILE: &str = "app-origins.toml";

/// The compositor's origins file for `(uid, origin)` pairs (`android`, `windows`,
/// `linux`): `uid = "android"`, sorted by uid. Apps of the system have no line.
pub fn render_origins(apps: &[(u32, &str)]) -> String {
    let mut lines: Vec<&(u32, &str)> = apps.iter().collect();
    lines.sort_unstable();
    let mut text = ORIGINS_HEADER.to_owned();
    for (uid, origin) in lines {
        text.push_str(&format!("{uid} = \"{origin}\"\n"));
    }
    text
}

/// Writes the origins file beside the rights file `rights` (mode `0644`).
pub fn write_origins(rights: &Path, apps: &[(u32, &str)]) -> std::io::Result<()> {
    let path = rights.with_file_name(ORIGINS_FILE);
    crate::atomic::write(&path, render_origins(apps).as_bytes(), 0o644)
}

/// First line of the list of app user ids.
const IDS_HEADER: &str =
    "# Written by ultar-launcher: which app a user id is (network rules). Do not edit.\n";

/// Name of the list of app user ids, beside the compositor's rights file (the network service
/// reads it from there: a person's rule names an app, the kernel's rule its user id).
pub const IDS_FILE: &str = "app-ids.toml";

/// The list for `(uid, app id)` pairs of the installed apps: `uid = "<id>"`, sorted by uid.
pub fn render_ids(apps: &[(u32, String)]) -> String {
    let mut lines: Vec<&(u32, String)> = apps.iter().collect();
    lines.sort_unstable();
    let mut text = IDS_HEADER.to_owned();
    for (uid, id) in lines {
        text.push_str(&format!("{uid} = \"{id}\"\n"));
    }
    text
}

/// Writes the list beside the rights file `rights` (mode `0644`).
pub fn write_ids(rights: &Path, apps: &[(u32, String)]) -> std::io::Result<()> {
    let path = rights.with_file_name(IDS_FILE);
    crate::atomic::write(&path, render_ids(apps).as_bytes(), 0o644)
}

/// First line of the broker's app map.
const BUS_HEADER: &str =
    "# Written by ultar-launcher: bus identities of app user ids (apps that declare bus access). Do not edit.\n";

/// The bus identity of the app `id`: `app.<id>`.
pub fn bus_identity(id: &str) -> String {
    format!("app.{id}")
}

/// The bus identity of the installed app `id`.
pub(crate) fn app_identity(id: &crate::appid::AppId) -> String {
    bus_identity(ultar_bus::messages::launcher::launcher_id(id.as_str()))
}

/// The broker's app map for `(uid, app id)` pairs of apps that declare bus
/// access (`ultar-busd --app-map`): `uid = "app.<id>"`, sorted by uid.
pub fn render_bus(apps: &[(u32, String)]) -> String {
    let mut lines: Vec<&(u32, String)> = apps.iter().collect();
    lines.sort_unstable();
    let mut text = BUS_HEADER.to_owned();
    for (uid, id) in lines {
        text.push_str(&format!("{uid} = \"{}\"\n", bus_identity(id)));
    }
    text
}

/// Writes the broker's app map at `path` (mode `0644`: the broker reads it,
/// only the launcher writes it).
pub fn write_bus(path: &Path, apps: &[(u32, String)]) -> std::io::Result<()> {
    crate::atomic::write(path, render_bus(apps).as_bytes(), 0o644)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perm::Permission;

    #[test]
    fn origins_are_written_beside_the_rights() {
        let text = render_origins(&[(20005, "windows"), (20003, "android")]);
        assert_eq!(
            text,
            format!("{ORIGINS_HEADER}20003 = \"android\"\n20005 = \"windows\"\n")
        );
        let dir = std::env::temp_dir().join(format!("origins-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        write_origins(&dir.join("apps.toml"), &[(20003, "linux")]).unwrap();
        let written = std::fs::read_to_string(dir.join(ORIGINS_FILE)).unwrap();
        assert!(written.ends_with("20003 = \"linux\"\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_list_of_ids_names_every_app() {
        let apps = [(20003, "photos".to_owned()), (20001, "browser".to_owned())];
        assert_eq!(
            render_ids(&apps),
            format!("{IDS_HEADER}20001 = \"browser\"\n20003 = \"photos\"\n")
        );
        let dir = std::env::temp_dir().join(format!("app-ids-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        write_ids(&dir.join("apps.toml"), &apps).unwrap();
        let written = std::fs::read_to_string(dir.join(IDS_FILE)).unwrap();
        assert_eq!(written, render_ids(&apps));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_ui_permissions_of_app_ids_are_written() {
        let apps = [
            (
                20005,
                PermissionSet::of(&[
                    Permission::Network,
                    Permission::UiOverlay,
                    Permission::UiCapture,
                ]),
            ),
            (20001, PermissionSet::of(&[Permission::Background])),
            (20002, PermissionSet::of(&[Permission::UiShell])),
        ];
        let text = render(&apps);
        assert_eq!(
            text,
            format!("{HEADER}20002 = \"ui.shell\"\n20005 = \"ui.capture,ui.overlay\"\n")
        );
        assert_eq!(render(&[]), HEADER);
    }

    #[test]
    fn the_compositor_reads_what_is_written() {
        let apps = [(
            20005,
            PermissionSet::of(&[Permission::UiSystemDialog, Permission::UiInputMethod]),
        )];
        // the compositor's parser (the same `uid = "names"` format)
        for line in render(&apps).lines().filter(|l| !l.starts_with('#')) {
            let (uid, names) = line.split_once(" = ").unwrap();
            assert_eq!(uid, "20005");
            assert_eq!(names, "\"ui.input-method,ui.system-dialog\"");
        }
        let dir = std::env::temp_dir().join(format!("ulaunch-rights-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        write(&dir.join("apps.toml"), &apps).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("apps.toml")).unwrap(),
            render(&apps)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_bus_map_names_each_declaring_app() {
        let apps = [(20003, "store".to_owned()), (20001, "settings".to_owned())];
        assert_eq!(
            render_bus(&apps),
            format!("{BUS_HEADER}20001 = \"app.settings\"\n20003 = \"app.store\"\n")
        );
        assert_eq!(render_bus(&[]), BUS_HEADER);
        // the broker's own parser accepts it
        let map = ultar_service::UidMap::parse(&render_bus(&apps)).unwrap();
        assert_eq!(map.identity(20001).unwrap().as_str(), "app.settings");
        assert!(map.identity(20002).is_none());
    }
}
