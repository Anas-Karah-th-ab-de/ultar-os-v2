//! Where a download is written: always a new file directly in the downloads folder. The name a
//! page suggests is not trusted – it becomes one plain file name, never a path.

use std::path::{Path, PathBuf};

/// Longest file name in bytes (the limit of common file systems is 255).
const MAX_NAME: usize = 200;
/// How many numbered names are tried for a name that is taken.
const MAX_COPIES: u32 = 999;

/// One safe file name from what a page suggests: the last path component, without control
/// characters, separators or a leading dot, at most [`MAX_NAME`] bytes.
pub fn safe_name(suggested: &str) -> String {
    let last = suggested.rsplit(['/', '\\']).next().unwrap_or("");
    let mut name: String = last
        .chars()
        .map(|c| if c.is_control() || c == ':' { '_' } else { c })
        .collect();
    name = name.trim().trim_start_matches('.').to_string();
    if name.len() > MAX_NAME {
        let mut end = MAX_NAME;
        while !name.is_char_boundary(end) {
            end -= 1;
        }
        // keep the extension when it is short: the file stays openable
        let extension = name
            .rfind('.')
            .map(|dot| name[dot..].to_string())
            .filter(|e| e.len() <= 16 && e.len() < end);
        name.truncate(end - extension.as_ref().map_or(0, String::len));
        while !name.is_char_boundary(name.len()) {
            name.pop();
        }
        name.push_str(extension.as_deref().unwrap_or(""));
    }
    if name.is_empty() {
        "download".into()
    } else {
        name
    }
}

/// A path in `folder` that is free: the safe name, or the name with ` (2)`, ` (3)` … before
/// its extension. `None` when every numbered name is taken too.
pub fn free_path(folder: &Path, suggested: &str) -> Option<PathBuf> {
    let name = safe_name(suggested);
    let first = folder.join(&name);
    if first.symlink_metadata().is_err() {
        return Some(first);
    }
    let (stem, extension) = match name.rfind('.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (name.as_str(), ""),
    };
    (2..=MAX_COPIES)
        .map(|n| folder.join(format!("{stem} ({n}){extension}")))
        .find(|path| path.symlink_metadata().is_err())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_suggested_name_never_leaves_the_folder() {
        assert_eq!(safe_name("report.pdf"), "report.pdf");
        assert_eq!(safe_name("../../etc/passwd"), "passwd");
        assert_eq!(safe_name("C:\\Users\\x\\evil.exe"), "evil.exe");
        assert_eq!(safe_name("/"), "download");
        assert_eq!(safe_name(".."), "download");
        assert_eq!(safe_name(".bashrc"), "bashrc", "no hidden files");
        assert_eq!(safe_name("a\nb\u{7}.txt"), "a_b_.txt");
        assert_eq!(safe_name("تقرير.pdf"), "تقرير.pdf");
        assert_eq!(safe_name(""), "download");
    }

    #[test]
    fn a_long_name_is_cut_on_a_character_and_keeps_its_extension() {
        let long = format!("{}.pdf", "ش".repeat(300));
        let name = safe_name(&long);
        assert!(name.len() <= MAX_NAME, "{} bytes", name.len());
        assert!(name.ends_with(".pdf"));
        assert!(name.starts_with('ش'));
        let no_extension = safe_name(&"x".repeat(500));
        assert_eq!(no_extension.len(), MAX_NAME);
    }

    #[test]
    fn a_taken_name_gets_a_number_before_its_extension() {
        let folder = std::env::temp_dir().join(format!("ultar-wpe-dl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        assert_eq!(free_path(&folder, "a.txt").unwrap(), folder.join("a.txt"));
        std::fs::write(folder.join("a.txt"), b"1").unwrap();
        assert_eq!(
            free_path(&folder, "x/a.txt").unwrap(),
            folder.join("a (2).txt")
        );
        std::fs::write(folder.join("a (2).txt"), b"2").unwrap();
        assert_eq!(
            free_path(&folder, "a.txt").unwrap(),
            folder.join("a (3).txt")
        );
        // a dangling link counts as taken: nothing is written through it
        std::os::unix::fs::symlink("/nonexistent", folder.join("b")).unwrap();
        assert_eq!(free_path(&folder, "b").unwrap(), folder.join("b (2)"));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
