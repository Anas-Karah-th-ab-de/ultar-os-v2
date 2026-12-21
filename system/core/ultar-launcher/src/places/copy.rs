//! The read-only copy of a share in an app's data (`Freigegeben/<name>`) and its removal.
//!
//! The copy is made by the broker, never by a binding into the app's cell (B34): every
//! source item is opened without following a link, hidden items and links are left out, the
//! copy is bounded (files, depth, bytes), every new item is made with `O_EXCL` (nothing is
//! overwritten) and given to the app's user id, files `0400`, folders `0500` – never
//! executable for anyone else, never a setuid bit.

use super::walk::{dir_flags, Rule};
use crate::handover::Refusal;
use rustix::fs::{
    fchmod, fchown, fstat, mkdirat, openat, statat, unlinkat, AtFlags, Dir, FileType, Gid, Mode,
    OFlags, Uid,
};
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use ultar_bus::messages::launcher::{
    name_ok, MAX_SHARE_BYTES, MAX_SHARE_DEPTH, MAX_SHARE_FILES, SHARED_FOLDER,
};

/// How much a copy may still take.
pub(crate) struct Budget {
    files: usize,
    bytes: u64,
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            files: MAX_SHARE_FILES,
            bytes: MAX_SHARE_BYTES,
        }
    }
}

fn give(fd: &OwnedFd, owner: Option<u32>, mode: u32) {
    if let Some(uid) = owner {
        let _ = fchown(fd, Some(Uid::from_raw(uid)), Some(Gid::from_raw(uid)));
    }
    let _ = fchmod(fd, Mode::from_raw_mode(mode));
}

/// The app's `Freigegeben` folder in its data `data` (made when missing; a non-folder or
/// link there is refused).
pub(crate) fn shared_folder(data: &OwnedFd, owner: Option<u32>) -> Result<OwnedFd, Refusal> {
    if let Err(e) = mkdirat(data, SHARED_FOLDER, Mode::from_raw_mode(0o700)) {
        if e != rustix::io::Errno::EXIST {
            return Err(Refusal::Storage);
        }
    }
    let dir =
        openat(data, SHARED_FOLDER, dir_flags(), Mode::empty()).map_err(|_| Refusal::Invalid)?;
    let stat = fstat(&dir).map_err(|_| Refusal::Storage)?;
    if owner.is_some_and(|o| stat.st_uid != o) {
        give(&dir, owner, 0o700);
    }
    Ok(dir)
}

/// A name in `dir` that is free: `name`, `name (2)` …
pub(crate) fn free_name(dir: &OwnedFd, name: &str) -> Option<String> {
    (1..1000)
        .map(|n| numbered(name, n))
        .find(|candidate| statat(dir, candidate.as_str(), AtFlags::SYMLINK_NOFOLLOW).is_err())
}

fn numbered(name: &str, n: u32) -> String {
    if n < 2 {
        return name.to_owned();
    }
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => format!("{stem} ({n}).{ext}"),
        _ => format!("{name} ({n})"),
    }
}

fn copy_file(
    from: &OwnedFd,
    name: &str,
    into: &OwnedFd,
    as_name: &str,
    owner: Option<u32>,
    budget: &mut Budget,
) -> Result<(), Refusal> {
    let source = Rule {
        owner: None,
        hidden: false,
    };
    let (mut src, size) = super::walk::open_file(from, name, source)?;
    if budget.files == 0 || size > budget.bytes {
        return Err(Refusal::Limit);
    }
    budget.files -= 1;
    budget.bytes -= size;
    let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let fd =
        openat(into, as_name, flags, Mode::from_raw_mode(0o600)).map_err(|_| Refusal::Storage)?;
    let mut out = File::from(fd);
    let mut buf = vec![0u8; 64 * 1024];
    let mut left = size;
    while left > 0 {
        let n = src.read(&mut buf).map_err(|_| Refusal::Storage)?;
        if n == 0 {
            break;
        }
        let n = n.min(usize::try_from(left).unwrap_or(usize::MAX));
        out.write_all(&buf[..n]).map_err(|_| Refusal::Storage)?;
        left -= n as u64;
    }
    let fd = OwnedFd::from(out);
    give(&fd, owner, 0o400);
    Ok(())
}

/// Copies the item `name` of `from` into `into` as `as_name` (a file, or a folder with what
/// it holds), for `owner`.
pub(crate) fn copy_item(
    from: &OwnedFd,
    name: &str,
    into: &OwnedFd,
    as_name: &str,
    owner: Option<u32>,
    depth: usize,
    budget: &mut Budget,
) -> Result<(), Refusal> {
    let stat = statat(from, name, AtFlags::SYMLINK_NOFOLLOW).map_err(|_| Refusal::Invalid)?;
    match FileType::from_raw_mode(stat.st_mode) {
        FileType::RegularFile => copy_file(from, name, into, as_name, owner, budget),
        FileType::Directory if depth < MAX_SHARE_DEPTH => {
            copy_folder(from, name, into, as_name, owner, depth, budget)
        }
        _ => Ok(()),
    }
}

