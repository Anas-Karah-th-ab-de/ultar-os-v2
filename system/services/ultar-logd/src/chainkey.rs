//! The device's own chain key (OFFEN-PLAN 7.8): made once, at the first start.
//!
//! `--chain-key-create` with `--chain-key-file FILE`: when `FILE` does not exist, the
//! service makes 32 bytes from the kernel's random source (`getrandom`) and writes them
//! as `FILE`, mode `0600`, owned by the service's own user (the log service runs as its
//! own user; the service manager made the directory, `0700`). The key is written under a
//! temporary name, synced and then renamed, so a cut-off start never leaves half a key.
//! An existing file is never touched: it is read and checked like any secret file (owner,
//! type, no bits for group or others). No image ships a key – every device has its own, and
//! nothing that left the device (an image, an export) holds it.

use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

/// Length of a made key in bytes (the HMAC-SHA-256 block takes up to 64).
pub const KEY_LEN: usize = 32;

/// Makes the key file at `path` unless something is there already; `Ok(true)`: made now.
pub fn create_if_missing(path: &Path) -> std::io::Result<bool> {
    create_with(path, &mut |bytes| {
        getrandom::getrandom(bytes).map_err(|_| std::io::ErrorKind::Unsupported.into())
    })
}

/// [`create_if_missing`] with the random source `fill` (tests).
pub fn create_with(
    path: &Path,
    fill: &mut dyn FnMut(&mut [u8]) -> std::io::Result<()>,
) -> std::io::Result<bool> {
    if std::fs::symlink_metadata(path).is_ok() {
        return Ok(false);
    }
    let name = path
        .file_name()
        .ok_or(std::io::ErrorKind::InvalidInput)?
        .to_string_lossy()
        .into_owned();
    let dir = path.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
    let fresh = dir.join(format!(".{name}.new"));
    let _ = std::fs::remove_file(&fresh);
    let mut key = [0u8; KEY_LEN];
    let written = fill_key(&mut key, fill).and_then(|()| {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&fresh)?;
        file.write_all(&key)?;
        file.sync_all()
    });
    // the key lives on in the file only
    key.fill(0);
    std::hint::black_box(&key);
    if let Err(error) = written {
        let _ = std::fs::remove_file(&fresh);
        return Err(error);
    }
    std::fs::rename(&fresh, path)?;
    if let Ok(dir) = std::fs::File::open(dir) {
        let _ = dir.sync_all();
    }
    Ok(true)
}

/// Fills `key` from `fill`, again while it ends in a line feed: a secret file loses one trailing
/// line feed when read (`Secret::from_bytes`, for keys typed into an editor), so such a key
/// (1 in 256) was read back one byte short – the test of 21.12.2026 caught it in CI.
fn fill_key(
    key: &mut [u8; KEY_LEN],
    fill: &mut dyn FnMut(&mut [u8]) -> std::io::Result<()>,
) -> std::io::Result<()> {
    for _ in 0..64 {
        fill(key)?;
        if key[KEY_LEN - 1] != b'\n' {
            return Ok(());
        }
    }
    Err(std::io::ErrorKind::InvalidData.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("logd-key-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_key_is_made_once_private_and_whole() {
        let dir = dir("once");
        let path = dir.join("chain.key");
        assert!(create_if_missing(&path).unwrap());
        let first = std::fs::read(&path).unwrap();
        assert_eq!(first.len(), KEY_LEN);
        assert_ne!(first, [0u8; KEY_LEN]);
        let meta = std::fs::metadata(&path).unwrap();
        assert_eq!(meta.permissions().mode() & 0o777, 0o600);
        assert_eq!(
            std::os::unix::fs::MetadataExt::uid(&meta),
            ultar_service::effective_uid()
        );
        // the second start keeps it
        assert!(!create_if_missing(&path).unwrap());
        assert_eq!(std::fs::read(&path).unwrap(), first);
        // and it reads as a checked secret of the service's own user
        let read = ultar_service::read_secret_file(
            &path,
            &ultar_service::SecretFilePolicy::for_current_user(),
        )
        .unwrap();
        assert_eq!(read.expose(), first.as_slice());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_key_never_ends_in_a_line_feed_and_reads_back_whole() {
        let dir = dir("linefeed");
        let path = dir.join("chain.key");
        let mut round = 0u8;
        // the first draw ends in a line feed, the second does not
        let mut source = |bytes: &mut [u8]| {
            round += 1;
            bytes.fill(round);
            if round == 1 {
                bytes[KEY_LEN - 1] = b'\n';
            }
            Ok(())
        };
        assert!(create_with(&path, &mut source).unwrap());
        let made = std::fs::read(&path).unwrap();
        assert_eq!(made, [2u8; KEY_LEN]);
        let read = ultar_service::read_secret_file(
            &path,
            &ultar_service::SecretFilePolicy::for_current_user(),
        )
        .unwrap();
        assert_eq!(read.expose(), made.as_slice());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn no_random_source_leaves_no_key() {
        let dir = dir("norandom");
        let path = dir.join("chain.key");
        let mut broken = |_: &mut [u8]| Err(std::io::ErrorKind::Unsupported.into());
        assert!(create_with(&path, &mut broken).is_err());
        assert!(std::fs::read_dir(&dir).unwrap().next().is_none());
        // two devices never share a key
        let other = dir.join("other.key");
        create_if_missing(&path).unwrap();
        create_if_missing(&other).unwrap();
        assert_ne!(
            std::fs::read(&path).unwrap(),
            std::fs::read(&other).unwrap()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
