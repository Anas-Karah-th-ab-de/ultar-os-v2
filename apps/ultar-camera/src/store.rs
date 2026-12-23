//! Where pictures and scans are kept: photos in the person's pictures (folder `Kamera`), scans
//! in the documents (folder `Scans`), named by the moment they were taken. A name is never
//! used twice.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Folder of the photos inside the pictures area.
pub const PHOTOS: &str = "Kamera";
/// Folder of the videos inside the videos area.
pub const VIDEOS: &str = "Kamera";
/// Folder of the scans inside the documents area.
pub const SCANS: &str = "Scans";

/// The folders the app saves to.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Places {
    /// Photos (`None`: the app has no pictures area).
    pub photos: Option<PathBuf>,
    /// Scans (`None`: the app has no documents area).
    pub scans: Option<PathBuf>,
    /// Videos (`None`: the app has no videos area).
    pub videos: Option<PathBuf>,
}

impl Places {
    /// The places below the cell's area root (`ULTAR_AREAS`, `/areas` in a cell).
    pub fn in_areas(root: &Path) -> Places {
        let area = |name: &str, folder: &str| {
            let dir = root.join(name);
            dir.is_dir().then(|| dir.join(folder))
        };
        Places {
            photos: area("media-pictures", PHOTOS),
            scans: area("documents", SCANS),
            videos: area("media-videos", VIDEOS),
        }
    }

    /// The places of this start: the areas of the cell.
    pub fn from_env() -> Places {
        match std::env::var_os("ULTAR_AREAS") {
            Some(root) => Places::in_areas(Path::new(&root)),
            None => Places::default(),
        }
    }
}

/// Year, month, day, hour, minute, second of `secs` since 1970 (UTC).
pub fn moment(secs: u64) -> (u64, u64, u64, u64, u64, u64) {
    let (days, rest) = (secs / 86_400, secs % 86_400);
    // days since 1970 to a date of the Gregorian calendar (eras of 400 years)
    let z = days + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    (year, month, day, rest / 3600, rest % 3600 / 60, rest % 60)
}

/// `secs` on the person's clock (the zone the app launcher handed the app): what a file is
/// named by. Someone who takes a picture at 14:03 finds it as 14-03.
pub fn local(secs: u64) -> u64 {
    let at = i64::try_from(secs).unwrap_or(0);
    secs.saturating_add_signed(i64::from(ultar_i18n::tz::session_offset(at)))
}

/// The name of something taken at `secs` ([`local`] time): `2026-12-02_14-03-09`.
pub fn stamp(secs: u64) -> String {
    let (y, mo, d, h, mi, s) = moment(secs);
    format!("{y:04}-{mo:02}-{d:02}_{h:02}-{mi:02}-{s:02}")
}

/// A name not used yet for `<stem>.<ext>` in `dir` (made if missing): the file to write to
/// while it grows (`.part`) and its name when it is complete.
pub fn fresh(dir: &Path, stem: &str, ext: &str) -> io::Result<(PathBuf, PathBuf)> {
    std::fs::create_dir_all(dir)?;
    let mut path = dir.join(format!("{stem}.{ext}"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{stem}-{n}.{ext}"));
        n += 1;
    }
    Ok((path.with_extension(format!("{ext}.part")), path))
}

/// Writes `data` as `<stem>.<ext>` into `dir` (made if missing); a taken name gets `-2`, `-3`…
/// The file is complete or absent: it is written beside and moved into place.
pub fn save(dir: &Path, stem: &str, ext: &str, data: &[u8]) -> io::Result<PathBuf> {
    let (part, path) = fresh(dir, stem, ext)?;
    let written = std::fs::File::create(&part).and_then(|mut f| {
        f.write_all(data)?;
        f.sync_all()
    });
    match written.and_then(|()| std::fs::rename(&part, &path)) {
        Ok(()) => Ok(path),
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            Err(e)
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_moment_becomes_a_date() {
        assert_eq!(stamp(0), "1970-01-01_00-00-00");
        assert_eq!(stamp(951_782_400), "2000-02-29_00-00-00");
        assert_eq!(stamp(1_796_133_789), "2026-12-01_14-03-09");
    }

    #[test]
    fn a_name_is_never_used_twice_and_places_need_their_area() {
        let root = std::env::temp_dir().join(format!("ultar-camera-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("media-pictures")).unwrap();
        let places = Places::in_areas(&root);
        assert_eq!(places.scans, None, "no documents area");
        let dir = places.photos.unwrap();
        let a = save(&dir, "x", "jpg", b"one").unwrap();
        let b = save(&dir, "x", "jpg", b"two").unwrap();
        assert_eq!(a.file_name().unwrap(), "x.jpg");
        assert_eq!(b.file_name().unwrap(), "x-2.jpg");
        assert_eq!(std::fs::read(&b).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2, "no part files");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
