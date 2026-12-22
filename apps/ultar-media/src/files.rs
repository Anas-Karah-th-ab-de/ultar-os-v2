//! Which files the player takes, and how it gets them: below the user's granted areas, named
//! by a `files://` URI, opened without following a link (`ultar-place`).

use crate::subtitles::{self, Cue};
use std::os::fd as rustix_fd;
use std::path::Path;
use ultar_place::{has_ending, names_in, open_file, open_folder, OpenError, Place};
use ultar_playback::source::Source;

/// Most files of one folder the player steps through.
pub const MAX_SIBLINGS: usize = 5000;
/// Sound files (what the launcher sends as "music").
pub const SOUND: [&str; 9] = [
    "mp3", "flac", "ogg", "oga", "wav", "m4a", "aac", "opus", "wma",
];
/// Video files (what the launcher sends as "video").
pub const VIDEO: [&str; 11] = [
    "mp4", "m4v", "mkv", "webm", "avi", "mov", "wmv", "flv", "mpg", "mpeg", "ts",
];

/// Whether the player opens a file of this name.
pub fn is_media_name(name: &str) -> bool {
    has_ending(name, &SOUND) || has_ending(name, &VIDEO)
}

/// Whether a file of this name is a video by its ending.
pub fn is_video_name(name: &str) -> bool {
    has_ending(name, &VIDEO)
}

/// The media type the ending suggests (a hint for the decoder; the content decides).
pub fn mime_of(name: &str) -> &'static str {
    let ending = name.rsplit_once('.').map(|(_, e)| e.to_lowercase());
    match ending.as_deref() {
        Some("mp3") => "audio/mpeg",
        Some("flac") => "audio/flac",
        Some("ogg" | "oga" | "opus") => "audio/ogg",
        Some("wav") => "audio/wav",
        Some("m4a" | "aac") => "audio/mp4",
        Some("mp4" | "m4v" | "mov") => "video/mp4",
        Some("mkv") => "video/x-matroska",
        Some("webm") => "video/webm",
        Some("avi") => "video/x-msvideo",
        _ => "",
    }
}

/// What opening a file gives the player.
pub struct Opened {
    /// The file, open for playing.
    pub source: Source,
    /// The media files of its folder by name.
    pub siblings: Vec<String>,
    /// The lines of the subtitle file beside a video (`<name>.srt`, `.vtt`, `.ass`, `.ssa`), or
    /// of the text track inside an MP4 file, when there is one.
    pub cues: Vec<Cue>,
}

/// The subtitle file beside the video `name` in its open folder, the first of
/// [`subtitles::ENDINGS`] there is (a link is not followed, a file larger than
/// [`subtitles::MAX_FILE`] is not read).
fn cues_of(folder: &rustix_fd::OwnedFd, name: &str) -> Vec<Cue> {
    use std::io::Read;
    let found = subtitles::names_for(name)
        .into_iter()
        .find_map(|n| open_file(folder, &n).ok().map(|f| (n, f)));
    let Some((sub_name, file)) = found else {
        return Vec::new();
    };
    let mut bytes = Vec::new();
    if file
        .take(subtitles::MAX_FILE + 1)
        .read_to_end(&mut bytes)
        .is_err()
        || bytes.len() as u64 > subtitles::MAX_FILE
    {
        return Vec::new();
    }
    subtitles::parse_named(&sub_name, &String::from_utf8_lossy(&bytes))
}

/// The file at `place`, open for playing, with its folder's media files and its subtitles.
pub fn open(areas: &Path, place: &Place) -> Result<Opened, OpenError> {
    let folder = open_folder(areas, &place.folder)?;
    let file = open_file(&folder, &place.name)?;
    let source = Source::file(file).map_err(|_| OpenError::Missing)?;
    let mut cues = if is_video_name(&place.name) {
        cues_of(&folder, &place.name)
    } else {
        Vec::new()
    };
    // no file beside it: the text track inside an MP4 file (the first one)
    if cues.is_empty() && mime_of(&place.name) == "video/mp4" {
        let tracks = ultar_playback::text::mp4_tracks(&source);
        if let Some(track) = tracks.first() {
            cues = subtitles::of_track(&track.lines);
        }
    }
    let siblings = names_in(&folder, is_media_name, MAX_SIBLINGS);
    Ok(Opened {
        source,
        siblings,
        cues,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_files_are_told_by_their_ending() {
        for name in ["a.mp3", "b.FLAC", "أغنية.m4a", "film.MP4", "c.v2.webm"] {
            assert!(is_media_name(name), "{name}");
        }
        for name in ["a.txt", "mp3", ".mp3", "a.mp3.zip", "a.png", ""] {
            assert!(!is_media_name(name), "{name}");
        }
        assert!(is_video_name("a.mkv") && !is_video_name("a.ogg"));
        assert_eq!(mime_of("x.MP3"), "audio/mpeg");
        assert_eq!(mime_of("x.avi"), "video/x-msvideo");
        assert_eq!(mime_of("x.wmv"), "");
    }
}
