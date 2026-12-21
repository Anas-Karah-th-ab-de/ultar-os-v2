//! Walking a folder one name at a time from an open directory: no link is followed, every
//! item on the way is checked to belong to the expected owner, hidden names only when asked.

use crate::handover::Refusal;
use rustix::fs::{fstat, openat, statat, AtFlags, Dir, FileType, Mode, OFlags, Stat};
use std::fs::File;
use std::os::fd::OwnedFd;
use ultar_bus::messages::launcher::{name_ok, ItemKind, Listed, MAX_LISTED};

/// Flags of a folder on the way: never through a link.
pub(crate) fn dir_flags() -> OFlags {
    OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC
}

/// Who may own what is walked (`None`: anyone – the person's areas, whose items belong to
/// the person's apps and the files group).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Rule {
    /// The owner every item must have.
    pub owner: Option<u32>,
    /// Hidden names (`.x`) may be listed and walked through.
    pub hidden: bool,
}

impl Rule {
    fn admits(&self, name: &str, stat: &Stat) -> bool {
        (self.hidden || !name.starts_with('.')) && self.owner.is_none_or(|o| stat.st_uid == o)
    }
}

/// Whether `name` may be walked through or opened under `rule`.
fn name_admitted(name: &str, rule: Rule) -> bool {
    name_ok(name) && (rule.hidden || !name.starts_with('.'))
}

/// The folder `names` below `dir`, each opened without following a link and checked
/// against `rule`.
pub(crate) fn descend(mut dir: OwnedFd, names: &[String], rule: Rule) -> Result<OwnedFd, Refusal> {
    for name in names {
        if !name_admitted(name, rule) {
            return Err(Refusal::Invalid);
        }
        let next = openat(&dir, name.as_str(), dir_flags(), Mode::empty())
            .map_err(|_| Refusal::Invalid)?;
        let stat = fstat(&next).map_err(|_| Refusal::Storage)?;
        if !rule.admits(name, &stat) {
            return Err(Refusal::Invalid);
        }
        dir = next;
    }
    Ok(dir)
}

/// Checks that the open folder `dir` itself belongs to `rule`'s owner.
pub(crate) fn owned(dir: &OwnedFd, rule: Rule) -> Result<(), Refusal> {
    let stat = fstat(dir).map_err(|_| Refusal::Storage)?;
    let ok = FileType::from_raw_mode(stat.st_mode) == FileType::Directory
        && rule.owner.is_none_or(|o| stat.st_uid == o);
    ok.then_some(()).ok_or(Refusal::Invalid)
}

fn kind_of(stat: &Stat) -> ItemKind {
    match FileType::from_raw_mode(stat.st_mode) {
        FileType::Directory => ItemKind::Folder,
        FileType::RegularFile => ItemKind::File,
        FileType::Symlink => ItemKind::Link,
        _ => ItemKind::Other,
    }
}

/// The items of `dir` that `rule` admits (at most [`MAX_LISTED`]), sorted by name.
pub(crate) fn listing(dir: &OwnedFd, rule: Rule) -> Result<Vec<Listed>, Refusal> {
    let entries = Dir::read_from(dir).map_err(|_| Refusal::Storage)?;
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let Ok(name) = entry.file_name().to_str() else {
            continue;
        };
        if name == "." || name == ".." || !name_ok(name) {
            continue;
        }
        let Ok(stat) = statat(dir, name, AtFlags::SYMLINK_NOFOLLOW) else {
            continue;
        };
        if !rule.admits(name, &stat) {
            continue;
        }
        let kind = kind_of(&stat);
        out.push(Listed {
            name: name.to_owned(),
            kind,
            size: if kind == ItemKind::File {
                u64::try_from(stat.st_size).unwrap_or(0)
            } else {
                0
            },
            modified: stat.st_mtime,
        });
        if out.len() >= MAX_LISTED {
            break;
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

/// The regular file `name` in `dir`, open for reading only, and its size.
pub(crate) fn open_file(dir: &OwnedFd, name: &str, rule: Rule) -> Result<(File, u64), Refusal> {
    if !name_admitted(name, rule) {
        return Err(Refusal::Invalid);
    }
    // non-blocking: a pipe planted under the name must not hold the launcher
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let fd = openat(dir, name, flags, Mode::empty()).map_err(|_| Refusal::Invalid)?;
    let stat = fstat(&fd).map_err(|_| Refusal::Storage)?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile || !rule.admits(name, &stat) {
        return Err(Refusal::Invalid);
    }
    Ok((File::from(fd), u64::try_from(stat.st_size).unwrap_or(0)))
}

/// What the item `name` in `dir` is, without following a link (`None`: not there or not
/// admitted).
pub(crate) fn kind_at(dir: &OwnedFd, name: &str, rule: Rule) -> Option<ItemKind> {
    if !name_admitted(name, rule) {
        return None;
    }
    let stat = statat(dir, name, AtFlags::SYMLINK_NOFOLLOW).ok()?;
    rule.admits(name, &stat).then(|| kind_of(&stat))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustix::fs::open;

    fn root(dir: &std::path::Path) -> OwnedFd {
        open(dir, OFlags::RDONLY | OFlags::DIRECTORY, Mode::empty()).unwrap()
    }

    #[test]
    fn hidden_names_and_links_are_kept_out() {
        let t = std::env::temp_dir().join(format!("places-walk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        std::fs::create_dir_all(t.join("Docs/.cache")).unwrap();
        std::fs::write(t.join("Docs/a.txt"), b"abc").unwrap();
        std::fs::write(t.join(".config"), b"x").unwrap();
        std::os::unix::fs::symlink("/etc", t.join("Docs/link")).unwrap();
        let me = ultar_sys::euid();
        let plain = Rule {
            owner: Some(me),
            hidden: false,
        };
        let names: Vec<String> = listing(&root(&t), plain)
            .unwrap()
            .into_iter()
            .map(|l| l.name)
            .collect();
        assert_eq!(names, ["Docs"]);
        let docs = descend(root(&t), &["Docs".into()], plain).unwrap();
        let items = listing(&docs, plain).unwrap();
        assert_eq!(items.len(), 2, "a.txt and the link, not .cache");
        assert_eq!(items[1].kind, ItemKind::Link);
        assert!(
            open_file(&docs, "link", plain).is_err(),
            "a link is never opened"
        );
        assert!(descend(root(&t), &["Docs".into(), "link".into()], plain).is_err());
        assert!(descend(root(&t), &["Docs".into(), ".cache".into()], plain).is_err());
        let all = Rule {
            hidden: true,
            ..plain
        };
        assert!(descend(root(&t), &["Docs".into(), ".cache".into()], all).is_ok());
        let (_, size) = open_file(&docs, "a.txt", plain).unwrap();
        assert_eq!(size, 3);
        // another owner: nothing
        let other = Rule {
            owner: Some(me.wrapping_add(1)),
            hidden: true,
        };
        assert!(listing(&root(&t), other).unwrap().is_empty());
        assert!(descend(root(&t), &["Docs".into()], other).is_err());
        let _ = std::fs::remove_dir_all(&t);
    }
}
