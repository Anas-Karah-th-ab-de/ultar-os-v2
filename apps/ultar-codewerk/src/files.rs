//! The helper's hands on a project's sources: list, read (by lines), write a whole file, change
//! one exact piece, search. Every write is judged first ([`crate::rules`]); what the judge
//! refuses is not written, and the reason comes back. Writes go through a part file, so a build
//! never sees half a file; nothing on the way may be a link.

use crate::rules::{self, path_ok, Finding, MAX_FILE, MAX_FILES, MAX_TOTAL};
use std::path::{Path, PathBuf};

/// Most lines one read returns.
pub const READ_LINES: usize = 200;
/// Most lines a search returns.
pub const SEARCH_HITS: usize = 40;

/// The project's source files (`src/…`, `tests/…`), sorted, with their sizes.
pub fn list(dir: &Path) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    for top in ["src", "tests"] {
        walk(&dir.join(top), top, 1, &mut out);
    }
    out.sort();
    out
}

fn walk(folder: &Path, rel: &str, depth: usize, out: &mut Vec<(String, u64)>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let (Ok(kind), Some(name)) = (
            entry.file_type(),
            entry.file_name().to_str().map(str::to_owned),
        ) else {
            continue;
        };
        let rel = format!("{rel}/{name}");
        if kind.is_dir() && depth < 3 && out.len() < MAX_FILES * 2 {
            walk(&entry.path(), &rel, depth + 1, out);
        } else if kind.is_file() && path_ok(&rel) {
            out.push((rel, entry.metadata().map(|m| m.len()).unwrap_or(0)));
        }
    }
}

/// The path of `file` in the project, when it is one the helper may touch and nothing on the
/// way is a link.
fn path_in(dir: &Path, file: &str) -> Result<PathBuf, String> {
    if !path_ok(file) {
        return Err(format!(
            "{file}: only .rs files below src/ or tests/ with lower-case names (e.g. src/rechnen.rs, tests/rechnen.rs)"
        ));
    }
    let mut path = dir.to_path_buf();
    for part in file.split('/') {
        path.push(part);
        if std::fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(format!("{file}: a link is in the way"));
        }
    }
    Ok(path)
}

fn read_text(path: &Path, file: &str) -> Result<String, String> {
    let meta = std::fs::metadata(path).map_err(|_| format!("{file} does not exist"))?;
    if meta.len() > MAX_FILE as u64 {
        return Err(format!("{file} is larger than {MAX_FILE} bytes"));
    }
    std::fs::read_to_string(path).map_err(|_| format!("{file} is not text"))
}

/// Lines `from`… (1-based, at most [`READ_LINES`]) of `file`, numbered.
pub fn read(dir: &Path, file: &str, from: usize) -> Result<String, String> {
    let text = read_text(&path_in(dir, file)?, file)?;
    let lines: Vec<&str> = text.lines().collect();
    let from = from.max(1);
    let mut out = String::new();
    for (n, line) in lines.iter().enumerate().skip(from - 1).take(READ_LINES) {
        out.push_str(&format!("{:>4}| {line}\n", n + 1));
    }
    let last = (from - 1 + READ_LINES).min(lines.len());
    if last < lines.len() {
        out.push_str(&format!(
            "… {} more lines: code_read with from={}\n",
            lines.len() - last,
            last + 1
        ));
    }
    if lines.is_empty() {
        out.push_str("(empty)\n");
    }
    Ok(out)
}

fn findings_text(findings: &[Finding]) -> String {
    let mut out = String::from("nothing was written; the judge found:\n");
    for f in findings.iter().take(12) {
        out.push_str(&format!("{f}\n"));
    }
    out
}

/// Writes `file` whole with `text`, when the judge and the size limits allow it.
pub fn write(dir: &Path, file: &str, text: &str) -> Result<String, String> {
    let path = path_in(dir, file)?;
    if text.len() > MAX_FILE {
        return Err(format!(
            "nothing was written: a file has at most {MAX_FILE} bytes"
        ));
    }
    let findings = rules::judge(file, text);
    if !findings.is_empty() {
        return Err(findings_text(&findings));
    }
    let files = list(dir);
    let other: u64 = files
        .iter()
        .filter(|(f, _)| f != file)
        .map(|(_, s)| s)
        .sum();
    let new = !files.iter().any(|(f, _)| f == file);
    if new && files.len() >= MAX_FILES {
        return Err(format!(
            "nothing was written: a project has at most {MAX_FILES} files"
        ));
    }
    if other as usize + text.len() > MAX_TOTAL {
        return Err(format!(
            "nothing was written: a project has at most {MAX_TOTAL} bytes of sources"
        ));
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|_| "the folder cannot be made".to_owned())?;
    }
    crate::project::write_whole(&path, text.as_bytes())
        .map_err(|_| format!("{file} could not be written"))?;
    Ok(format!("wrote {file} ({} lines)", text.lines().count()))
}

/// Replaces the one place where `old` stands in `file` with `new`.
pub fn edit(dir: &Path, file: &str, old: &str, new: &str) -> Result<String, String> {
    let path = path_in(dir, file)?;
    let text = read_text(&path, file)?;
    if old.is_empty() {
        return Err("old must be the exact text to replace".to_owned());
    }
    match text.matches(old).count() {
        0 => Err(format!(
            "nothing changed: the text of old is not in {file}; code_read shows it as it is"
        )),
        1 => write(dir, file, &text.replacen(old, new, 1)).map(|_| format!("changed {file}")),
        n => Err(format!(
            "nothing changed: old stands {n} times in {file}; give more of the text around it"
        )),
    }
}

/// The lines of all sources that hold `needle`, as `file:line: text`.
pub fn search(dir: &Path, needle: &str) -> String {
    if needle.trim().is_empty() {
        return "give the text to look for".to_owned();
    }
    let mut out = String::new();
    let mut hits = 0;
    for (file, _) in list(dir) {
        let Ok(text) = std::fs::read_to_string(dir.join(&file)) else {
            continue;
        };
        for (n, line) in text.lines().enumerate().filter(|(_, l)| l.contains(needle)) {
            hits += 1;
            if hits <= SEARCH_HITS {
                out.push_str(&format!("{file}:{}: {}\n", n + 1, line.trim()));
            }
        }
    }
    match hits {
        0 => format!("not found: {needle}"),
        n if n > SEARCH_HITS => format!("{out}… {} more", n - SEARCH_HITS),
        _ => out,
    }
}

/// What the judge finds in every source of the project (also files changed by hand).
pub fn judge_all(dir: &Path) -> Vec<Finding> {
    let mut out = Vec::new();
    for (file, size) in list(dir) {
        if size as usize > MAX_FILE {
            out.push(Finding {
                file: file.clone(),
                line: 1,
                what: format!("larger than {MAX_FILE} bytes"),
            });
            continue;
        }
        match std::fs::read_to_string(dir.join(&file)) {
            Ok(text) => out.extend(rules::judge(&file, &text)),
            Err(_) => out.push(Finding {
                file,
                line: 1,
                what: "not text".to_owned(),
            }),
        }
    }
    out
}
