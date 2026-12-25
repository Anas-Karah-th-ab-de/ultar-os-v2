//! Rights of app user ids, from the file the app launcher writes
//! (`ultar-launcher`, `docs/archiv/integration/ultar-launcher.md`).
//!
//! Every app runs as its own user id from the launcher's range, so the
//! per-uid limits of the compositor are per app (findings N7/K9), and the
//! `ui.*` permissions the user granted an app reach the compositor as lines
//! `20003 = "ui.capture"` of this file. The file changes while the
//! compositor runs (installs, grants, revokes): it is looked at again when a
//! client says hello, and read again only when it changed.
//!
//! Trusted only when it is a regular file of the configured owner (the
//! launcher) that nobody else may write, at most [`MAX_BYTES`] long, every
//! line valid and every id inside the app range. Anything else gives no app
//! any right (fail closed); ids outside the range never get a right from
//! here – the static rights file is the only source for those.
//!
//! Only [`APP_GRANTABLE`] can come from here: the shell, the keyboard, the
//! lock screen, system dialogs, output configuration and the call screen
//! belong to system services and stay with the static file, whatever the
//! launcher's file says (review S-7, defence in depth).

use crate::app_origin::AppOrigins;
use crate::app_pickers::AppPickers;
use crate::config::RightsTable;
use crate::decor_marks::Badge;
use crate::trusted_file::{Look, TrustedFile};
use std::path::PathBuf;
use ultar_surface::proto::Rights;

pub use crate::trusted_file::MAX_BYTES;
/// The only rights an app can get through the launcher's file.
pub const APP_GRANTABLE: Rights = Rights::CAPTURE
    .union(Rights::OVERLAY)
    .union(Rights::CLIENT_HEADER);

/// What became of the last look at the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppRightsState {
    /// Not looked at yet, or there is no file (no app has a right).
    Absent,
    /// Read and in use.
    Loaded,
    /// Refused: wrong owner or mode, too large, a bad line or an id
    /// outside the range. No app has a right.
    Refused,
}

/// The app rights file, and beside it the launcher's file of app origins.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppRights {
    file: TrustedFile,
    first: u32,
    last: u32,
    table: RightsTable,
    state: AppRightsState,
    origins: AppOrigins,
    pickers: AppPickers,
}

impl AppRights {
    /// The file at `path` for the ids `first..=last`, written by `owner`; the origins are
    /// read from [`crate::app_origin::FILE_NAME`] in the same directory, the pickers
    /// ([`crate::app_pickers`]) too.
    pub fn new(path: PathBuf, first: u32, last: u32, owner: u32) -> Self {
        let origins = AppOrigins::beside(&path, first, last, owner);
        let pickers = AppPickers::beside(&path, first, last, owner);
        Self {
            file: TrustedFile::new(path, owner),
            first,
            last,
            table: RightsTable::default(),
            state: AppRightsState::Absent,
            origins,
            pickers,
        }
    }

    /// What the last look found.
    pub fn state(&self) -> AppRightsState {
        self.state
    }

    /// Reads the files again if they changed since the last look.
    pub fn refresh(&mut self) {
        self.origins.refresh();
        let (table, state) = match self.file.look() {
            Look::Unchanged => return,
            Look::Absent => (RightsTable::default(), AppRightsState::Absent),
            Look::Refused => (RightsTable::default(), AppRightsState::Refused),
            Look::Text(text) => {
                match RightsTable::parse(&text).ok().filter(|table| {
                    table
                        .uids()
                        .all(|uid| (self.first..=self.last).contains(&uid))
                }) {
                    Some(table) => (table, AppRightsState::Loaded),
                    None => (RightsTable::default(), AppRightsState::Refused),
                }
            }
        };
        self.table = table;
        self.state = state;
    }

    /// The rights of `uid` (none outside the app range).
    pub fn rights_of(&self, uid: u32) -> Rights {
        if (self.first..=self.last).contains(&uid) {
            self.table.rights_of(uid).intersect(APP_GRANTABLE)
        } else {
            Rights::NONE
        }
    }

    /// The origin of the app `uid` as the launcher wrote it (none outside the app range).
    pub fn origin_of(&self, uid: u32) -> Option<Badge> {
        self.origins.origin_of(uid)
    }

