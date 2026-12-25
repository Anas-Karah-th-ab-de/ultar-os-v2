//! Which files the player takes, and how it gets them: below the user's granted areas, named
//! by a `files://` URI, opened without following a link (`ultar-place`).

use crate::subtitles::{self, Cue};
use std::fs::File;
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

/// One subtitle track the player can show (board MediaVideo, `media.subtitle.track`).
#[derive(Debug, Clone, PartialEq)]
pub struct SubTrack {
    /// Inside the file: its language (ISO 639-2, `und` when it names none); beside the file:
    /// `None`.
    pub language: Option<String>,
    /// Beside the file: the file's name.
    pub file: Option<String>,
    /// Its lines.
    pub cues: Vec<Cue>,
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
    /// Every subtitle track: the files beside the video, then the tracks inside it (the first
    /// one is [`Opened::cues`]).
    pub tracks: Vec<SubTrack>,
    /// The saved play lists of the folder (`.m3u8`).
    pub lists: Vec<String>,
}

/// Every subtitle file beside the video `name` that has lines, in the order of
/// [`subtitles::ENDINGS`].
fn beside(folder: &rustix_fd::OwnedFd, name: &str) -> Vec<SubTrack> {
    subtitles::names_for(name)
        .into_iter()
        .filter_map(|n| {
            let cues = read_cues(folder, &n)?;
            (!cues.is_empty()).then_some(SubTrack {
                language: None,
                file: Some(n),
                cues,
            })
        })
        .collect()
}

fn read_cues(folder: &rustix_fd::OwnedFd, sub_name: &str) -> Option<Vec<Cue>> {
    use std::io::Read;
    let file = open_file(folder, sub_name).ok()?;
    let mut bytes = Vec::new();
    if file
        .take(subtitles::MAX_FILE + 1)
        .read_to_end(&mut bytes)
        .is_err()
        || bytes.len() as u64 > subtitles::MAX_FILE
    {
        return None;
    }
    Some(subtitles::parse_named(
        sub_name,
        &String::from_utf8_lossy(&bytes),
    ))
}

/// The names of a saved play list (`files://` folder of the list, its name): `None` when it
/// cannot be read.
pub fn read_list(areas: &Path, folder: &[String], name: &str) -> Option<Vec<String>> {
    use std::io::Read;
    let dir = open_folder(areas, folder).ok()?;
    let file = open_file(&dir, name).ok()?;
    let mut text = String::new();
    file.take(1 << 20).read_to_string(&mut text).ok()?;
    Some(crate::playlist::from_m3u(&text))
}

/// Saves `list` as the new play list `name` (a file name) in `folder`; `None` when it cannot
/// be written (also when a file of that name is there).
pub fn save_list_as(
    areas: &Path,
    folder: &[String],
    name: &str,
    list: &crate::playlist::PlayList,
) -> Option<String> {
    use std::io::Write;
    let dir = open_folder(areas, folder).ok()?;
    let mut file = ultar_place::create_file(&dir, name).ok()?;
    file.write_all(list.to_m3u().as_bytes()).ok()?;
    Some(name.to_owned())
}

/// Whether there is a file at `place` the player may open.
pub fn is_there(areas: &Path, place: &Place) -> bool {
    open_folder(areas, &place.folder).is_ok_and(|dir| open_file(&dir, &place.name).is_ok())
}

/// The saved play lists of `folder`.
pub fn lists_in(areas: &Path, folder: &[String]) -> Vec<String> {
    open_folder(areas, folder).map_or_else(|_| Vec::new(), |dir| lists(&dir))
}

fn lists(folder: &rustix_fd::OwnedFd) -> Vec<String> {
    names_in(folder, |n| has_ending(n, &[crate::playlist::ENDING]), 64)
}

fn sub_tracks(tracks: Vec<ultar_playback::text::Track>) -> Vec<SubTrack> {
    let track = |t: ultar_playback::text::Track| SubTrack {
        cues: subtitles::of_track(&t.lines),
        language: Some(t.language),
        file: None,
    };
    let mut tracks: Vec<SubTrack> = tracks.into_iter().map(track).collect();
    tracks.retain(|t| !t.cues.is_empty());
    tracks
}

/// The text tracks inside the Matroska or WebM file `source`: a walk through the whole file
/// (`stop` ends it), so never on the window's thread.
pub fn inside(source: &Source, stop: &std::sync::atomic::AtomicBool) -> Vec<SubTrack> {
    sub_tracks(ultar_playback::mkv::text_tracks(source, stop))
}

/// Whether the text tracks of a file of this name are looked for with [`inside`].
pub fn is_matroska_name(name: &str) -> bool {
    has_ending(name, &["mkv", "webm"])
}

/// What lies beside a file in its folder.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Around {
    /// The media files of the folder by name.
    pub siblings: Vec<String>,
    /// The subtitle files beside a video.
    pub beside: Vec<SubTrack>,
    /// The saved play lists of the folder.
    pub lists: Vec<String>,
}

fn around_in(folder: &rustix_fd::OwnedFd, name: &str) -> Around {
    Around {
        siblings: names_in(folder, is_media_name, MAX_SIBLINGS),
        beside: if is_video_name(name) {
            beside(folder, name)
        } else {
            Vec::new()
        },
        lists: lists(folder),
    }
}

/// What lies beside the file at `place`; `None`: its folder cannot be read.
pub fn around(areas: &Path, place: &Place) -> Option<Around> {
    let folder = open_folder(areas, &place.folder).ok()?;
    Some(around_in(&folder, &place.name))
}

/// `file`, called `name`, open for playing, with what lies beside it.
fn opened(file: File, name: &str, around: Around) -> Result<Opened, OpenError> {
    let source = Source::file(file).map_err(|_| OpenError::Missing)?;
    let mut tracks = around.beside;
    // the text tracks inside an MP4 file follow (without a file beside it, the first is shown)
    if mime_of(name) == "video/mp4" {
        tracks.extend(sub_tracks(ultar_playback::text::mp4_tracks(&source)));
    }
    Ok(Opened {
        source,
        siblings: around.siblings,
        cues: tracks.first().map(|t| t.cues.clone()).unwrap_or_default(),
        tracks,
        lists: around.lists,
    })
}

/// The file at `place`, open for playing, with its folder's media files and its subtitles.
pub fn open(areas: &Path, place: &Place) -> Result<Opened, OpenError> {
    let folder = open_folder(areas, &place.folder)?;
    let file = open_file(&folder, &place.name)?;
    opened(file, &place.name, around_in(&folder, &place.name))
}

/// A file the person chose in the system's picker, open for playing: where it lies is not
/// known (yet), it stands alone.
pub fn handed(file: File, name: &str) -> Result<Opened, OpenError> {
    let alone = Around {
        siblings: vec![name.to_owned()],
        ..Around::default()
    };
    opened(file, name, alone)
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
