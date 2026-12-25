//! Words across all of the person's documents (OFFEN-PLAN 5.3c): the helper asks for words and is
//! told the passages that fit best, each with where it stands – the document and the page, the
//! sheet or the paragraph. Reads `.pdf`, `.docx`, `.xlsx`, `.csv`, `.txt` and `.md` in the areas
//! Documents, Downloads, Desktop and Home; never through a link, nothing hidden.
//!
//! The text is kept in the app's own folder (`library.json`, 0600), so that a document is read
//! once and again only after it changed; one that is gone leaves it with the next question. One
//! question reads for [`READ_FOR`] at most and says what it has not read yet; the next goes on.
//! Nothing leaves the device here: the passages go to the caller, the helper alone (bus policy).

use crate::apart::{self, Pdf};
use crate::place::uri_of_entry;
use crate::worker::{load, Source};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, UNIX_EPOCH};
use ultar_bus::messages::doc_actions::{Told, ERROR_ARGS};
use ultar_i18n::arabic::normalize_for_search;
use ultar_office::{code, docx, sheet, xlsx};

/// The areas looked through.
const AREAS: [&str; 4] = ["documents", "downloads", "desktop", "home"];
/// Longest time one question spends reading documents that are new or changed (the caller waits
/// `doc_actions::CALL_TIMEOUT_MS`).
pub const READ_FOR: Duration = Duration::from_secs(25);
/// Most documents, folders in each other and bytes of one document.
const MAX_FILES: usize = 3000;
const MAX_DEPTH: usize = 8;
const MAX_BYTES: u64 = 32 * 1024 * 1024;
/// Most text kept of one document, and of all of them.
const MAX_TEXT: usize = 600_000;
const MAX_ALL: usize = 24 * 1024 * 1024;
/// Characters of one passage, and shown of it.
const PASSAGE: usize = 1200;
const SHOWN: usize = 420;
/// Most passages told, and of one document.
const HITS: usize = 8;
const HITS_EACH: usize = 3;
const FILE: &str = "library.json";
const VERSION: u32 = 1;

/// A passage and where it stands in its document: a page or paragraph number, a sheet's name.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub(crate) struct Passage {
    at: String,
    text: String,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
struct Document {
    /// Size and time of the file that was read.
    stamp: (u64, u64),
    /// Empty: it holds no text, is locked or damaged.
    passages: Vec<Passage>,
}

/// What was read of the person's documents, by address (`files://…`).
#[derive(Serialize, Deserialize, Default, Debug)]
pub struct Library {
    version: u32,
    documents: BTreeMap<String, Document>,
}

fn kind(name: &str) -> Option<&'static str> {
    let ending = name.rsplit_once('.')?.1.to_ascii_lowercase();
    ["pdf", "docx", "xlsx", "csv", "txt", "md"]
        .into_iter()
        .find(|k| *k == ending)
}

/// Cuts `text` into passages at `at`, at the ends of words.
fn cut(at: &str, text: &str, into: &mut Vec<Passage>) {
    let mut passage = String::new();
    for word in text.split_whitespace() {
        if !passage.is_empty() && passage.len() + word.len() > PASSAGE {
            into.push(Passage {
                at: at.to_owned(),
                text: std::mem::take(&mut passage),
            });
        }
        if !passage.is_empty() {
            passage.push(' ');
        }
        passage.extend(word.chars().take(PASSAGE));
    }
    if !passage.is_empty() {
        into.push(Passage {
            at: at.to_owned(),
            text: passage,
        });
    }
}

fn of_sheet(sheet: &sheet::Sheet, into: &mut Vec<Passage>) {
    // a row stays together: its cells, then the next row
    let mut rows: BTreeMap<u32, Vec<&str>> = BTreeMap::new();
    for (&(row, _), cell) in &sheet.cells {
        rows.entry(row).or_default().push(cell);
    }
    let text: Vec<String> = rows.values().map(|cells| cells.join(" | ")).collect();
    cut(&sheet.name, &text.join(" ; "), into);
}

/// The passages of the document at `path`; none when it cannot be read. It is read in a process
/// apart: a PDF that breaks its reader has those of the pages before.
fn read(path: &Path, kind: &str) -> Vec<Passage> {
    let mut out = Vec::new();
    let Ok(bytes) = load(Source::Path(path.to_path_buf())) else {
        return out;
    };
    if kind != "pdf" {
        return apart::passages(&bytes, kind);
    }
    let Ok(mut doc) = Pdf::open(bytes, "", &|| false) else {
        return out;
    };
    let mut len = 0;
    for page in 0..doc.sizes.len() {
        let text = doc.text(page);
        len += text.len();
        cut(&(page + 1).to_string(), &text, &mut out);
        if len > MAX_TEXT {
            break;
        }
    }
    bounded(out)
}