    /// The app a client of `uid` lets the person choose a file for ([`AppPickers::asker`]).
    pub fn asker_of(&mut self, ticket: &str, uid: u32) -> Option<u32> {
        self.pickers.asker(ticket, uid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    #[test]
    fn the_launchers_file_is_followed_and_checked() {
        let dir = std::env::temp_dir().join(format!("app-rights-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("apps.toml");
        let me = std::fs::metadata(&dir).unwrap().uid();
        let mut apps = AppRights::new(file.clone(), 20000, 20009, me);
        apps.refresh();
        assert_eq!(apps.state(), AppRightsState::Absent);
        let write = |text: &str| {
            std::fs::write(&file, text).unwrap();
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        };
        write("# launcher\n20003 = \"ui.capture,ui.overlay\"\n");
        apps.refresh();
        assert_eq!(apps.state(), AppRightsState::Loaded);
        assert_eq!(
            apps.rights_of(20003),
            Rights::CAPTURE.union(Rights::OVERLAY)
        );
        assert_eq!(apps.rights_of(20004), Rights::NONE);
        assert_eq!(apps.rights_of(811), Rights::NONE);
        // changed (other length): read again
        write("20004 = \"ui.overlay\"\n");
        apps.refresh();
        assert_eq!(apps.rights_of(20003), Rights::NONE);
        assert_eq!(apps.rights_of(20004), Rights::OVERLAY);
        // an id outside the range or a bad line: no app has a right
        write("20004 = \"ui.overlay\"\n811 = \"ui.shell\"\n");
        apps.refresh();
        assert_eq!(apps.state(), AppRightsState::Refused);
        assert_eq!(apps.rights_of(20004), Rights::NONE);
        write("20004 = \"ui.root\"\n");
        apps.refresh();
        assert_eq!(apps.state(), AppRightsState::Refused);
        // writable by others or owned by someone else: refused
        write("20004 = \"ui.overlay\"\n");
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o666)).unwrap();
        apps.refresh();
        assert_eq!(apps.state(), AppRightsState::Refused);
        let mut stranger = AppRights::new(file.clone(), 20000, 20009, me.wrapping_add(1));
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        stranger.refresh();
        assert_eq!(stranger.state(), AppRightsState::Refused);
        // a link in place of the file is not followed
        let target = dir.join("target.toml");
        std::fs::rename(&file, &target).unwrap();
        std::os::unix::fs::symlink(&target, &file).unwrap();
        apps.refresh();
        assert_eq!(apps.state(), AppRightsState::Refused);
        assert_eq!(apps.rights_of(20004), Rights::NONE);
        std::fs::remove_file(&file).unwrap();
        apps.refresh();
        assert_eq!(apps.state(), AppRightsState::Absent);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_launchers_file_never_gives_the_system_ui() {
        let dir = std::env::temp_dir().join(format!("app-rights-sysui-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("apps.toml");
        let all = "ui.shell,ui.input-method,ui.lock-screen,ui.capture,ui.overlay,ui.system-dialog,\
                   ui.output-config,ui.call-screen,ui.client-header,ui.clipboard-bridge,\
                   ui.clipboard-history,ui.remote-input,ui.screen-reader,ui.sight";
        std::fs::write(&file, format!("20003 = \"{all}\"\n")).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        let me = std::fs::metadata(&file).unwrap().uid();
        let mut apps = AppRights::new(file, 20000, 20009, me);
        apps.refresh();
        assert_eq!(apps.state(), AppRightsState::Loaded);
        assert_eq!(apps.rights_of(20003), APP_GRANTABLE);
        for system in [
            Rights::SHELL,
            Rights::INPUT_METHOD,
            Rights::LOCK_SCREEN,
            Rights::SYSTEM_DIALOG,
            Rights::OUTPUT_CONFIG,
            Rights::CALL_SCREEN,
            Rights::CLIPBOARD_BRIDGE,
            Rights::CLIPBOARD_HISTORY,
            Rights::REMOTE_INPUT,
            Rights::SCREEN_READER,
            Rights::SIGHT,
        ] {
            assert!(!apps.rights_of(20003).contains(system));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_static_table_wins_and_app_ids_come_from_the_file() {
        let dir = std::env::temp_dir().join(format!("app-rights-table-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("apps.toml");
        std::fs::write(&file, "20001 = \"ui.capture\"\n20002 = \"ui.overlay\"\n").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        let me = std::fs::metadata(&file).unwrap().uid();
        let mut table =
            RightsTable::parse("1001 = \"ui.shell\"\n20002 = \"ui.lock-screen\"\n").unwrap();
        table.set_apps(AppRights::new(file, 20000, 20009, me));
        assert_eq!(
            table.rights_of(20001),
            Rights::NONE,
            "not read before the first hello"
        );
        table.refresh_apps();
        assert_eq!(table.rights_of(1001), Rights::SHELL);
        assert_eq!(table.rights_of(20001), Rights::CAPTURE);
        assert_eq!(
            table.rights_of(20002),
            Rights::LOCK_SCREEN,
            "the static file wins"
        );
        assert_eq!(table.rights_of(20005), Rights::NONE);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
