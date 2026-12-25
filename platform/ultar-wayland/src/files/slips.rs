//! Questions of Windows programs. Wine knows no portal; its file dialog in the Linux area
//! (`tools/foreign/wine/pick/comdlg32.c`) writes the question as a small file into the folder `ask` of
//! the copies and reads the answer from another one beside it:
//!
//! * `<name>.ask`: `open`, `several` or `save`, then a suggested name, a line each;
//! * `<name>.done`: `chosen` and a line for every file, its place below the copies – or `cancelled`,
//!   or `refused`;
//! * `<name>.gone`: the program ended its question.
//!
//! The rights are those of the portal: the same questions go to the launcher, and a file comes only
//! from the person's choice.

use super::portal::suggestion;
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use ultar_bus::cellfiles::Ask;
use ultar_bus::messages::filepick::Purpose;

/// Folder of the questions, below the copies.
pub const FOLDER: &str = "ask";
/// The numbers of these questions; the portal's count up from 1.
pub const MARK: u32 = 1 << 30;
/// Longest question.
const MAX_QUESTION: u64 = 4096;
/// Most questions at once.
const MAX_OPEN: usize = 16;

struct Slip {
    /// Its file without the ending.
    stem: PathBuf,
    /// A file to save into.
    new: bool,
    /// More than one file may come.
    several: bool,
    /// The files that came, as the program is told.
    files: Vec<String>,
}

/// The open questions of a cell's Windows programs.
pub struct Slips {
    folder: PathBuf,
    open: BTreeMap<u32, Slip>,
    last: u32,
}

/// What a question asks for; `None`: not one.
fn read(path: &Path) -> Option<(Purpose, String)> {
    let mut text = String::new();
    let file = std::fs::File::open(path).ok()?;
    file.take(MAX_QUESTION).read_to_string(&mut text).ok()?;
    let mut lines = text.lines();
    let purpose = match lines.next()? {
        "open" => Purpose::Edit,
        "several" => Purpose::Several,
        "save" => Purpose::Save,
        _ => return None,
    };
    let name = match purpose {
        Purpose::Save => suggestion(lines.next().unwrap_or("")),
        _ => String::new(),
    };
    Some((purpose, name))
}

/// Writes an answer whole or not at all.
fn answer(stem: &Path, text: &str) {
    let half = stem.with_extension("half");
    let written = std::fs::write(&half, text);
    let _ = written.and_then(|()| std::fs::rename(&half, stem.with_extension("done")));
}

impl Slips {
    /// The questions below `copies` (the folder of the copies).
    pub fn new(copies: &Path) -> std::io::Result<Self> {
        let folder = copies.join(FOLDER);
        std::fs::create_dir(&folder)?;
        Ok(Self {
            folder,
            open: BTreeMap::new(),
            last: 0,
        })
    }

    /// The new questions for the launcher.
    pub fn look(&mut self) -> Vec<Ask> {
        let mut asks = Vec::new();
        for entry in std::fs::read_dir(&self.folder).into_iter().flatten() {
            let Ok(path) = entry.map(|e| e.path()) else {
                continue;
            };
            let (gone, stem) = match path.extension().and_then(|e| e.to_str()) {
                Some("ask") => (false, path.with_extension("")),
                Some("gone") => (true, path.with_extension("")),
                _ => continue,
            };
            let question = read(&path);
            // one that cannot be taken away would be asked for ever
            if std::fs::remove_file(&path).is_err() {
                continue;
            }
            if gone {
                self.open.retain(|_, slip| slip.stem != stem);
                let _ = std::fs::remove_file(stem.with_extension("done"));
                continue;
            }
            match question.filter(|_| self.open.len() < MAX_OPEN) {
                Some((purpose, name)) => asks.push(self.asked(stem, purpose, name)),
                None => answer(&stem, "refused\n"),
            }
        }
        asks
    }

    fn asked(&mut self, stem: PathBuf, purpose: Purpose, name: String) -> Ask {
        self.last = self.last.wrapping_add(1) % MARK;
        let id = self.last | MARK;
        let slip = Slip {
            stem,
            new: purpose == Purpose::Save,
            several: purpose == Purpose::Several,
            files: Vec::new(),
        };
        self.open.insert(id, slip);
        Ask::Pick { id, purpose, name }
    }

    /// Whether the program still waits for the question `id`, and whether for a file to save into.
    pub fn waits(&self, id: u32) -> Option<bool> {
        self.open.get(&id).map(|slip| slip.new)
    }

