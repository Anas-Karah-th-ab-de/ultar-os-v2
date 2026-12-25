//! Where a file that was handed over open lies among the person's places the app has itself:
//! the picker gives the document and its name, no path. The app may open what lies in its own
//! areas anyway; knowing the place there lets the editor bring the tab back at the next start
//! and the media player go on with the other files of the folder. The file is recognised by its
//! identity (device and inode), never by its name alone. A file outside the app's areas is not
//! found.

use crate::Place;
use std::fs::File;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, TryRecvError};

/// Most entries looked at (a home folder with a source tree in it is not searched to its end).
const MOST: usize = 50_000;
/// Deepest folder looked into.
const DEEPEST: usize = 16;

/// Device and inode of the open `file`.
pub fn identity(file: &File) -> Option<(u64, u64)> {
    file.metadata().ok().map(|m| (m.dev(), m.ino()))
}

/// Device and inode of the file at `path`.
pub fn identity_at(path: &Path) -> Option<(u64, u64)> {
    std::fs::metadata(path).ok().map(|m| (m.dev(), m.ino()))
}

/// The search for one file, on a thread of its own.
#[derive(Default)]
pub struct Search {
    answer: Option<Receiver<PathBuf>>,
    place: Option<PathBuf>,
}

impl Search {
    /// Looks for the open `file`, called `name`, below `areas`.
    pub fn start(file: &File, name: &str, areas: &Path) -> Search {
        let Some(id) = identity(file) else {
            return Search::default();
        };
        let (tell, answer) = channel();
        let (name, areas) = (name.to_owned(), areas.to_path_buf());
        let work = move || {
            if let Some(path) = find(id, &name, &areas) {
                let _ = tell.send(path);
            }
        };
        let thread = std::thread::Builder::new().name("locate".into());
        let started = thread.spawn(work).is_ok();
        Search {
            answer: started.then_some(answer),
            place: None,
        }
    }

    /// The place, once it is known.
    pub fn place(&mut self) -> Option<&Path> {
        if let Some(path) = self.answer.as_ref().and_then(|a| a.try_recv().ok()) {
            self.place = Some(path);
            self.answer = None;
        }
        self.place.as_deref()
    }

    /// The search goes on.
    pub fn busy(&mut self) -> bool {
        self.place();
        let open = self.answer.as_ref().map(Receiver::try_recv);
        matches!(open, Some(Err(TryRecvError::Empty)))
    }
}

/// The names from the area down to the file at `path`; `None` when it does not lie in an area.
pub fn place_in(areas: &Path, path: &Path) -> Option<Place> {
    let below = path.strip_prefix(areas).ok()?;
    let mut names: Vec<String> = below
        .components()
        .map(|c| c.as_os_str().to_str().map(str::to_owned))
        .collect::<Option<_>>()?;
    let name = names.pop()?;
    (!names.is_empty()).then_some(Place {
        folder: names,
        name,
    })
}

/// The file with the identity `id` called `name` below `areas`; the folders nearest to the top
/// first, hidden ones not at all, and no link is followed.
pub fn find(id: (u64, u64), name: &str, areas: &Path) -> Option<PathBuf> {
    let mut folders = vec![areas.to_path_buf()];
    let mut seen = 0;
    for _ in 0..DEEPEST {
        let mut next = Vec::new();
        for folder in &folders {
            for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                seen += 1;
                if seen > MOST {
                    return None;
                }
                let of = entry.file_name();
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if kind.is_dir() && !of.as_encoded_bytes().starts_with(b".") {
                    next.push(entry.path());
                } else if kind.is_file() && of == name && identity_at(&entry.path()) == Some(id) {
                    return Some(entry.path());
                }
            }
        }
        folders = next;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_handed_over_file_is_found_by_what_it_is_and_only_in_the_areas() {
        let d = std::env::temp_dir().join(format!("ultar-place-locate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let areas = d.join("areas");
        std::fs::create_dir_all(areas.join("documents/deep/deeper")).unwrap();
        std::fs::create_dir_all(areas.join("home/.cache")).unwrap();
        // another file of the same name lies nearer to the top
        std::fs::write(areas.join("documents/a.txt"), "other").unwrap();
        let wanted = areas.join("documents/deep/deeper/a.txt");
        std::fs::write(&wanted, "this").unwrap();
        let file = File::open(&wanted).unwrap();
        let id = identity(&file).unwrap();
        assert_eq!(find(id, "a.txt", &areas), Some(wanted.clone()));
        let mut search = Search::start(&file, "a.txt", &areas);
        let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while search.place().is_none() && std::time::Instant::now() < end {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(search.place(), Some(wanted.as_path()));
        assert!(!search.busy());
        let place = place_in(&areas, &wanted).unwrap();
        assert_eq!(place.folder, ["documents", "deep", "deeper"]);
        assert_eq!(place.name, "a.txt");
        assert_eq!(place_in(&areas, &areas.join("a.txt")), None, "in no area");
        assert_eq!(place_in(&areas, &d.join("b.txt")), None);
        // outside the areas, or behind a link into them: not found
        let outside = d.join("b.txt");
        std::fs::write(&outside, "x").unwrap();
        std::os::unix::fs::symlink(&d, areas.join("home/link")).unwrap();
        let id = identity(&File::open(&outside).unwrap()).unwrap();
        assert_eq!(find(id, "b.txt", &areas), None);
        let _ = std::fs::remove_dir_all(&d);
    }
}