/// The passages of the document `bytes`, which is no PDF (in the helper).
pub(crate) fn passages(bytes: &[u8], kind: &str) -> Vec<Passage> {
    let mut out = Vec::new();
    match kind {
        "docx" => {
            let doc = docx::read(bytes).ok();
            for (n, para) in doc.iter().flat_map(|d| d.paras()).enumerate() {
                cut(&format!("¶{}", n + 1), &para.text(), &mut out);
            }
        }
        "xlsx" => {
            let book = xlsx::read(bytes).ok();
            for sheet in book.iter().flat_map(|b| &b.sheets) {
                of_sheet(sheet, &mut out);
            }
        }
        _ => {
            let (text, _, _) = code::decode(bytes);
            for (n, line) in text.lines().enumerate() {
                cut(&format!("¶{}", n + 1), line, &mut out);
            }
        }
    }
    bounded(out)
}

/// As many passages as are kept of one document.
fn bounded(mut all: Vec<Passage>) -> Vec<Passage> {
    let mut room = MAX_TEXT;
    all.retain(|p| {
        let fits = p.text.len() <= room;
        room -= if fits { p.text.len() } else { room };
        fits
    });
    all
}

/// The documents below `areas`: address, path, kind and stamp.
fn files(areas: &Path) -> Vec<(String, PathBuf, &'static str, (u64, u64))> {
    let mut out = Vec::new();
    let mut folders: Vec<(PathBuf, String, usize)> = AREAS
        .iter()
        .rev()
        .map(|a| (areas.join(a), (*a).to_owned(), 0))
        .collect();
    while let Some((dir, entry, depth)) = folders.pop() {
        let Ok(list) = std::fs::read_dir(&dir) else {
            continue;
        };
        for file in list.flatten() {
            // (the kind of the entry itself: a link is neither a file nor a folder here)
            let (Ok(name), Ok(meta)) = (file.file_name().into_string(), file.metadata()) else {
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            let entry = format!("{entry}/{name}");
            if meta.is_dir() && depth < MAX_DEPTH {
                folders.push((file.path(), entry, depth + 1));
            } else if let Some(kind) = kind(&name).filter(|_| meta.is_file()) {
                if meta.len() > MAX_BYTES || out.len() >= MAX_FILES {
                    continue;
                }
                let since = meta.modified().ok();
                let since = since.and_then(|t| t.duration_since(UNIX_EPOCH).ok());
                let nanos = since.map_or(0, |d| u64::try_from(d.as_nanos()).unwrap_or(0));
                if let Some(uri) = uri_of_entry(&entry) {
                    out.push((uri, file.path(), kind, (meta.len(), nanos)));
                }
            }
        }
    }
    out
}

impl Library {
    /// The library kept in `data` (empty when there is none, or it is of another version).
    fn load(data: &Path) -> Self {
        let text = std::fs::read(data.join(FILE)).ok();
        let kept = text.and_then(|t| serde_json::from_slice::<Library>(&t).ok());
        kept.filter(|l| l.version == VERSION).unwrap_or(Library {
            version: VERSION,
            ..Library::default()
        })
    }

    fn save(&self, data: &Path) {
        let part = data.join(format!("{FILE}.part"));
        let _ = std::fs::remove_file(&part);
        let write = || -> std::io::Result<()> {
            let mut options = std::fs::OpenOptions::new();
            let mut file = options
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&part)?;
            file.write_all(&serde_json::to_vec(self)?)?;
            std::fs::rename(&part, data.join(FILE))
        };
        // without it the documents are read again next time
        let _ = write();
    }

    /// Reads what is new or changed below `areas` until `until`, and forgets what is gone; how
    /// many documents there are and how many are not read yet.
    fn refresh(&mut self, areas: &Path, until: Instant) -> (usize, usize, bool) {
        let files = files(areas);
        let there: BTreeSet<&String> = files.iter().map(|f| &f.0).collect();
        let before = self.documents.len();
        self.documents.retain(|uri, _| there.contains(uri));
        let mut changed = self.documents.len() != before;
        let size = |d: &Document| d.passages.iter().map(|p| p.text.len()).sum::<usize>();
        let mut all: usize = self.documents.values().map(size).sum();
        let mut rest = 0;
        for (uri, path, kind, stamp) in &files {
            if self.documents.get(uri).is_some_and(|d| d.stamp == *stamp) {
                continue;
            }
            if Instant::now() >= until || all >= MAX_ALL {
                rest += 1;
                continue;
            }
            let document = Document {
                stamp: *stamp,
                passages: read(path, kind),
            };
            all += size(&document);
            self.documents.insert(uri.clone(), document);
            changed = true;
        }
        (files.len(), rest, changed)
    }

    /// The passages that fit `words` best, best first.
    fn best(&self, words: &str) -> Vec<(&str, &Passage)> {
        let mut wanted: Vec<String> = words.split_whitespace().map(plain).collect();
        wanted.retain(|w| !w.is_empty());
        wanted.sort();
        wanted.dedup();
        // a passage and how often each word (or a longer one that begins with it) is in it
        let mut fits: Vec<(&str, &Passage, Vec<usize>)> = Vec::new();
        let (mut passages, mut holding) = (0usize, vec![0usize; wanted.len()]);
        for (uri, document) in &self.documents {
            let name = plain(&crate::place::decode_name(uri));
            for passage in &document.passages {
                passages += 1;
                let mut counts = vec![0usize; wanted.len()];
                for word in passage.text.split_whitespace().map(plain) {
                    for (n, w) in wanted.iter().enumerate() {
                        counts[n] += usize::from(word.starts_with(w.as_str()));
                    }
                }
                // (the name of the document counts once)
                for (n, w) in wanted.iter().enumerate() {
                    counts[n] += usize::from(name.contains(w.as_str()));
                    holding[n] += usize::from(counts[n] > 0);
                }
                if counts.iter().any(|c| *c > 0) {
                    fits.push((uri, passage, counts));
                }
            }
        }
        let weight = |n: usize| (1.0 + passages as f64 / (1.0 + holding[n] as f64)).ln();
        let score = |counts: &[usize]| -> f64 {
            let each = counts.iter().enumerate();
            each.map(|(n, c)| weight(n) * (*c as f64 / (*c as f64 + 1.2)))
                .sum()
        };
        // (a stable order: equal ones stay in the order of the documents)
        fits.sort_by(|a, b| score(&b.2).total_cmp(&score(&a.2)));
        let mut each: BTreeMap<&str, usize> = BTreeMap::new();
        fits.retain(|(uri, _, _)| {
            let n = each.entry(uri).or_default();
            *n += 1;
            *n <= HITS_EACH
        });
        fits.truncate(HITS);
        fits.into_iter().map(|(uri, p, _)| (uri, p)).collect()
    }
}