    /// The program finds a file the person chose at `path` (`None`: it could not be copied).
    pub fn file(&mut self, id: u32, path: Option<&Path>) {
        let copies = self.folder.parent().unwrap_or(&self.folder);
        let place = path.and_then(|p| p.strip_prefix(copies).ok()?.to_str());
        let Some(slip) = self.open.get_mut(&id) else {
            return;
        };
        slip.files.extend(place.map(str::to_owned));
        if !slip.several {
            // a copy that could not be made is no wish of the person: Wine's own dialog comes
            self.over(id, path.is_none());
        }
    }

    /// No (more) file comes (`refused`: the question was not even asked).
    pub fn over(&mut self, id: u32, refused: bool) {
        let Some(slip) = self.open.remove(&id) else {
            return;
        };
        let text = match (slip.files.as_slice(), refused) {
            ([], true) => "refused\n".to_owned(),
            ([], false) => "cancelled\n".to_owned(),
            (files, _) => format!("chosen\n{}\n", files.join("\n")),
        };
        answer(&slip.stem, &text);
    }

    /// The launcher is gone: every open question ends.
    pub fn end_all(&mut self) {
        for id in self.open.keys().copied().collect::<Vec<_>>() {
            self.over(id, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slips(tag: &str) -> (PathBuf, Slips) {
        let copies = std::env::temp_dir().join(format!("uwl-slips-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&copies);
        std::fs::create_dir_all(&copies).unwrap();
        let slips = Slips::new(&copies).unwrap();
        (copies, slips)
    }

    #[test]
    fn a_question_is_taken_once_and_answered_beside_it() {
        let (copies, mut slips) = slips("once");
        let ask = copies.join(FOLDER);
        std::fs::write(ask.join("7-1.new"), "open\n").unwrap();
        assert!(slips.look().is_empty(), "not whole yet");
        std::fs::rename(ask.join("7-1.new"), ask.join("7-1.ask")).unwrap();
        let (id, purpose, name) = (MARK | 1, Purpose::Edit, String::new());
        assert_eq!(slips.look(), [Ask::Pick { id, purpose, name }]);
        assert!(slips.look().is_empty());
        assert_eq!(slips.waits(id), Some(false));
        slips.file(id, Some(&copies.join("3/a b.txt")));
        let done = std::fs::read_to_string(ask.join("7-1.done")).unwrap();
        assert_eq!(done, "chosen\n3/a b.txt\n");
        assert_eq!(slips.waits(id), None);
        let _ = std::fs::remove_dir_all(copies);
    }

    #[test]
    fn several_files_a_new_name_and_nothing_at_all() {
        let (copies, mut slips) = slips("several");
        let ask = copies.join(FOLDER);
        let done = |n: &str| std::fs::read_to_string(ask.join(format!("{n}.done"))).ok();
        std::fs::write(ask.join("1.ask"), "several\n\n").unwrap();
        let id = slips.look()[0].id();
        slips.file(id, Some(&copies.join("1/a.txt")));
        slips.file(id, None);
        slips.file(id, Some(&copies.join("2/b.txt")));
        assert_eq!(done("1"), None, "more may come");
        slips.over(id, false);
        assert_eq!(done("1").unwrap(), "chosen\n1/a.txt\n2/b.txt\n");
        std::fs::write(ask.join("2.ask"), "save\n../Neu.txt\n").unwrap();
        let asks = slips.look();
        let Ask::Pick { id, purpose, name } = &asks[0] else {
            panic!("{asks:?}");
        };
        assert_eq!((*purpose, name.as_str()), (Purpose::Save, "_Neu.txt"));
        assert_eq!(slips.waits(*id), Some(true));
        slips.over(*id, false);
        assert_eq!(done("2").unwrap(), "cancelled\n");
        // no question, one the program gave up, one that is open when the launcher goes
        std::fs::write(ask.join("3.ask"), "install a.exe\n").unwrap();
        assert!(slips.look().is_empty());
        assert_eq!(done("3").unwrap(), "refused\n");
        std::fs::write(ask.join("4.ask"), "open\n").unwrap();
        let id = slips.look()[0].id();
        std::fs::write(ask.join("4.gone"), "").unwrap();
        assert!(slips.look().is_empty() && slips.waits(id).is_none());
        std::fs::write(ask.join("5.ask"), "open\n").unwrap();
        assert_eq!(slips.look().len(), 1);
        slips.end_all();
        assert_eq!(done("5").unwrap(), "refused\n");
        let _ = std::fs::remove_dir_all(copies);
    }
}
