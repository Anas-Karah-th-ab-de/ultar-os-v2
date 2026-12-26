//! Files by their name, for the helper (`pdf.files`, its tool `find_files`): "read plain3.pdf
//! from the USB drive" names a file, not its address. Looks through Documents, Downloads,
//! Desktop, Home and every drive that is plugged in (`removable/<drive>`); only names are read,
//! no file is opened. A link is not followed, what is hidden stays out.

use crate::place::uri_of_entry;
use std::path::Path;
use std::time::{Duration, Instant};
use ultar_bus::messages::doc_actions::{Told, ERROR_ARGS};
use ultar_i18n::arabic::normalize_for_search;

/// The person's places on this device.
const AREAS: [&str; 4] = ["documents", "downloads", "desktop", "home"];
/// The area whose folders are the drives.
const DRIVES: &str = "removable";
/// Longest time one question looks (a slow drive must not hold it up).
pub const LOOK_FOR: Duration = Duration::from_secs(10);
/// Most folders in each other, and most entries looked at.
const MAX_DEPTH: usize = 12;
const MAX_ENTRIES: usize = 100_000;
/// Most files told.
const TOLD: usize = 20;

/// What is looked for: the name, and the words before it (folders, a drive).
struct Wanted {
    name: String,
    words: Vec<String>,
    folders: Vec<String>,
}

impl Wanted {
    fn new(asked: &str) -> Option<Self> {
        let asked = normalize_for_search(asked.trim());
        let (folders, name) = asked.rsplit_once('/').unwrap_or(("", asked.as_str()));
        let words = |text: &str| -> Vec<String> {
            let words = text.split(|c: char| c.is_whitespace() || c == '/');
            let words = words.filter(|w| w.chars().any(char::is_alphanumeric));
            words.map(str::to_owned).collect()
        };
        let wanted = Self {
            name: name.trim().to_owned(),
            words: words(name),
            folders: words(folders),
        };
        (!wanted.words.is_empty()).then_some(wanted)
    }

    /// How well the file at `entry` (`area/folder/name`) fits; smaller is better.
    fn fit(&self, entry: &str) -> Option<(usize, usize)> {
        let entry = normalize_for_search(entry);
        let (way, name) = entry.rsplit_once('/')?;
        let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
        let all = |text: &str| self.words.iter().all(|w| text.contains(w.as_str()));
        let near = match () {
            () if name == self.name => 0,
            () if stem == self.name => 1,
            () if name.contains(&self.name) => 2,
            () if all(name) => 3,
            // "rent 2024" is the file rent.pdf in the folder 2024
            () if self.words.iter().any(|w| name.contains(w.as_str())) && all(&entry) => 4,
            () => return None,
        };
        let elsewhere = self.folders.iter().filter(|f| !way.contains(f.as_str()));
        Some((near, elsewhere.count()))
    }
}

/// The names of the entries of `dir` that are folders or plain files.
fn entries(dir: &Path) -> Vec<(String, bool)> {
    let Ok(list) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let one = |entry: std::fs::DirEntry| {
        // (the kind of the entry itself: a link is neither a folder nor a file here)
        let kind = entry.file_type().ok()?;
        let name = entry.file_name().into_string().ok()?;
        let seen = !name.starts_with('.') && (kind.is_dir() || kind.is_file());
        seen.then_some((name, kind.is_dir()))
    };
    let mut list: Vec<_> = list.flatten().filter_map(one).collect();
    list.sort();
    list
}

/// A file that fits: how well, and where it is.
type Hit = ((usize, usize), String);

/// The files that fit below `areas`, best first; whether every folder was looked through.
fn walk(wanted: &Wanted, areas: &Path, until: Instant) -> (Vec<Hit>, bool) {
    let (mut hits, mut seen) = (Vec::new(), 0);
    let mut folders: Vec<(String, usize)> = AREAS
        .iter()
        .chain([&DRIVES])
        .rev()
        .map(|area| ((*area).to_owned(), 0))
        .collect();
    while let Some((folder, depth)) = folders.pop() {
        if seen >= MAX_ENTRIES || Instant::now() >= until {
            return (hits, false);
        }
        for (name, is_folder) in entries(&areas.join(&folder)) {
            seen += 1;
            let entry = format!("{folder}/{name}");
            if is_folder && depth < MAX_DEPTH {
                folders.push((entry, depth + 1));
            } else if let Some(fit) = wanted.fit(&entry).filter(|_| !is_folder) {
                hits.push((fit, entry));
            }
        }
    }
    hits.sort();
    (hits, true)
}