fn copy_folder(
    from: &OwnedFd,
    name: &str,
    into: &OwnedFd,
    as_name: &str,
    owner: Option<u32>,
    depth: usize,
    budget: &mut Budget,
) -> Result<(), Refusal> {
    let src = openat(from, name, dir_flags(), Mode::empty()).map_err(|_| Refusal::Invalid)?;
    mkdirat(into, as_name, Mode::from_raw_mode(0o700)).map_err(|_| Refusal::Storage)?;
    let dst = openat(into, as_name, dir_flags(), Mode::empty()).map_err(|_| Refusal::Storage)?;
    let entries = Dir::read_from(&src).map_err(|_| Refusal::Storage)?;
    for entry in entries.flatten() {
        let Ok(child) = entry.file_name().to_str() else {
            continue;
        };
        if !name_ok(child) || child.starts_with('.') {
            continue;
        }
        match copy_item(&src, child, &dst, child, owner, depth + 1, budget) {
            Ok(()) => {}
            // what does not fit is left out; the copy keeps what came before
            Err(Refusal::Limit) => break,
            Err(e) => return Err(e),
        }
    }
    give(&dst, owner, 0o500);
    Ok(())
}

/// Removes the item `name` of `dir` with everything in it, never following a link.
pub(crate) fn remove_tree(dir: &OwnedFd, name: &str, depth: usize) {
    let Ok(stat) = statat(dir, name, AtFlags::SYMLINK_NOFOLLOW) else {
        return;
    };
    if FileType::from_raw_mode(stat.st_mode) == FileType::Directory && depth <= MAX_SHARE_DEPTH + 1
    {
        if let Ok(sub) = openat(dir, name, dir_flags(), Mode::empty()) {
            let _ = fchmod(&sub, Mode::from_raw_mode(0o700));
            let names: Vec<String> = Dir::read_from(&sub)
                .map(|d| {
                    d.flatten()
                        .filter_map(|e| e.file_name().to_str().ok().map(str::to_owned))
                        .filter(|n| n != "." && n != "..")
                        .collect()
                })
                .unwrap_or_default();
            for child in names {
                remove_tree(&sub, &child, depth + 1);
            }
        }
        let _ = unlinkat(dir, name, AtFlags::REMOVEDIR);
    } else {
        let _ = unlinkat(dir, name, AtFlags::empty());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustix::fs::open;

    fn fd(p: &std::path::Path) -> OwnedFd {
        open(p, OFlags::RDONLY | OFlags::DIRECTORY, Mode::empty()).unwrap()
    }

    #[test]
    fn a_folder_is_copied_without_links_or_hidden_items_and_removed_again() {
        let t = std::env::temp_dir().join(format!("places-copy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        std::fs::create_dir_all(t.join("src/Vertrag/Anlagen")).unwrap();
        std::fs::create_dir_all(t.join("app")).unwrap();
        std::fs::write(t.join("src/Vertrag/a.pdf"), b"pdf").unwrap();
        std::fs::write(t.join("src/Vertrag/Anlagen/b.txt"), b"bb").unwrap();
        std::fs::write(t.join("src/Vertrag/.geheim"), b"x").unwrap();
        std::os::unix::fs::symlink("/etc/passwd", t.join("src/Vertrag/pw")).unwrap();
        let shared = shared_folder(&fd(&t.join("app")), None).unwrap();
        let mut budget = Budget::default();
        copy_item(
            &fd(&t.join("src")),
            "Vertrag",
            &shared,
            "Vertrag",
            None,
            0,
            &mut budget,
        )
        .unwrap();
        let base = t.join("app").join(SHARED_FOLDER).join("Vertrag");
        assert_eq!(std::fs::read(base.join("a.pdf")).unwrap(), b"pdf");
        assert_eq!(std::fs::read(base.join("Anlagen/b.txt")).unwrap(), b"bb");
        assert!(!base.join(".geheim").exists());
        assert!(std::fs::symlink_metadata(base.join("pw")).is_err());
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(base.join("a.pdf"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o7777, 0o400);
        assert_eq!(
            free_name(&shared, "Vertrag").as_deref(),
            Some("Vertrag (2)")
        );
        remove_tree(&shared, "Vertrag", 0);
        assert!(!base.exists());
        let _ = std::fs::remove_dir_all(&t);
    }

    #[test]
    fn a_copy_stops_at_its_budget() {
        let t = std::env::temp_dir().join(format!("places-budget-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        std::fs::create_dir_all(t.join("src/many")).unwrap();
        std::fs::create_dir_all(t.join("app")).unwrap();
        for i in 0..5 {
            std::fs::write(t.join(format!("src/many/{i}.txt")), b"1234").unwrap();
        }
        let shared = shared_folder(&fd(&t.join("app")), None).unwrap();
        let mut budget = Budget {
            files: 3,
            bytes: 1000,
        };
        copy_item(
            &fd(&t.join("src")),
            "many",
            &shared,
            "many",
            None,
            0,
            &mut budget,
        )
        .unwrap();
        let n = std::fs::read_dir(t.join("app").join(SHARED_FOLDER).join("many"))
            .unwrap()
            .count();
        assert_eq!(n, 3);
        let mut tiny = Budget { files: 9, bytes: 2 };
        assert_eq!(
            copy_item(
                &fd(&t.join("src/many")),
                "0.txt",
                &shared,
                "x",
                None,
                0,
                &mut tiny
            ),
            Err(Refusal::Limit)
        );
        let _ = std::fs::remove_dir_all(&t);
    }
}
