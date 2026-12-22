//! The play list (board MediaMusic, OFFEN-PLAN 9.7d): the files of the folder or a saved list,
//! the order (also random), repeating the list or the one file, and saved lists as `.m3u8`
//! files in the person's Music (one name per line, relative to the list's folder; nothing
//! outside the list's own folder is named, so a list never reaches beyond its place).

use ultar_place::Place;

/// Most entries of a saved list.
pub const MAX_ENTRIES: usize = 5000;
/// Ending of a saved list.
pub const ENDING: &str = "m3u8";

/// Repeating, stepped by `media.repeat`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Repeat {
    /// The list plays once.
    #[default]
    Off,
    /// The list starts again after its last file.
    List,
    /// The file plays again.
    One,
}

impl Repeat {
    /// The next step of the button: off → list → file → off.
    pub fn next(self) -> Repeat {
        match self {
            Repeat::Off => Repeat::List,
            Repeat::List => Repeat::One,
            Repeat::One => Repeat::Off,
        }
    }
}

/// The list the player follows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlayList {
    /// The names in playing order (files of one folder).
    pub names: Vec<String>,
    /// Random order: the next file is drawn from those not played in this round.
    pub shuffle: bool,
    /// Repeating.
    pub repeat: Repeat,
    /// Names played in this round of random order.
    played: Vec<String>,
    /// The state of the small random number generator (xorshift).
    seed: u64,
}

impl PlayList {
    /// A list of `names` (random order off, no repeat).
    pub fn of(names: Vec<String>) -> PlayList {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0x9E37_79B9, |d| d.as_nanos() as u64)
            | 1;
        PlayList {
            names,
            seed,
            ..PlayList::default()
        }
    }

    /// The same list drawing its random order from `seed` (tests).
    pub fn seeded(mut self, seed: u64) -> PlayList {
        self.seed = seed | 1;
        self
    }

    fn random(&mut self) -> u64 {
        let mut x = self.seed;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.seed = x;
        x
    }

    /// The file after `current` (`ended`: it played to its end, so "repeat this file" plays it
    /// again; a press of "next" always moves on). `None`: the list is over.
    pub fn after(&mut self, current: &str, ended: bool) -> Option<String> {
        if ended && self.repeat == Repeat::One {
            return Some(current.to_owned());
        }
        if self.shuffle {
            if !self.played.iter().any(|n| n == current) {
                self.played.push(current.to_owned());
            }
            let mut rest: Vec<String> = self
                .names
                .iter()
                .filter(|n| !self.played.contains(n))
                .cloned()
                .collect();
            if rest.is_empty() {
                if self.repeat == Repeat::Off {
                    return None;
                }
                self.played = vec![current.to_owned()];
                rest = self
                    .names
                    .iter()
                    .filter(|n| *n != current)
                    .cloned()
                    .collect();
            }
            let at = self.random() as usize % rest.len().max(1);
            return rest.into_iter().nth(at);
        }
        let at = self.names.iter().position(|n| n == current)?;
        match self.names.get(at + 1) {
            Some(n) => Some(n.clone()),
            None if self.repeat != Repeat::Off => self.names.first().cloned(),
            None => None,
        }
    }

    /// The file before `current` in the list's order.
    pub fn before(&self, current: &str) -> Option<String> {
        let at = self.names.iter().position(|n| n == current)?;
        match at.checked_sub(1) {
            Some(i) => self.names.get(i).cloned(),
            None if self.repeat != Repeat::Off => self.names.last().cloned(),
            None => None,
        }
    }

    /// Moves `name` to the place of `before` (dragging an entry onto another one).
    pub fn move_to(&mut self, name: &str, before: &str) -> bool {
        let (Some(from), Some(to)) = (
            self.names.iter().position(|n| n == name),
            self.names.iter().position(|n| n == before),
        ) else {
            return false;
        };
        let moved = self.names.remove(from);
        self.names.insert(to, moved);
        from != to
    }

    /// The list as a saved file: one name per line.
    pub fn to_m3u(&self) -> String {
        let mut text = String::from("#EXTM3U\n");
        for n in &self.names {
            text.push_str(n);
            text.push('\n');
        }
        text
    }
}

/// The names of a saved list: plain names of media files (no folder part, nothing hidden).
pub fn from_m3u(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter(|l| !l.contains('/') && !l.contains('\\') && !l.starts_with('.'))
        .filter(|l| crate::files::is_media_name(l))
        .take(MAX_ENTRIES)
        .map(str::to_owned)
        .collect()
}

/// The file name for a list named `name` by the person (`None`: not usable – empty, a folder
/// part, hidden, or longer than 64 characters).
pub fn file_name(name: &str) -> Option<String> {
    let name = name.trim();
    let bad = name.is_empty()
        || name.chars().count() > 64
        || name.starts_with('.')
        || name.contains(['/', '\\', '\0']);
    (!bad).then(|| format!("{name}.{ENDING}"))
}

/// A free name for a new saved list in a folder that holds `taken` (`<base> N.m3u8`).
pub fn free_name(base: &str, taken: &[String]) -> String {
    (1..)
        .map(|n| format!("{base} {n}.{ENDING}"))
        .find(|n| !taken.contains(n))
        .unwrap_or_else(|| format!("{base}.{ENDING}"))
}

/// The place of a file of the list.
pub fn place_in(folder: &Place, name: &str) -> Place {
    Place {
        folder: folder.folder.clone(),
        name: name.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Vec<String> {
        ["a.mp3", "b.mp3", "c.mp3", "d.mp3"]
            .map(String::from)
            .to_vec()
    }

    #[test]
    fn in_order_repeat_and_the_end() {
        let mut l = PlayList::of(names());
        assert_eq!(l.after("b.mp3", true).as_deref(), Some("c.mp3"));
        assert_eq!(l.after("d.mp3", true), None);
        assert_eq!(l.before("a.mp3"), None);
        l.repeat = Repeat::List;
        assert_eq!(l.after("d.mp3", true).as_deref(), Some("a.mp3"));
        assert_eq!(l.before("a.mp3").as_deref(), Some("d.mp3"));
        l.repeat = Repeat::One;
        assert_eq!(l.after("b.mp3", true).as_deref(), Some("b.mp3"));
        assert_eq!(
            l.after("b.mp3", false).as_deref(),
            Some("c.mp3"),
            "next moves on"
        );
        assert_eq!(Repeat::Off.next().next().next(), Repeat::Off);
    }

    #[test]
    fn random_order_plays_each_file_once_per_round() {
        let mut l = PlayList::of(names()).seeded(42);
        l.shuffle = true;
        let mut seen = vec!["a.mp3".to_owned()];
        let mut at = "a.mp3".to_owned();
        while let Some(n) = l.after(&at, true) {
            assert!(!seen.contains(&n), "{n} twice in one round");
            seen.push(n.clone());
            at = n;
        }
        seen.sort();
        assert_eq!(seen, names());
        // with "repeat the list" a new round begins
        l.repeat = Repeat::List;
        assert!(l.after(&at, true).is_some());
    }

    #[test]
    fn saved_lists_name_only_files_of_their_folder() {
        let l = PlayList::of(names());
        assert_eq!(from_m3u(&l.to_m3u()), names());
        let hostile =
            "#EXTM3U\n../x.mp3\n/etc/passwd\nsub/y.mp3\n.hidden.mp3\nnotes.txt\n ok.ogg \n";
        assert_eq!(from_m3u(hostile), ["ok.ogg"]);
        let taken = vec!["List 1.m3u8".to_owned()];
        assert_eq!(free_name("List", &taken), "List 2.m3u8");
    }
}
