//! The per-app id of every app (`docs/archiv/DEVICE-IDENTITY.md` §12): derived from the installation
//! secret of `ultar-ident` and the app's id, handed to the app as [`ENV`]. Stable for one app on
//! one installation, unrelated between apps; an app never sees the secret, the device code or
//! hardware data.
//!
//! The launcher reads the secret once when it opens (`[paths] ident_secret`, `0640 root:ident`,
//! this start's copy, written by the boot step `ident` before the launcher starts). Without it –
//! first start failed, file damaged or readable by others – apps start without the variable and
//! the log says why once.

use crate::appid::AppId;
use std::path::Path;
use ultar_ident::Secret;
use ultar_service::log::{Level, Logger, Record};

/// The apps' variable with their per-app id (`ULTAR_APP_ID` is the app's name, read by the
/// Wayland bridge and the office suite, and stays that).
pub const ENV: &str = "ULTAR_APP_DEVICE_ID";

/// The default place of the secret (`ultar-ident`'s own).
pub fn default_secret() -> std::path::PathBuf {
    Path::new(ultar_ident::RUN_DIR).join(ultar_ident::SECRET_FILE)
}

/// The secret at `path`; `None` (and a warning in the log) when it cannot be used.
pub fn load(path: &Path, logger: &Logger) -> Option<Secret> {
    match Secret::load(path) {
        Ok(secret) => Some(secret),
        Err(e) => {
            let reason = match e.kind() {
                std::io::ErrorKind::NotFound => "missing",
                std::io::ErrorKind::PermissionDenied => "not_allowed",
                _ => "unreadable",
            };
            logger.emit(Record::new(Level::Warn, "launcher.ident_secret").word("reason", reason));
            None
        }
    }
}

/// The variable of app `id`, or nothing without a secret.
pub fn env(secret: Option<&Secret>, id: &AppId) -> Option<(String, String)> {
    secret.map(|s| (ENV.to_owned(), ultar_ident::app_id(s, id.as_str())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn id(text: &str) -> AppId {
        AppId::new(text).unwrap()
    }

    #[test]
    fn each_app_gets_its_own_id_and_never_the_secret() {
        let secret = Secret::from_bytes([9; 32]);
        let (name, files) = env(Some(&secret), &id("files")).unwrap();
        let (_, camera) = env(Some(&secret), &id("camera")).unwrap();
        assert_eq!(name, ENV);
        assert_eq!(files.len(), 32);
        assert_ne!(files, camera);
        assert_eq!(files, ultar_ident::app_id(&secret, "files"));
        assert_eq!(env(Some(&secret), &id("files")).unwrap().1, files);
        // nothing of the device code in it
        let code = ultar_ident::DeviceCode::of(&secret).to_string();
        assert!(!files.contains(&code) && !code.contains(&files));
    }

    #[test]
    fn without_a_usable_secret_there_is_no_variable() {
        let dir = std::env::temp_dir().join(format!("ultar-ident-launcher-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let logger = Logger::discard();
        let missing = dir.join("missing");
        assert!(load(&missing, &logger).is_none());
        assert_eq!(env(None, &id("files")), None);
        // readable by others: refused like a missing one
        let open = dir.join("open");
        std::fs::write(&open, [5u8; 32]).unwrap();
        std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(load(&open, &logger).is_none());
        // shared with the launcher's group only: used
        std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o640)).unwrap();
        let secret = load(&open, &logger).unwrap();
        assert_eq!(
            env(Some(&secret), &id("files")).unwrap().1,
            ultar_ident::app_id(&Secret::from_bytes([5; 32]), "files")
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
