//! A checked archive becomes the Linux area: unpacked beside the old one, all of it on the medium,
//! then renamed.
//!
//! The unpacking cell need not wait for the medium at each file it closes (kernel right
//! `late_files`, `kernel/ultar-kern/src/ofile/late.rs`): 17 000 flushes took 13 minutes on a
//! device. So everything is asked for once, data and journal ([`on_medium`]), before the new area
//! gets its name, and what the disk refused on the way refuses the area. A power cut leaves one of
//! these, and the next start makes an area of it:
//!
//! | `linux` | `linux.new` | `linux.old` | The next start |
//! |---|---|---|---|
//! | old | a part, or all | – | empties `linux.new` ([`tidy`]) |
//! | – | all | old | gives the old area its name back ([`recover`]), then the same |
//! | new | – | old | empties `linux.old` |

use super::{fetch, free, Found};
use crate::cellrun::{self, CellJob, Mode, INBOX_IN_CELL};
use crate::jobs::Ctx;
use crate::layout::{area_ok, field_in, Layout};
use std::path::{Path, PathBuf};
use std::time::Duration;
use ultar_bus::messages::foreign::{Failure, Step};

/// The area being unpacked, below the service's root (the kernel knows an unfinished folder by the
/// ending).
const NEW: &str = "linux.new";
/// The area it replaced.
const OLD: &str = "linux.old";
/// With less room than this left, what failed failed for want of it (a cell needs folders of its
/// own).
const FULL: u64 = 1 << 20;
/// Longest wait for the unpacking cell.
const UNPACK_LIMIT: Duration = Duration::from_secs(90 * 60);
/// Longest wait for the cell that empties an area.
const CLEAR_LIMIT: Duration = Duration::from_secs(30 * 60);

/// Empties an area in a cell (its files belong to root of a cell) and removes it.
pub fn clear(ctx: &Ctx, area: &Path) -> Result<(), Failure> {
    if std::fs::symlink_metadata(area).is_err() {
        return Ok(());
    }
    // a `linux.new` the service made itself and left 0700 (before 17.12.2026): the cell's root
    // could not read it, the area stayed for ever; an area of root is not the service's to change
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(area, std::fs::Permissions::from_mode(0o755));
    }
    let cell = CellJob {
        mode: Mode::Clear,
        runtime: area.to_owned(),
        inbox: None,
        net: false,
        program: vec!["/".into()],
    };
    match cellrun::run(&ctx.helper, &cell, CLEAR_LIMIT) {
        Ok(r) if r.code == Some(0) => {}
        _ => return Err(Failure::Internal),
    }
    std::fs::remove_dir(area).map_err(|_| Failure::Internal)
}

/// Copies, checks and unpacks the archive of `found` (the administrator confirmed) and puts
/// the new area in place of the old one; `dir`: an inbox directory of the job.
pub fn put_in_place(
    ctx: &Ctx,
    found: &Found,
    dir: &Path,
    progress: &dyn Fn(Step, u8),
) -> Result<String, Failure> {
    let archive = dir.join("runtime.tar.gz");
    let _ = std::fs::remove_file(&archive);
    if let Err(failure) = fetch(ctx, found, &archive, progress) {
        let _ = std::fs::remove_file(&archive);
        return Err(failure);
    }
    progress(Step::Install, 35);
    let new = ctx.layout.root.join(NEW);
    clear(ctx, &new)?;
    let unpacked = unpack_beside(ctx, found, dir, &new);
    let _ = std::fs::remove_file(&archive);
    let done = unpacked.and_then(|()| {
        progress(Step::Install, 95);
        clear(ctx, &ctx.layout.root.join(OLD))?;
        exchange(&ctx.layout, &on_medium)
    });
    if let Err(failure) = done {
        // (nothing of it stays, and the archive's room is free again already)
        let _ = clear(ctx, &new);
        return Err(failure);
    }
    Ok(found.manifest.version.clone())
}

/// Unpacks the archive of the job into the folder `new` and looks at what came out.
fn unpack_beside(ctx: &Ctx, found: &Found, dir: &Path, new: &Path) -> Result<(), Failure> {
    use std::os::unix::fs::PermissionsExt;
    let part = &found.manifest.component;
    // the cell's root unpacks into it (the service's umask would leave 0700)
    std::fs::create_dir(new)
        .and_then(|()| std::fs::set_permissions(new, std::fs::Permissions::from_mode(0o755)))
        .map_err(|e| told(&e))?;
    let cell = CellJob {
        mode: Mode::Unpack,
        runtime: new.to_owned(),
        inbox: Some(dir.to_owned()),
        net: false,
        program: vec![format!("{INBOX_IN_CELL}/runtime.tar.gz")],
    };
    let unpacked = cellrun::run(&ctx.helper, &cell, UNPACK_LIMIT);
    let fresh = area_ok(new);
    let ok = matches!(unpacked, Ok(ref r) if r.code == Some(0))
        && fresh
        && field_in(new, "version") == found.manifest.version
        && field_in(new, "components") == part.components
        && field_in(new, "android") == part.android;
    if !ok {
        refused(&unpacked, fresh, new);
        return Err(failure_of(&unpacked, free(&ctx.layout.root)));
    }
    Ok(())
}

