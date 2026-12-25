//! Parts of the window's state of the boards MediaVideo and MediaMusic: the play list, the
//! system's picker for a subtitle file, the volume and full screen.

use crate::app_pictures::Painting;
use crate::files::{PictureFile, SubTrack};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::Duration;
use ultar_place::Place;
use ultar_playback::source::Source;

/// What a file did that has played to its end: a line for the log, without its name (whether
/// the sound server took the sound is seen nowhere else).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Played {
    /// The time played.
    pub time: Duration,
    /// The pictures shown.
    pub pictures: u64,
    /// The sound the sound server took (none: nobody heard it).
    pub heard: Duration,
}

impl std::fmt::Display for Played {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (time, heard) = (self.time.as_secs_f32(), self.heard.as_secs_f32());
        write!(f, "played to its end: {time:.1} s, ")?;
        write!(f, "{} pictures, {heard:.1} s of sound taken", self.pictures)
    }
}

/// The play list the window follows (board MediaMusic).
#[derive(Default)]
pub(crate) struct Listing {
    /// The list.
    pub(crate) list: crate::playlist::PlayList,
    /// The saved lists of the folder.
    pub(crate) saved: Vec<String>,
    /// The saved list followed (`None`: the folder).
    pub(crate) chosen: Option<String>,
    /// The folder the saved list lies in: its entries are read from there, also while a file
    /// of a folder below it plays.
    pub(crate) base: Vec<String>,
    /// The list is shown beside the player.
    pub(crate) shown: bool,
    /// The entry that played when the list was shown last: another one is scrolled into view.
    pub(crate) marked: Option<String>,
    /// The name of the list to save, while it is asked for.
    pub(crate) naming: Option<String>,
}

impl Listing {
    /// The entry of the list `place` is: its name, for a saved list with the folders below
    /// the list's own (`None`: it lies elsewhere).
    pub(crate) fn entry(&self, place: &Place) -> Option<String> {
        let below = match &self.chosen {
            Some(_) => place.folder.strip_prefix(self.base.as_slice())?,
            None => &[],
        };
        let mut parts = below.to_vec();
        parts.push(place.name.clone());
        Some(parts.join("/"))
    }

    /// The place of the entry `name` while `now` plays.
    pub(crate) fn place(&self, now: &Place, name: &str) -> Place {
        let folder = match &self.chosen {
            Some(_) => &self.base,
            None => &now.folder,
        };
        crate::playlist::place_in(folder, name)
    }
}

/// The subtitles of the video.
#[derive(Default)]
pub(crate) struct Subs {
    /// The lines of the track shown.
    pub(crate) cues: Vec<crate::subtitles::Cue>,
    /// What can be chosen in the subtitle menu, and what is shown (`None`: off).
    pub(crate) tracks: Vec<SubTrack>,
    pub(crate) track: Option<usize>,
    /// The track shown when its lines are pictures.
    pub(crate) painting: Option<Painting>,
    /// The searches for tracks inside a Matroska file and in files of pictures, while they run.
    pub(crate) searches: Vec<Inside>,
    /// No track is shown by itself (`accessibility.captions` off); the menu still has them.
    pub(crate) hidden: bool,
}

impl Subs {
    /// The track shown by itself when a video has `count` of them.
    pub(crate) fn by_itself(&self, count: usize) -> Option<usize> {
        (count > 0 && !self.hidden).then_some(0)
    }
}

/// The walk through a film and the files of pictures beside it for their subtitle tracks, off the
/// window's thread.
pub(crate) struct Inside {
    found: Receiver<Vec<SubTrack>>,
    stop: Arc<AtomicBool>,
    /// The person chose the file: its first track is shown, and it is said when it has none.
    pub(crate) wanted: bool,
}

impl Inside {
    /// Looks for the tracks in `files`, then for those of the Matroska file `film`.
    pub(crate) fn look(files: Vec<PictureFile>, film: Option<Source>) -> Option<Inside> {
        let (tx, found) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        if files.is_empty() && film.is_none() {
            return None;
        }
        let walk = move || {
            let mut tracks = Vec::new();
            for file in &files {
                tracks.extend(file.tracks(&stopped));
            }
            if let Some(film) = film {
                tracks.extend(crate::files::inside(&film, &stopped));
            }
            let _ = tx.send(tracks);
        };
        let name = "media-subtitles".to_owned();
        let started = std::thread::Builder::new().name(name).spawn(walk);
        started.ok().map(|_| Inside {
            found,
            stop,
            wanted: false,
        })
    }

    /// The same search, for a file the person chose.
    pub(crate) fn chosen(mut self) -> Inside {
        self.wanted = true;
        self
    }

    /// The tracks once they are there; `Err`: the walk is over without an answer.
    pub(crate) fn take(&self) -> Result<Vec<SubTrack>, TryRecvError> {
        self.found.try_recv()
    }
}

impl Drop for Inside {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// What the picker was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Wanted {
    /// A subtitle file for the video that plays.
    #[default]
    Subtitles,
    /// A file to play.
    File,
}

/// The system's picker (`None`: no bus), what it was asked for, whether the last subtitle file
/// could not be taken, and the search for the folder of a file it handed over.
#[derive(Default)]
pub(crate) struct Asking {
    pub(crate) picker: Option<ultar_pick::Picker>,
    pub(crate) wanted: Wanted,
    pub(crate) failed: bool,
    pub(crate) search: Option<ultar_place::locate::Search>,
}

/// The volume of this app 0.0–1.0, whether it is muted (kept from file to file), and full
/// screen asked for (the binary passes it on to the compositor).
pub(crate) struct Sound {
    pub(crate) volume: f32,
    pub(crate) muted: bool,
    pub(crate) fullscreen: bool,
}
