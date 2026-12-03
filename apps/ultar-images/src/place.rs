//! Where pictures live: the cell binds each granted place of the user at `/areas/<name>`; a
//! `files://<area>/<path>` URI names a file below one of them. Every name is opened from
//! its open folder and a symbolic link is never followed, so nothing outside the areas is
//! reachable through them. The folder of a picture is listed for its other pictures.

use rustix::fd::OwnedFd;
use rustix::fs::{FileType, Mode, OFlags};
use std::fs::File;
use std::path::Path;

/// Longest URI taken.
pub const MAX_URI: usize = 4096;
/// Most pictures of one folder the viewer steps through.
pub const MAX_SIBLINGS: usize = 5000;
/// The endings of the pictures the viewer opens.
pub const ENDINGS: [&str; 8] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "jfif"];

/// Why a picture could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadError {
    /// The system refused.
    Denied,
    /// The file or its folder does not exist (or a link is in the way).
    Missing,
    /// Not a picture format the viewer knows.
    Unsupported,
    /// The file or the picture in it is larger than the viewer takes.
    TooLarge,
    /// The file cannot be read as the picture it says it is.
    Damaged,
}

impl ReadError {
    /// The message key of the reason.
    pub fn key(self) -> &'static str {
        match self {
            ReadError::Denied => "images.error.denied",
            ReadError::Missing => "images.error.missing",
            ReadError::Unsupported => "images.error.unsupported",
            ReadError::TooLarge => "images.error.too_large",
            ReadError::Damaged => "images.error.damaged",
        }
    }

    fn of(e: rustix::io::Errno) -> ReadError {
        match e {
            rustix::io::Errno::ACCESS | rustix::io::Errno::PERM => ReadError::Denied,
            _ => ReadError::Missing,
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

/// Whether the viewer opens a file of this name.
pub fn is_picture_name(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(stem, ext)| {
        !stem.is_empty() && ENDINGS.contains(&ext.to_lowercase().as_str())
    })
}

/// The folder `names` below `areas`, opened one name at a time without following a link.
pub fn open_folder(areas: &Path, names: &[String]) -> Result<OwnedFd, ReadError> {
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mut dir = rustix::fs::open(areas, flags, Mode::empty()).map_err(ReadError::of)?;
    for name in names {
        if !name_ok(name) {
            return Err(ReadError::Missing);
        }
        dir =
            rustix::fs::openat(&dir, name.as_str(), flags, Mode::empty()).map_err(ReadError::of)?;
    }
    Ok(dir)
}

/// The plain file `name` in the open folder (a link, a pipe or a device is not opened).
pub fn open_file(folder: &OwnedFd, name: &str) -> Result<File, ReadError> {
    if !name_ok(name) {
        return Err(ReadError::Missing);
    }
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
    let fd = rustix::fs::openat(folder, name, flags, Mode::empty()).map_err(ReadError::of)?;
    let stat = rustix::fs::fstat(&fd).map_err(ReadError::of)?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile {
        return Err(ReadError::Missing);
    }
    Ok(File::from(fd))
}

/// The pictures of the open folder by name (plain files only), sorted without regard to
/// case, at most [`MAX_SIBLINGS`].
pub fn pictures_in(folder: &OwnedFd) -> Vec<String> {
    let Ok(dir) = rustix::fs::Dir::read_from(folder) else {
        return Vec::new();
    };
    let mut names: Vec<String> = dir
        .flatten()
        .filter(|e| matches!(e.file_type(), FileType::RegularFile | FileType::Unknown))
        .filter_map(|e| e.file_name().to_str().ok().map(str::to_owned))
        .filter(|n| is_picture_name(n) && !n.starts_with('.'))
        .take(MAX_SIBLINGS)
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
    fn picture_names_are_told_by_their_ending() {
        for name in ["a.png", "b.JPG", "c.jpeg", "d.webp", "صورة.gif", "e.v2.bmp"] {
            assert!(is_picture_name(name), "{name}");
        }
        for name in ["a.txt", "png", ".png", "a.png.zip", "a.svg", ""] {
            assert!(!is_picture_name(name), "{name}");
        }
    }
}
