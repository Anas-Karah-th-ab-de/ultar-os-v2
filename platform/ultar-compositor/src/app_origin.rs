//! Where the app behind a user id comes from, as the app launcher wrote it (UI plan §3.3:
//! the origin badge "comes from the launcher, not from the app"). Lines
//! `20005 = "android"` (`windows`, `linux`) in the file [`FILE_NAME`] beside the app
//! rights file; apps of the system have no line and no badge.
//!
//! The same trust as the rights file: a regular file of the launcher that nobody else may
//! write, every line valid, every id inside the app range – anything else and no app has
//! an origin (the badges disappear; nothing is claimed that is not proven).

use crate::decor_marks::Badge;
use crate::trusted_file::{Look, TrustedFile};
use std::collections::HashMap;
use std::path::Path;

/// Name of the launcher's origins file, in the directory of the app rights file.
pub const FILE_NAME: &str = "app-origins.toml";

/// The origins file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppOrigins {
    file: TrustedFile,
    first: u32,
    last: u32,
    by_uid: HashMap<u32, Badge>,
}

impl AppOrigins {
    /// The origins file beside the rights file `rights`, for the ids `first..=last`.
    pub fn beside(rights: &Path, first: u32, last: u32, owner: u32) -> Self {
        let path = rights.with_file_name(FILE_NAME);
        Self {
            file: TrustedFile::new(path, owner),
            first,
            last,
            by_uid: HashMap::new(),
        }
    }

    /// Reads the file again if it changed.
    pub fn refresh(&mut self) {
        match self.file.look() {
            Look::Unchanged => {}
            Look::Absent | Look::Refused => self.by_uid.clear(),
            Look::Text(text) => {
                self.by_uid = parse(&text, self.first, self.last).unwrap_or_default()
            }
        }
    }

    /// The origin of `uid`.
    pub fn origin_of(&self, uid: u32) -> Option<Badge> {
        self.by_uid.get(&uid).copied()
    }
}

/// Parses the lines; `None` for any bad line, a repeated id or an id outside the range.
fn parse(text: &str, first: u32, last: u32) -> Option<HashMap<u32, Badge>> {
    let mut by_uid = HashMap::new();
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let (uid, value) = line.split_once('=')?;
        let uid: u32 = uid.trim().parse().ok()?;
        let word = value.trim().strip_prefix('"')?.strip_suffix('"')?;
        let badge = Badge::from_origin(word)?;
        if !(first..=last).contains(&uid) || by_uid.insert(uid, badge).is_some() {
            return None;
        }
    }
    Some(by_uid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    #[test]
    fn lines_are_checked() {
        let ok = parse(
            "# launcher\n20003 = \"android\"\n20004 = \"windows\"\n",
            20000,
            20009,
        );
        let ok = ok.unwrap();
        assert_eq!(ok.get(&20003), Some(&Badge::Android));
        assert_eq!(ok.get(&20004), Some(&Badge::Windows));
        for bad in [
            "20003 = \"helper\"\n",
            "20003 = \"ultar\"\n",
            "811 = \"linux\"\n",
            "20003 = linux\n",
            "20003 = \"linux\"\n20003 = \"android\"\n",
        ] {
            assert_eq!(parse(bad, 20000, 20009), None, "{bad}");
        }
    }

    #[test]
    fn the_launchers_file_beside_the_rights_is_followed() {
        let dir = std::env::temp_dir().join(format!("app-origins-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let me = std::fs::metadata(&dir).unwrap().uid();
        let mut origins = AppOrigins::beside(&dir.join("apps.toml"), 20000, 20009, me);
        origins.refresh();
        assert_eq!(origins.origin_of(20003), None);
        let file = dir.join(FILE_NAME);
        std::fs::write(&file, "20003 = \"android\"\n").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        origins.refresh();
        assert_eq!(origins.origin_of(20003), Some(Badge::Android));
        // writable by others: no origin at all
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o666)).unwrap();
        std::fs::write(&file, "20003 = \"linux\"\n").unwrap();
        origins.refresh();
        assert_eq!(origins.origin_of(20003), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
