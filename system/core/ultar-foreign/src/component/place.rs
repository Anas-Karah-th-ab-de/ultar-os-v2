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
//!
//! What an aborted unpacking left goes at once, else at the next start and before the next one,
//! first of all: it takes the room that one needs ([`make_room`]). An area that does not go is
//! moved out of the way (`linux.left-<n>`) and never keeps a new one out.

use super::{fetch, Found};
use crate::cellrun::{self, CellJob, Mode, INBOX_IN_CELL, OLD_IN_AREA};
use crate::fault::{Cause, Fault};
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
/// An area that did not go; so many places there are for such.
const LEFT: &str = "linux.left-";
const PLACES: u32 = 8;
/// Longest wait for the unpacking cell.
const UNPACK_LIMIT: Duration = Duration::from_secs(90 * 60);
/// Longest wait for the cell that empties an area.
const CLEAR_LIMIT: Duration = Duration::from_secs(30 * 60);

/// Whether there is an entry of this name (a link is one, too).
fn there(at: &Path) -> bool {
    std::fs::symlink_metadata(at).is_ok()
}

/// Empties an area in a cell (its files belong to root of a cell) and removes it; the system log
/// says why one does not go.
fn clear(ctx: &Ctx, area: &Path) -> Result<(), Fault> {
    if !there(area) {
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
        inbox: Some(ctx.layout.inbox()),
        net: false,
        program: vec!["/".into()],
    };
    let gone = Fault::of_cell(&cellrun::run(&ctx.helper, &cell, CLEAR_LIMIT))
        .and_then(|()| std::fs::remove_dir(area).map_err(|e| Fault::writing(&e)));
    match &gone {
        // the room it took can be written to when the journal with its end is on the medium
        Ok(()) => drop(on_medium(&ctx.layout.root)),
        Err(fault) => {
            let _ = fault.report(&ctx.layout.root, &format!("{} stays", area.display()));
        }
    }
    gone
}

/// The places for areas that did not go.
fn lefts(root: &Path) -> impl Iterator<Item = PathBuf> + '_ {
    (0..PLACES).map(|n| root.join(format!("{LEFT}{n}")))
}

/// Makes the place `name` free: what lies there goes, or is moved out of the way.
fn vacate(ctx: &Ctx, name: &str) -> Result<(), Failure> {
    let root = &ctx.layout.root;
    let at = root.join(name);
    if clear(ctx, &at).is_ok() {
        return Ok(());
    }
    lefts(root)
        .find(|to| !there(to))
        .ok_or_else(|| Fault::new(Cause::Cell, "no place is free"))
        .and_then(|to| std::fs::rename(&at, to).map_err(|e| Fault::writing(&e)))
        .map_err(|fault| fault.report(root, &format!("{name} is in the way")))
}

/// Removes what aborted unpackings left (not the replaced area: an app of it may still run).
pub(super) fn make_room(ctx: &Ctx) {
    let root = &ctx.layout.root;
    for area in std::iter::once(root.join(NEW)).chain(lefts(root)) {
        let _ = clear(ctx, &area);
    }
}

/// Copies, checks and unpacks the archive of `found` (the administrator confirmed) and puts
/// the new area in place of the old one; `dir`: an inbox directory of the job.
pub fn put_in_place(
    ctx: &Ctx,
    found: &Found,
    dir: &Path,
    progress: &dyn Fn(Step, u8),
) -> Result<String, Failure> {
    let root = &ctx.layout.root;
    let new = root.join(NEW);
    vacate(ctx, NEW)?;
    let archive = dir.join("runtime.tar.gz");
    let _ = std::fs::remove_file(&archive);
    let unpacked = fetch(ctx, found, &archive, progress).and_then(|()| {
        progress(Step::Install, 35);
        unpack_beside(ctx, found, dir, &new)
    });
    // (how much room there is counts for the reason: said before anything is deleted)
    let unpacked = unpacked.map_err(|fault| fault.report(root, "the component was not unpacked"));
    let _ = std::fs::remove_file(&archive);
    let done = unpacked.and_then(|()| {
        progress(Step::Install, 95);
        vacate(ctx, OLD)?;
        exchange(&ctx.layout, &on_medium)
            .map_err(|fault| fault.report(root, "the new area did not take its place"))
    });
    if let Err(failure) = done {
        // (nothing of it stays, and the archive's room is free again already)
        let _ = clear(ctx, &new);
        return Err(failure);
    }
    Ok(found.manifest.version.clone())
}

/// A folder open to the cell's root whatever the service's umask (it would leave 0700).
fn open_folder(at: &Path) -> Result<(), Fault> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir(at)
        .and_then(|()| std::fs::set_permissions(at, std::fs::Permissions::from_mode(0o755)))
        .map_err(|e| Fault::writing(&e))
}

/// Unpacks the archive of the job into the folder `new` and looks at what came out.
fn unpack_beside(ctx: &Ctx, found: &Found, dir: &Path, new: &Path) -> Result<(), Fault> {
    // the places of the cell's mounts are made here: a disk that takes no new entry says why
    let inside = |p: &str| new.join(p.trim_start_matches('/'));
    for at in [
        new.to_path_buf(),
        inside("/run"),
        inside(INBOX_IN_CELL),
        inside(OLD_IN_AREA),
    ] {
        open_folder(&at)?;
    }
    let cell = CellJob {
        mode: Mode::Unpack,
        runtime: new.to_owned(),
        inbox: Some(dir.to_owned()),
        net: false,
        program: vec![format!("{INBOX_IN_CELL}/runtime.tar.gz")],
    };
    Fault::of_cell(&cellrun::run(&ctx.helper, &cell, UNPACK_LIMIT))?;
    let part = &found.manifest.component;
    let says = ["version", "components", "android"].map(|key| field_in(new, key));
    let signed = [&found.manifest.version, &part.components, &part.android];
    if area_ok(new) && says.iter().eq(signed) {
        return Ok(());
    }
    let said = format!("not the signed area: it says {says:?}, signed is {signed:?}");
    Err(Fault::new(Cause::Source, &said))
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
fn exchange(layout: &Layout, sync: &dyn Fn(&Path) -> std::io::Result<()>) -> Result<(), Fault> {
    let (new, current, old) = (
        layout.root.join(NEW),
        layout.runtime(),
        layout.root.join(OLD),
    );
    let refused = |what: &str, e: std::io::Error| {
        let fault = Fault::writing(&e);
        Fault::new(fault.cause, &format!("{what}: {}", fault.said))
    };
    sync(&new).map_err(|e| refused("it did not reach the disk", e))?;
    if there(&current) {
        std::fs::rename(&current, &old).map_err(|e| refused("the old one is stuck", e))?;
    }
    if let Err(e) = std::fs::rename(&new, &current) {
        recover(layout);
        return Err(refused("it did not get its name", e));
    }
    sync(&layout.root).map_err(|e| refused("the disk refused its name", e))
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
        let _ = Fault::writing(e).report(&layout.root, "the old area did not get its name back");
    }
    back.is_ok()
}

/// What an earlier replacement, or one that a power cut ended, left behind: areas, and copies in
/// the inbox. (At the start of the service: later the inbox holds what jobs work on.)
pub fn leftovers(layout: &Layout) -> Vec<PathBuf> {
    let areas = [OLD, NEW].map(|name| layout.root.join(name));
    let areas = areas.into_iter().chain(lefts(&layout.root));
    let copies = std::fs::read_dir(layout.inbox())
        .into_iter()
        .flatten()
        .flatten();
    areas
        .filter(|at| there(at))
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
