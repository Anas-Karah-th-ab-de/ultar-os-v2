//! Where pictures live: below the user's granted areas, named by a `files://` URI and opened
//! without following a link (`ultar-place`, shared with the media app). The folder of a
//! picture is listed for its other pictures.

use rustix::fd::OwnedFd;
pub use ultar_place::{open_file, open_folder, place_of, uri_of, OpenError, Place, MAX_URI};

/// Most pictures of one folder the viewer steps through.
pub const MAX_SIBLINGS: usize = 5000;
/// The endings of the pictures the viewer opens.
pub const ENDINGS: [&str; 11] = [
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "jfif", "tif", "tiff", "svg",
];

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
    /// The process that read it broke off: whatever is in the file, it was too much for it.
    BrokeOff,
    /// It asks for more work than anybody waits for.
    Endless,
    /// The person did not want to wait any longer.
    Stopped,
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
            ReadError::BrokeOff => "images.error.broke_off",
            ReadError::Endless => "images.error.endless",
            ReadError::Stopped => "images.error.stopped",
        }
    }
}

impl From<OpenError> for ReadError {
    fn from(e: OpenError) -> ReadError {
        match e {
            OpenError::Denied => ReadError::Denied,
            OpenError::Missing => ReadError::Missing,
        }
    }
}

/// Whether the viewer opens a file of this name.
pub fn is_picture_name(name: &str) -> bool {
    ultar_place::has_ending(name, &ENDINGS)
}

/// The pictures of the open folder by name (plain files only), sorted without regard to
/// case, at most [`MAX_SIBLINGS`].
pub fn pictures_in(folder: &OwnedFd) -> Vec<String> {
    ultar_place::names_in(folder, is_picture_name, MAX_SIBLINGS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picture_names_are_told_by_their_ending() {
        for name in [
            "a.png",
            "b.JPG",
            "c.jpeg",
            "d.webp",
            "صورة.gif",
            "e.v2.bmp",
            "f.svg",
        ] {
            assert!(is_picture_name(name), "{name}");
        }
        for name in ["a.txt", "png", ".png", "a.png.zip", "a.svgz", ""] {
            assert!(!is_picture_name(name), "{name}");
        }
    }
}
