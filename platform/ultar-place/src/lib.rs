//! A viewer's way to the user's files (the picture viewer, the media app): the cell binds
//! each granted place of the user at `/areas/<name>`; a `files://<area>/<path>` URI names a
//! file below one of them. Every name is opened from its open folder and a symbolic link is
//! never followed, so nothing outside the areas is reachable through them. The folder of a
//! file is listed for its neighbours of the same kind.

#![forbid(unsafe_code)]
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

pub mod locate;

use rustix::fd::OwnedFd;
use rustix::fs::{FileType, Mode, OFlags};
use std::fs::File;
use std::path::Path;

/// Longest URI taken.
pub const MAX_URI: usize = 4096;

/// Why a file or folder could not be opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenError {
    /// The system refused.
    Denied,
    /// The file or its folder does not exist (or a link is in the way).
    Missing,
}

impl OpenError {
    fn of(e: rustix::io::Errno) -> OpenError {
        match e {
            rustix::io::Errno::ACCESS | rustix::io::Errno::PERM => OpenError::Denied,
            _ => OpenError::Missing,
        }
    }
}

/// A file below the areas: the names from the area down to the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// The area and the folders below it.
    pub folder: Vec<String>,
    /// The file's name.
    pub name: String,
}

impl Place {
    /// The address of the folder the file lies in, with a `/` at its end.
    pub fn folder_address(&self) -> String {
        let mut address = String::from("files://");
        for part in &self.folder {
            address.push_str(&encode(part));
            address.push('/');
        }
        address
    }

    /// The file's address, as [`place_of`] reads it.
    pub fn address(&self) -> String {
        self.folder_address() + &encode(&self.name)
    }
}