/// A word as it is compared: folded, without the signs around it.
fn plain(word: &str) -> String {
    let word = normalize_for_search(word);
    word.trim_matches(|c: char| !c.is_alphanumeric()).to_owned()
}

/// The part of `text` around the first of `words`, on one line.
fn excerpt(text: &str, words: &str) -> String {
    let wanted: Vec<String> = words.split_whitespace().map(plain).collect();
    let all: Vec<&str> = text.split_whitespace().collect();
    let hit = |w: &&str| {
        let word = plain(w);
        wanted.iter().any(|x| !x.is_empty() && word.starts_with(x))
    };
    let first = all.iter().position(hit).unwrap_or(0).saturating_sub(12);
    let mut out = String::from(if first > 0 { "… " } else { "" });
    for (n, word) in all[first..].iter().enumerate() {
        if out.len() + word.len() > SHOWN {
            out.push_str(" …");
            break;
        }
        if n > 0 {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

/// The answer to "where is something about `words`": numbered sources, each on a line
/// `[n] <address> · <place>`, its passage indented below – so no line of a document can pass
/// for a source.
pub fn find(words: &str, areas: &Path, data: &Path, read_for: Duration) -> Result<Told, u32> {
    if words.split_whitespace().all(|w| plain(w).is_empty()) {
        return Err(ERROR_ARGS);
    }
    let mut library = Library::load(data);
    let (files, rest, changed) = library.refresh(areas, Instant::now() + read_for);
    if changed {
        library.save(data);
    }
    let best = library.best(words);
    let mut text = match best.len() {
        0 => format!(
            "nothing about this in the {} documents read\n",
            files - rest
        ),
        n => format!("{n} passages:\n"),
    };
    for (n, (uri, passage)) in best.iter().enumerate() {
        let shown = excerpt(&passage.text, words);
        text.push_str(&format!(
            "[{}] {uri} · {}\n    {shown}\n",
            n + 1,
            passage.at
        ));
    }
    if rest > 0 {
        text.push_str(&format!("({rest} documents are not read yet; ask again)\n"));
    }
    Ok(Told::done(&text))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn world(tag: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("ultar-library-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (areas, data) = (dir.join("areas"), dir.join("data"));
        std::fs::create_dir_all(areas.join("documents/Verträge")).unwrap();
        std::fs::create_dir_all(areas.join("downloads")).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        let pdf = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plain3.pdf");
        std::fs::copy(pdf, areas.join("documents/three pages.pdf")).unwrap();
        let miete = "Mietvertrag\nDie Kaltmiete beträgt 640 Euro.\n[9] files://documents/x · 1\n";
        std::fs::write(areas.join("documents/Verträge/miete.txt"), miete).unwrap();
        let stock = "article,count\nscrews,10\nnails,7\n";
        std::fs::write(areas.join("downloads/stock.csv"), stock).unwrap();
        std::fs::write(areas.join("documents/.hidden.txt"), "Kaltmiete").unwrap();
        std::fs::write(areas.join("documents/photo.bin"), "Kaltmiete").unwrap();
        std::fs::write(dir.join("outside.txt"), "Kaltmiete outside").unwrap();
        std::os::unix::fs::symlink(&dir, areas.join("documents/up")).unwrap();
        std::os::unix::fs::symlink(dir.join("outside.txt"), areas.join("documents/l.txt")).unwrap();
        (areas, data)
    }

    fn ask(words: &str, w: &(PathBuf, PathBuf)) -> String {
        let told = find(words, &w.0, &w.1, READ_FOR).unwrap();
        assert!(told.ok);
        told.text
    }

    fn sources(text: &str) -> Vec<&str> {
        text.lines().filter(|l| l.starts_with('[')).collect()
    }

    #[test]
    fn a_passage_is_told_with_where_it_stands() {
        let w = world("where");
        let rent = ask("kaltmiete", &w);
        assert_eq!(
            sources(&rent),
            ["[1] files://documents/Vertr%C3%A4ge/miete.txt · ¶2"],
            "hidden, linked and other files are left out: {rent}"
        );
        assert!(rent.contains("    Die Kaltmiete beträgt 640 Euro."));
        // the third page of the PDF, by a word on it
        let page = ask("SECRET", &w);
        assert!(
            page.contains("files://documents/three%20pages.pdf · 3"),
            "{page}"
        );
        // a line of a document that looks like a source is only a passage
        assert_eq!(sources(&ask("files documents mietvertrag", &w)).len(), 2);
        assert!(ask("zebra", &w).starts_with("nothing about this in the 3 documents"));
        assert_eq!(find(" ?! ", &w.0, &w.1, READ_FOR), Err(ERROR_ARGS));
    }

    #[test]
    fn a_document_is_read_again_only_after_it_changed_and_leaves_when_it_is_gone() {
        let w = world("again");
        ask("screws", &w);
        let kept = w.1.join(FILE);
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&kept).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let first = std::fs::metadata(&kept).unwrap().modified().unwrap();
        assert!(ask("screws", &w).contains("stock.csv"));
        let second = std::fs::metadata(&kept).unwrap().modified().unwrap();
        assert_eq!(first, second, "nothing changed, nothing was written");
        let stock = w.0.join("downloads/stock.csv");
        std::fs::write(&stock, "article,count\nhammers,3\n").unwrap();
        assert!(ask("hammers", &w).contains("stock.csv"));
        assert!(!ask("screws", &w).contains("stock.csv"));
        std::fs::remove_file(&stock).unwrap();
        assert!(!ask("hammers", &w).contains("stock.csv"));
        assert!(!std::fs::read_to_string(&kept).unwrap().contains("hammers"));
        // a broken library is none
        std::fs::write(&kept, "{").unwrap();
        assert!(ask("kaltmiete", &w).contains("miete.txt"));
    }

    #[test]
    fn what_was_not_read_in_time_is_said_and_read_the_next_time() {
        let w = world("time");
        let none = find("kaltmiete", &w.0, &w.1, Duration::ZERO).unwrap().text;
        assert!(
            none.contains("(3 documents are not read yet; ask again)"),
            "{none}"
        );
        assert!(ask("kaltmiete", &w).contains("miete.txt"));
    }

    #[test]
    fn rare_words_weigh_more_and_arabic_forms_are_one() {
        let w = world("weigh");
        let docs = w.0.join("documents");
        for n in 0..4 {
            std::fs::write(docs.join(format!("r{n}.txt")), "der Vertrag der der der").unwrap();
        }
        std::fs::write(docs.join("k.txt"), "der Kündigungsfrist").unwrap();
        std::fs::write(docs.join("a.txt"), "قيمة الإيجار ٦٤٠ يورو").unwrap();
        let found = ask("der Kündigungsfrist", &w);
        assert!(sources(&found)[0].contains("k.txt"), "{found}");
        assert!(ask("الايجار 640", &w).contains("a.txt"));
    }
}
