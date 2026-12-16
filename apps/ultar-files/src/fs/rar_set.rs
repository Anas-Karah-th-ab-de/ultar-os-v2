//! Multi-part RAR archives (`name.part1.rar`, `name.part2.rar` …, or the old `name.rar`,
//! `name.r00`, `name.r01` …): the decoder finds the parts of a set by their names beside the
//! one it opens. Files hands `ultar-unrar` the folder the parts lie in as an open descriptor
//! (`SCM_RIGHTS` with the first byte on the socket) and the name of the part chosen – only when
//! every part of the set it can find is a plain file (no link to elsewhere); else the program
//! gets the single file as before and a set reads as damaged.

use super::{Fs, FsError, Kind, Loc};
use std::os::fd::OwnedFd;

/// Most parts of a set looked at (the old naming ends at `r99`).
pub const MAX_PARTS: usize = 999;

/// The folder of a set and the name of the part chosen.
#[derive(Debug)]
pub struct Set {
    /// The folder the parts lie in.
    pub dir: OwnedFd,
    /// The name of the chosen part (a checked name of that folder).
    pub name: String,
}

/// How the parts of a set are named.
#[derive(Debug, PartialEq, Eq)]
enum Naming<'a> {
    /// `prefix` + number (zero-padded to `width`) + `.rar`.
    Parts {
        prefix: &'a str,
        width: usize,
        ext: &'a str,
    },
    /// `base.rar`, `base.r00`, `base.r01` … (`upper`: `.RAR`, `.R00` …)
    Old { base: &'a str, upper: bool },
}

impl Naming<'_> {
    fn name(&self, k: usize) -> String {
        match self {
            Naming::Parts { prefix, width, ext } => format!("{prefix}{:0width$}{ext}", k + 1),
            Naming::Old { base, upper } if k == 0 => {
                format!("{base}.{}", if *upper { "RAR" } else { "rar" })
            }
            Naming::Old { base, upper } => {
                format!("{base}.{}{:02}", if *upper { 'R' } else { 'r' }, k - 1)
            }
        }
    }
}

/// The naming of a part's name; `old`: a `name.rar` that may start an old set.
fn naming(name: &str) -> Option<(Naming<'_>, bool)> {
    let lower = name.to_ascii_lowercase();
    if let Some(stem) = lower.strip_suffix(".rar").map(|s| &name[..s.len()]) {
        let ext = &name[stem.len()..];
        if let Some(i) = stem.to_ascii_lowercase().rfind(".part") {
            let digits = &stem[i + 5..];
            if !digits.is_empty() && digits.len() <= 3 && digits.bytes().all(|b| b.is_ascii_digit())
            {
                let prefix = &stem[..i + 5];
                let width = digits.len();
                return Some((Naming::Parts { prefix, width, ext }, false));
            }
        }
        let upper = ext.starts_with(".R");
        return Some((Naming::Old { base: stem, upper }, true));
    }
    let (base, ext) = name.rsplit_once('.')?;
    let d = ext.strip_prefix(['r', 'R'])?;
    let upper = ext.starts_with('R');
    (d.len() == 2 && d.bytes().all(|b| b.is_ascii_digit()))
        .then_some((Naming::Old { base, upper }, false))
}

/// The name of the folder a set unpacks into: `name.part1` → `name`.
pub fn folder_stem(stem: &str) -> &str {
    let lower = stem.to_ascii_lowercase();
    match lower.rfind(".part") {
        Some(i)
            if i > 0
                && stem[i + 5..].len() <= 3
                && !stem[i + 5..].is_empty()
                && stem[i + 5..].bytes().all(|b| b.is_ascii_digit()) =>
        {
            &stem[..i]
        }
        _ => stem,
    }
}

/// The set `archive` belongs to; `None`: a single archive (or a set Files will not hand over).
pub fn of(fs: &Fs, archive: &Loc) -> Option<Set> {
    let name = archive.name()?;
    let (naming, maybe) = naming(name)?;
    let parent = archive.parent()?;
    let plain = |n: &str| {
        parent
            .child(n)
            .and_then(|l| fs.stat(&l))
            .is_ok_and(|e| e.kind == Kind::File)
    };
    // an old-style name.rar is a set only when name.r00 is there
    if maybe && !plain(&naming.name(1)) {
        return None;
    }
    // every part that is there must be a plain file; the first one must be there
    let mut k = 0;
    while k < MAX_PARTS {
        let part = naming.name(k);
        let Ok(loc) = parent.child(&part) else {
            return None;
        };
        match fs.stat(&loc) {
            Ok(e) if e.kind == Kind::File => k += 1,
            Ok(_) => return None,
            Err(FsError::NotFound) if k > 0 => break,
            Err(_) => return None,
        }
    }
    let dir = fs.dir(&parent).ok()?;
    Some(Set {
        dir,
        name: name.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_sets() {
        let (n, old) = naming("Film.part01.rar").unwrap();
        assert!(!old);
        assert_eq!(n.name(0), "Film.part01.rar");
        assert_eq!(n.name(11), "Film.part12.rar");
        let (n, old) = naming("a.rar").unwrap();
        assert!(old);
        assert_eq!(
            (n.name(0), n.name(1), n.name(3)),
            ("a.rar".into(), "a.r00".into(), "a.r02".into())
        );
        assert_eq!(naming("B.RAR").unwrap().0.name(1), "B.R00");
        assert!(naming("a.r07").is_some());
        assert!(naming("a.zip").is_none());
        assert!(naming("a.r7").is_none());
        assert_eq!(folder_stem("Film.part1"), "Film");
        assert_eq!(folder_stem("Film.party"), "Film.party");
        assert_eq!(folder_stem(".part1"), ".part1");
    }
}
