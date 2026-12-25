//! Which files the player takes, and how it gets them: below the user's granted areas, named
//! by a `files://` URI, opened without following a link (`ultar-place`).

use crate::subtitles::{self, Cue};
use std::fs::File;
use std::os::fd as rustix_fd;
use std::path::Path;
use std::sync::Arc;
use ultar_place::{has_ending, names_in, open_file, open_folder, OpenError, Place};
use ultar_playback::mkv::{self, Subtitles};
use ultar_playback::pictures;
use ultar_playback::source::Source;
use ultar_playback::Effort;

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
    /// Its lines of text.
    pub cues: Vec<Cue>,
    /// Its lines when they are pictures (a Blu-ray's, a DVD's); there is no text then.
    pub pictures: Option<Arc<pictures::Track>>,
}

/// A subtitle file whose lines are pictures. To find them the whole file is walked through
/// ([`PictureFile::tracks`]), so it is only opened here.
#[derive(Clone)]
pub struct PictureFile {
    name: String,
    form: PictureForm,
}

#[derive(Clone)]
enum PictureForm {
    /// `.sup`, a Blu-ray's.
    Sup(Source),
    /// `.sub`, a DVD's, with the text of its `.idx` when that is there.
    Sub(Option<String>, Source),
}

impl std::fmt::Debug for PictureFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PictureFile({})", self.name)
    }
}

impl PartialEq for PictureFile {
    fn eq(&self, other: &PictureFile) -> bool {
        self.name == other.name
    }
}

impl PictureFile {
    /// Endings of files this may be.
    pub const ENDINGS: [&str; 3] = ["sup", "idx", "sub"];

    /// `file` as the person chose it, called `name`; an `.idx` holds no pictures itself: for it
    /// there is [`PictureFile::pair`].
    pub fn of(file: File, name: &str) -> Option<PictureFile> {
        let source = || Source::file(file).ok();
        let form = if has_ending(name, &["sup"]) {
            PictureForm::Sup(source()?)
        } else if has_ending(name, &["sub"]) {
            PictureForm::Sub(None, source()?)
        } else {
            return None;
        };
        let name = name.to_owned();
        Some(PictureFile { name, form })
    }

    /// `<stem>.idx` and `<stem>.sub` in `folder`.
    fn pair(folder: &rustix_fd::OwnedFd, stem: &str) -> Option<PictureFile> {
        let name = format!("{stem}.idx");
        let index = read_small(open_file(folder, &name).ok()?)?;
        let sub = open_file(folder, &format!("{stem}.sub")).ok()?;
        let form = PictureForm::Sub(Some(index), Source::file(sub).ok()?);
        Some(PictureFile { name, form })
    }

    /// The pair `name` (one of the two) belongs to, in the folder at `folder` below `areas`.
    pub fn pair_in(areas: &Path, folder: &[String], name: &str) -> Option<PictureFile> {
        let (stem, _) = name.rsplit_once('.')?;
        PictureFile::pair(&open_folder(areas, folder).ok()?, stem)
    }

    /// Those that may belong to the video `name` in `folder`.
    fn beside(folder: &rustix_fd::OwnedFd, name: &str) -> Vec<PictureFile> {
        let Some((stem, _)) = name.rsplit_once('.').filter(|(s, _)| !s.is_empty()) else {
            return Vec::new();
        };
        let alone = |ending: &str| {
            let name = format!("{stem}.{ending}");
            PictureFile::of(open_file(folder, &name).ok()?, &name)
        };
        let dvd = PictureFile::pair(folder, stem).or_else(|| alone("sub"));
        alone("sup").into_iter().chain(dvd).collect()
    }

    /// Its tracks, one for each language: a walk through the whole file (as far as `effort`
    /// lasts), so never on the window's thread.
    pub fn tracks(&self, effort: &Effort) -> Vec<SubTrack> {
        let found = match &self.form {
            PictureForm::Sup(file) => Vec::from_iter(pictures::sup_track(file, effort)),
            PictureForm::Sub(None, file) => Vec::from_iter(pictures::sub_track(file, effort)),
            PictureForm::Sub(Some(index), file) => pictures::idx_tracks(index, file, effort),
        };
        let own = |track: pictures::Track| SubTrack {
            language: Some(track.language.clone()).filter(|l| !l.is_empty()),
            file: Some(self.name.clone()),
            cues: Vec::new(),
            pictures: Some(Arc::new(track)),
        };
        found.into_iter().map(own).collect()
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
    /// Every subtitle track: the files beside the video, then the tracks inside it (the first
    /// one is [`Opened::cues`]).
    pub tracks: Vec<SubTrack>,
    /// The subtitle files of pictures beside a video, still to be looked through.
    pub pictures: Vec<PictureFile>,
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
                pictures: None,
            })
        })
        .collect()
}

/// The text of a file of at most [`subtitles::MAX_FILE`] bytes.
fn read_small(mut file: File) -> Option<String> {
    let bytes = ultar_pick::read_bounded(&mut file, subtitles::MAX_FILE);
    let bytes = bytes.ok().flatten()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn read_cues(folder: &rustix_fd::OwnedFd, sub_name: &str) -> Option<Vec<Cue>> {
    let text = read_small(open_file(folder, sub_name).ok()?)?;
    Some(subtitles::parse_named(sub_name, &text))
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

/// A track inside a film; `None`: it has no line.
fn sub_track(track: Subtitles) -> Option<SubTrack> {
    let (language, cues, pictures) = match track {
        Subtitles::Text(t) => (t.language, subtitles::of_track(&t.lines), None),
        Subtitles::Pictures(t) => (t.language.clone(), Vec::new(), Some(Arc::new(t))),
    };
    (!cues.is_empty() || pictures.is_some()).then_some(SubTrack {
        language: Some(language),
        file: None,
        cues,
        pictures,
    })
}

/// The subtitle tracks inside the Matroska or WebM file `source`: a walk through the whole file
/// (as far as `effort` lasts), so never on the window's thread.
pub fn inside(source: &Source, effort: &Effort) -> Vec<SubTrack> {
    let tracks = mkv::subtitle_tracks(source, effort);
    tracks.into_iter().filter_map(sub_track).collect()
}

/// Whether the subtitle tracks of a file of this name are looked for with [`inside`].
pub fn is_matroska_name(name: &str) -> bool {
    has_ending(name, &["mkv", "webm"])
}

/// What lies beside a file in its folder.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Around {
    /// The media files of the folder by name.
    pub siblings: Vec<String>,
    /// The subtitle files beside a video, and those of pictures.
    pub beside: Vec<SubTrack>,
    pub pictures: Vec<PictureFile>,
    /// The saved play lists of the folder.
    pub lists: Vec<String>,
}

fn around_in(folder: &rustix_fd::OwnedFd, name: &str) -> Around {
    let (beside, pictures) = match is_video_name(name) {
        true => (beside(folder, name), PictureFile::beside(folder, name)),
        false => Default::default(),
    };
    Around {
        siblings: names_in(folder, is_media_name, MAX_SIBLINGS),
        beside,
        pictures,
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
        let inside = ultar_playback::text::mp4_tracks(&source);
        tracks.extend(
            inside
                .into_iter()
                .map(Subtitles::Text)
                .filter_map(sub_track),
        );
    }
    Ok(Opened {
        source,
        siblings: around.siblings,
        cues: tracks.first().map(|t| t.cues.clone()).unwrap_or_default(),
        tracks,
        pictures: around.pictures,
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