/// Where the files called `asked` are, one address on a line, the best fit first.
pub fn find(asked: &str, areas: &Path, look_for: Duration) -> Result<Told, u32> {
    let wanted = Wanted::new(asked).ok_or(ERROR_ARGS)?;
    let (mut hits, all) = walk(&wanted, areas, Instant::now() + look_for);
    let rest = if all {
        ""
    } else {
        "\n(not every folder was looked through: there are very many files, or a drive is slow)"
    };
    if hits.is_empty() {
        // (their folders have the kernel's names, `usb0-2048`: no word for the person)
        let drives = entries(&areas.join(DRIVES)).into_iter();
        let drives = match drives.filter(|(_, is_folder)| *is_folder).count() {
            0 => "no drive is plugged in".to_owned(),
            n => format!("and on the drives that are plugged in: {n} (storage names them)"),
        };
        let places = AREAS.join(", ");
        return Ok(Told::no(&format!(
            "no file is called like this; looked in {places}; {drives}{rest}"
        )));
    }
    // a file with exactly this name: the ones that only contain it are left out
    let best = hits.iter().map(|((near, _), _)| *near).min();
    if best <= Some(1) {
        hits.retain(|((near, _), _)| *near <= 1);
    }
    let more = hits.len().saturating_sub(TOLD);
    let addresses = hits.iter().take(TOLD).filter_map(|(_, e)| uri_of_entry(e));
    let mut text = addresses.collect::<Vec<_>>().join("\n");
    if more > 0 {
        text.push_str(&format!(
            "\n(and {more} more: name more of the file or its folder)"
        ));
    }
    text.push_str(rest);
    Ok(Told::done(&text))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct Places(PathBuf);

    impl Places {
        fn new(tag: &str, files: &[&str]) -> Self {
            let dir = format!("ultar-names-{tag}-{}", std::process::id());
            let dir = std::env::temp_dir().join(dir);
            let _ = std::fs::remove_dir_all(&dir);
            for file in files {
                let file = dir.join("areas").join(file);
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                std::fs::write(file, "").unwrap();
            }
            Self(dir)
        }

        fn areas(&self) -> PathBuf {
            self.0.join("areas")
        }

        fn ask(&self, name: &str) -> Told {
            find(name, &self.areas(), LOOK_FOR).unwrap()
        }

        fn found(&self, name: &str) -> Vec<String> {
            let told = self.ask(name);
            assert!(told.ok, "{name}: {}", told.text);
            told.text.lines().map(str::to_owned).collect()
        }
    }

    impl Drop for Places {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_file_is_found_by_its_name_on_a_drive_and_in_every_place() {
        let p = Places::new(
            "drive",
            &[
                "documents/plain3.pdf",
                "documents/old/plain33.pdf",
                "removable/MEIN STICK/dokumente/plain3.pdf",
                "home/Notes/rent.txt",
                "home/.hidden/plain3.pdf",
                "music/plain3.pdf",
            ],
        );
        let stick = "files://removable/MEIN%20STICK/dokumente/plain3.pdf";
        assert_eq!(
            p.found("plain3.pdf"),
            ["files://documents/plain3.pdf", stick]
        );
        assert_eq!(p.found("Plain3").len(), 2, "without its ending");
        // the folder before the name decides which one comes first
        assert_eq!(p.found("dokumente/plain3.pdf")[0], stick);
        assert_eq!(p.found("plain").len(), 3, "a part of the name");
        assert_eq!(p.found("notes rent"), ["files://home/Notes/rent.txt"]);
        let none = p.ask("tax.pdf");
        let looked = "on the drives that are plugged in: 1 (storage names them)";
        assert!(!none.ok && none.text.contains(looked), "{}", none.text);
        // a drive's folder has the kernel's name: the helper would only repeat it
        assert!(!none.text.contains("MEIN STICK"), "{}", none.text);
    }

    #[test]
    fn without_a_drive_the_answer_says_so_and_a_link_is_no_way_out() {
        let p = Places::new("none", &["documents/a.txt"]);
        let none = p.ask("plain3.pdf");
        assert!(!none.ok && none.text.contains("no drive is plugged in"));
        std::fs::write(p.0.join("secret.txt"), "").unwrap();
        std::os::unix::fs::symlink(&p.0, p.areas().join("documents/up")).unwrap();
        std::os::unix::fs::symlink(p.0.join("secret.txt"), p.areas().join("documents/s.txt"))
            .unwrap();
        assert!(!p.ask("secret.txt").ok && !p.ask("s.txt").ok);
        for bad in ["", "  ", "/", "..", "documents/"] {
            assert_eq!(find(bad, &p.areas(), LOOK_FOR), Err(ERROR_ARGS), "{bad}");
        }
    }

    #[test]
    fn many_files_and_a_short_time_are_said() {
        let names: Vec<String> = (0..30)
            .map(|n| format!("documents/r/{n:02}-rent.txt"))
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let p = Places::new("many", &names);
        let told = p.ask("rent").text;
        assert_eq!(told.lines().count(), TOLD + 1);
        assert!(told.ends_with("(and 10 more: name more of the file or its folder)"));
        let short = find("rent", &p.areas(), Duration::ZERO).unwrap();
        assert!(
            !short.ok && short.text.contains("not every folder"),
            "{}",
            short.text
        );
    }

    #[test]
    fn arabic_forms_of_a_name_are_one() {
        let p = Places::new("arabic", &["documents/عقد الإيجار.docx"]);
        assert_eq!(p.found("عقد الايجار").len(), 1);
    }
}