/// What the person is told about an area that was not taken: the device has no room (`room`: the
/// bytes left), the archive holds no area, or something else (a disk that refuses, a cell that did
/// not start) – never that a sound file is damaged.
fn failure_of(unpacked: &std::io::Result<cellrun::Ran>, room: u64) -> Failure {
    match unpacked.as_ref().ok().and_then(|r| r.code) {
        Some(cellrun::NO_ROOM) => Failure::Space,
        Some(0 | cellrun::BAD_ARCHIVE) => Failure::Damaged,
        _ if room < FULL => Failure::Space,
        _ => Failure::Internal,
    }
}

/// The same for an error of the service's own steps.
fn told(e: &std::io::Error) -> Failure {
    match e.kind() {
        std::io::ErrorKind::StorageFull => Failure::Space,
        _ => Failure::Internal,
    }
}

/// Everything changed so far on the file system of `dir` is on its medium: data and journal
/// (`syncfs`).
fn on_medium(dir: &Path) -> std::io::Result<()> {
    let dir = std::fs::File::open(dir)?;
    Ok(rustix::fs::syncfs(&dir)?)
}

/// The whole area `linux.new` takes the place of `linux`, which becomes `linux.old`. `sync`
/// ([`on_medium`]) comes before the first rename and after the last one; what it cannot bring to
/// the medium gets no name.
fn exchange(layout: &Layout, sync: &dyn Fn(&Path) -> std::io::Result<()>) -> Result<(), Failure> {
    let (new, current, old) = (
        layout.root.join(NEW),
        layout.runtime(),
        layout.root.join(OLD),
    );
    let refused = |what: &str, e: std::io::Error| {
        eprintln!("foreign: the new area {what}: {:?}: {e}", e.kind());
        told(&e)
    };
    sync(&new).map_err(|e| refused("did not reach the disk", e))?;
    let replaces = std::fs::symlink_metadata(&current).is_ok();
    if replaces {
        std::fs::rename(&current, &old).map_err(|e| refused("found the old one stuck", e))?;
    }
    if let Err(e) = std::fs::rename(&new, &current) {
        recover(layout);
        return Err(refused("did not get its name", e));
    }
    sync(&layout.root).map_err(|e| refused("has a name the disk refused", e))
}

/// Gives the old area its name back when none has it: a power cut, or an error, came between the
/// two renames. Before anybody asks for the area (the start of the service). Whether there is an
/// area under its name now, or none at all.
pub fn recover(layout: &Layout) -> bool {
    let (current, old) = (layout.runtime(), layout.root.join(OLD));
    let missing = |at: &Path| {
        std::fs::symlink_metadata(at).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
    };
    if !missing(&current) || !area_ok(&old) {
        return true;
    }
    let back = std::fs::rename(&old, &current);
    if let Err(e) = &back {
        eprintln!(
            "foreign: the old area did not get its name back: {:?}: {e}",
            e.kind()
        );
    }
    back.is_ok()
}

/// Why an unpacked area was refused, for the system log (the service's standard error).
fn refused(unpacked: &std::io::Result<cellrun::Ran>, fresh: bool, new: &Path) {
    let (code, said) = match unpacked {
        Ok(r) => (
            r.code,
            String::from_utf8_lossy(&r.output)
                .chars()
                .take(300)
                .collect(),
        ),
        Err(e) => (None, format!("cell not started: {:?}", e.kind())),
    };
    eprintln!(
        "foreign: component refused: cell code {code:?}, area {fresh}, version {:?}, \
         components {:?}; {}",
        field_in(new, "version"),
        field_in(new, "components"),
        said.trim()
    );
}

/// What an earlier replacement, or one that a power cut ended, left behind: areas, and copies in
/// the inbox. (At the start of the service: later the inbox holds what jobs work on.)
pub fn leftovers(layout: &Layout) -> Vec<PathBuf> {
    let areas = [OLD, NEW].map(|name| layout.root.join(name));
    let copies = std::fs::read_dir(layout.inbox())
        .into_iter()
        .flatten()
        .flatten();
    areas
        .into_iter()
        .filter(|at| std::fs::symlink_metadata(at).is_ok())
        .chain(copies.map(|e| e.path()))
        .collect()
}

/// Removes `left` ([`leftovers`]), before an app of an old area can run. The only area there is
/// stays.
pub fn tidy(ctx: &Ctx, left: &[PathBuf]) {
    let whole = recover(&ctx.layout);
    for at in left {
        if at.starts_with(ctx.layout.inbox()) {
            let _ = std::fs::remove_dir_all(at).or_else(|_| std::fs::remove_file(at));
        } else if whole {
            let _ = clear(ctx, at);
        }
    }
}

#[cfg(test)]
mod tests;