/// A name as one part of a `files://` URI (percent-encoded UTF-8, `/` and `%` too).
fn encode(part: &str) -> String {
    let mut out = String::new();
    for b in part.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn decode(part: &str) -> Option<String> {
    let raw = part.as_bytes();
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'%' {
            let hex = std::str::from_utf8(raw.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(raw[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn name_ok(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && name.len() <= 255
        && !name.chars().any(|c| c == '/' || c.is_control())
}

/// The file a `files://` URI names; `None` for anything else (hostile input: no `..`, no
/// encoded `/`, no control characters).
pub fn place_of(uri: &str) -> Option<Place> {
    if uri.len() > MAX_URI || uri.chars().any(char::is_control) {
        return None;
    }
    let rest = uri.strip_prefix("files://")?;
    let rest = rest.split(['#', '?']).next().unwrap_or("");
    let mut parts = Vec::new();
    for raw in rest.split('/').filter(|p| !p.is_empty()) {
        let part = decode(raw)?;
        if !name_ok(&part) {
            return None;
        }
        parts.push(part);
    }
    let name = parts.pop()?;
    // an area and a name in it
    (!parts.is_empty()).then_some(Place {
        folder: parts,
        name,
    })
}

/// Whether `name` ends in one of `endings` (lower case, without the dot) and has a stem.
pub fn has_ending(name: &str, endings: &[&str]) -> bool {
    name.rsplit_once('.').is_some_and(|(stem, ext)| {
        !stem.is_empty() && endings.contains(&ext.to_lowercase().as_str())
    })
}

/// The folder `names` below `areas`, opened one name at a time without following a link.
pub fn open_folder(areas: &Path, names: &[String]) -> Result<OwnedFd, OpenError> {
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mut dir = rustix::fs::open(areas, flags, Mode::empty()).map_err(OpenError::of)?;
    for name in names {
        if !name_ok(name) {
            return Err(OpenError::Missing);
        }
        dir =
            rustix::fs::openat(&dir, name.as_str(), flags, Mode::empty()).map_err(OpenError::of)?;
    }
    Ok(dir)
}

/// The plain file `name` in the open folder (a link, a pipe or a device is not opened).
pub fn open_file(folder: &OwnedFd, name: &str) -> Result<File, OpenError> {
    if !name_ok(name) {
        return Err(OpenError::Missing);
    }
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
    let fd = rustix::fs::openat(folder, name, flags, Mode::empty()).map_err(OpenError::of)?;
    let stat = rustix::fs::fstat(&fd).map_err(OpenError::of)?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile {
        return Err(OpenError::Missing);
    }
    Ok(File::from(fd))
}

/// A new plain file `name` in the open folder, for writing (never an existing one, never
/// through a link): the media player's saved play lists.
pub fn create_file(folder: &OwnedFd, name: &str) -> Result<File, OpenError> {
    if !name_ok(name) {
        return Err(OpenError::Missing);
    }
    let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let fd = rustix::fs::openat(folder, name, flags, Mode::from_raw_mode(0o644))
        .map_err(OpenError::of)?;
    Ok(File::from(fd))
}

/// The plain files of the open folder that `keep` takes, by name, sorted without regard to
/// case, at most `most`. Hidden files (a leading dot) are left out.
pub fn names_in(folder: &OwnedFd, keep: impl Fn(&str) -> bool, most: usize) -> Vec<String> {
    let Ok(dir) = rustix::fs::Dir::read_from(folder) else {
        return Vec::new();
    };
    let mut names: Vec<String> = dir
        .flatten()
        .filter(|e| matches!(e.file_type(), FileType::RegularFile | FileType::Unknown))
        .filter_map(|e| e.file_name().to_str().ok().map(str::to_owned))
        .filter(|n| keep(n) && !n.starts_with('.'))
        .take(most)
        .collect();
    names.sort_by_cached_key(|n| (n.to_lowercase(), n.clone()));
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uris_name_a_file_below_an_area() {
        let p = place_of("files://media-pictures/%D8%B1%D8%AD%D9%84%D8%A9/a%20b.JPG").unwrap();
        assert_eq!(p.folder, ["media-pictures", "رحلة"]);
        assert_eq!(p.name, "a b.JPG");
        let address = "files://media-pictures/%D8%B1%D8%AD%D9%84%D8%A9/";
        assert_eq!(p.folder_address(), address, "and back again");
        assert_eq!(p.address(), format!("{address}a%20b.JPG"));
        assert_eq!(
            place_of("files://removable/USB/x.png#1").unwrap().folder,
            ["removable", "USB"]
        );
        for bad in [
            "files://documents",
            "files://documents/",
            "files://documents/../etc/passwd",
            "files://documents/%2e%2e/x.png",
            "files://documents/a%2Fb.png",
            "files://documents/a%00.png",
            "files://documents/%zz.png",
            "file:///etc/passwd",
            "https://example.org/a.png",
            "files://documents/a\nb.png",
        ] {
            assert_eq!(place_of(bad), None, "{bad}");
        }
        assert_eq!(
            place_of(&format!("files://d/{}", "a".repeat(MAX_URI))),
            None
        );
    }

    #[test]
    fn a_link_is_never_followed_and_only_plain_files_are_listed() {
        let root = std::env::temp_dir().join(format!("ultar-place-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("docs/sub")).unwrap();
        std::fs::write(root.join("docs/b.MP3"), b"x").unwrap();
        std::fs::write(root.join("docs/A.mp3"), b"x").unwrap();
        std::fs::write(root.join("docs/.hidden.mp3"), b"x").unwrap();
        std::fs::write(root.join("docs/c.txt"), b"x").unwrap();
        std::os::unix::fs::symlink("/etc/hostname", root.join("docs/link.mp3")).unwrap();
        std::os::unix::fs::symlink("/etc", root.join("out")).unwrap();
        let folder = open_folder(&root, &["docs".to_owned()]).unwrap();
        let names = names_in(&folder, |n| has_ending(n, &["mp3"]), 10);
        assert_eq!(names, ["A.mp3", "b.MP3"]);
        assert!(open_file(&folder, "A.mp3").is_ok());
        assert_eq!(
            open_file(&folder, "link.mp3").err(),
            Some(OpenError::Missing)
        );
        assert_eq!(open_file(&folder, "sub").err(), Some(OpenError::Missing));
        assert_eq!(open_file(&folder, "../x").err(), Some(OpenError::Missing));
        assert_eq!(
            open_folder(&root, &["out".to_owned()]).err(),
            Some(OpenError::Missing)
        );
        assert!(!has_ending(".mp3", &["mp3"]) && !has_ending("mp3", &["mp3"]));
        std::fs::remove_dir_all(&root).unwrap();
    }
}
