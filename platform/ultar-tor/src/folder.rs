//! Where Tor keeps its state, and who else may reach it.
//!
//! Who can write into that folder, or into one above it, could hand Tor relays of their own: Arti
//! does not start there. An app in its cell makes every folder open to its own group (umask 007:
//! every app with a file area of the person works on what lies in it). Nobody else is in that
//! group, so it is trusted, and no other one is.

use arti_client::config::TorClientConfigBuilder;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::Path;

/// Makes `dir`, and what is missing above it, for this user alone, whatever the umask; a folder
/// that is there stays as it is. Returns the group that may have access as well.
pub fn make(dir: &Path) -> std::io::Result<Option<u32>> {
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    let made = std::fs::metadata(dir)?;
    Ok(own_group(made.uid(), made.gid()))
}

/// The group a user has for themself: it has the user's number. Any other one may have more
/// members, and root's is no group of this kind.
fn own_group(uid: u32, gid: u32) -> Option<u32> {
    (uid == gid && uid != 0).then_some(gid)
}

/// Arti's settings with its state and cache below `dir`: only this user, root and `group` may
/// be able to change anything on the way there.
pub fn settings(dir: &Path, group: Option<u32>) -> TorClientConfigBuilder {
    let mut settings =
        TorClientConfigBuilder::from_directories(dir.join("state"), dir.join("cache"));
    let access = settings.storage().permissions();
    match group {
        Some(gid) => access.trust_group(gid),
        None => access.trust_no_group_id(),
    };
    settings
}

#[cfg(test)]
mod tests {
    use super::*;
    use arti_client::{ErrorKind, HasKind, TorClient};
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    type Tested = Result<(), Box<dyn std::error::Error>>;

    fn mode(path: &Path) -> std::io::Result<u32> {
        Ok(std::fs::metadata(path)?.mode() & 0o777)
    }

    fn set_mode(path: &Path, mode: u32) -> std::io::Result<()> {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
    }

    /// An empty folder of this test, like the folder the launcher makes for an app.
    fn app_folder(name: &str) -> std::io::Result<PathBuf> {
        let dir =
            std::env::temp_dir().join(format!("ultar-tor-folder-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)?;
        set_mode(&dir, 0o700)?;
        Ok(dir)
    }

    /// Starts Arti below `dir` without the network, twice: the second time it finds what it made.
    fn starts(dir: &Path, group: Option<u32>) -> Result<(), ErrorKind> {
        crate::install_crypto();
        let runtime = tokio::runtime::Runtime::new().map_err(|_| ErrorKind::Other)?;
        runtime.block_on(async {
            for _ in 0..2 {
                let config = settings(dir, group)
                    .build()
                    .map_err(|_| ErrorKind::InvalidConfig)?;
                TorClient::builder()
                    .config(config)
                    .create_unbootstrapped()
                    .map_err(|e| e.kind())?;
            }
            Ok(())
        })
    }

    #[test]
    fn only_the_group_of_the_user_alone_is_trusted() {
        assert_eq!(own_group(20001, 20001), Some(20001), "an app in its cell");
        assert_eq!(own_group(1000, 100), None, "a group of several people");
        assert_eq!(own_group(0, 0), None, "root");
    }

    #[test]
    fn a_new_folder_is_for_the_user_alone_and_an_old_one_stays() -> Tested {
        let app = app_folder("new")?;
        let dir = app.join("share/tor");
        make(&dir)?;
        assert_eq!((mode(&app.join("share"))?, mode(&dir)?), (0o700, 0o700));
        set_mode(&dir, 0o750)?;
        make(&dir)?;
        assert_eq!(mode(&dir)?, 0o750);
        Ok(std::fs::remove_dir_all(app)?)
    }

    /// The browser at the device, 26.12.2026: Tor did not start, because what the app makes is
    /// open to its group. The umask is the whole process's: the test runs in one of its own.
    #[test]
    fn a_folder_open_to_the_own_group_is_taken_and_one_open_to_all_is_not() -> Tested {
        const IN_CELL: &str = "ULTAR_TOR_TEST_IN_CELL";
        const NAME: &str =
            "folder::tests::a_folder_open_to_the_own_group_is_taken_and_one_open_to_all_is_not";
        if std::env::var_os(IN_CELL).is_none() {
            let ended = std::process::Command::new("sh")
                .args(["-c", "umask 007; exec \"$0\" --exact \"$1\""])
                .arg(std::env::current_exe()?)
                .arg(NAME)
                .env(IN_CELL, "1")
                .status()?;
            assert!(ended.success());
            return Ok(());
        }
        let app = app_folder("cell")?;
        let above = app.join(".local/share");
        let dir = above.join("browser/tor");
        std::fs::create_dir_all(&dir)?;
        assert_eq!((mode(&above)?, mode(&dir)?), (0o770, 0o770));
        let own = Some(std::fs::metadata(&dir)?.gid());
        assert_eq!(starts(&dir, own), Ok(()));
        // a group that others may be in: refused, and so is a folder that everybody can change
        assert_eq!(starts(&dir, None), Err(ErrorKind::FsPermissions));
        set_mode(&above, 0o777)?;
        assert_eq!(starts(&dir, own), Err(ErrorKind::FsPermissions));
        Ok(std::fs::remove_dir_all(app)?)
    }
}
