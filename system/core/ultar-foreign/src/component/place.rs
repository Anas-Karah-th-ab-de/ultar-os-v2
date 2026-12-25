//! The new area in the place of the old one ([`super`], steps 4 and 5), and what an exchange that
//! was cut off leaves behind.
//!
//! An aborted unpacking leaves `<root>/linux.new`. It goes at once, else at the service's next
//! start ([`tidy`]) and before the next component is unpacked, first of all: it takes the room
//! that one needs. What does not go is moved out of the way (`<root>/linux.left-<n>`) and never
//! keeps a new area out.

use super::{fetch, Found};
use crate::cellrun::{self, CellJob, Mode, INBOX_IN_CELL, OLD_IN_AREA};
use crate::fault::{Cause, Fault};
use crate::jobs::Ctx;
use crate::layout::{area_ok, field_in, Layout};
use std::path::{Path, PathBuf};
use std::time::Duration;
use ultar_bus::messages::foreign::{Failure, Step};

/// The area being unpacked.
const NEW: &str = "linux.new";
/// The one it replaced.
const OLD: &str = "linux.old";
/// What did not go.
const LEFT: &str = "linux.left-";
/// So many places there are for that.
const PLACES: u32 = 8;
/// Longest wait for the unpacking cell.
const UNPACK_LIMIT: Duration = Duration::from_secs(90 * 60);
/// Longest wait for the cell that empties an area.
const CLEAR_LIMIT: Duration = Duration::from_secs(30 * 60);

/// Whether there is an entry of this name (a link is one, too).
fn there(at: &Path) -> bool {
    std::fs::symlink_metadata(at).is_ok()
}

/// A directory open to the cell's root whatever the service's umask.
fn open_dir(at: &Path) -> Result<(), Fault> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir(at)
        .and_then(|()| std::fs::set_permissions(at, std::fs::Permissions::from_mode(0o755)))
        .map_err(|e| Fault::writing(&e))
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
        unpack_into(ctx, found, dir, &new)
    });
    // (how much room there is counts for the reason: before anything is deleted)
    let unpacked = unpacked.map_err(|fault| fault.report(root, "the component was not unpacked"));
    let _ = std::fs::remove_file(&archive);
    let placed = unpacked.and_then(|()| {
        progress(Step::Install, 95);
        exchange(ctx)
    });
    if placed.is_err() {
        let _ = clear(ctx, &new);
    }
    placed.map(|()| found.manifest.version.clone())
}

/// Unpacks the archive in `dir` into the new area `new`, which must be what the manifest says.
fn unpack_into(ctx: &Ctx, found: &Found, dir: &Path, new: &Path) -> Result<(), Fault> {
    // the places of the cell's mounts are made here: a disk that takes no new entry says why
    let inside = |p: &str| new.join(p.trim_start_matches('/'));
    for at in [
        new.to_path_buf(),
        inside("/run"),
        inside(INBOX_IN_CELL),
        inside(OLD_IN_AREA),
    ] {
        open_dir(&at)?;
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

/// The new area takes the place of the old one, which stays aside until no app of it runs.
fn exchange(ctx: &Ctx) -> Result<(), Failure> {
    let root = &ctx.layout.root;
    let (current, new, old) = (ctx.layout.runtime(), root.join(NEW), root.join(OLD));
    let rename = |from: &Path, to: &Path| {
        std::fs::rename(from, to)
            .map_err(|e| Fault::writing(&e).report(root, "the new area did not take its place"))
    };
    let replaces = there(&current);
    if replaces {
        vacate(ctx, OLD)?;
        rename(&current, &old)?;
    }
    let placed = rename(&new, &current);
    if placed.is_err() && replaces {
        let _ = std::fs::rename(&old, &current);
    }
    placed
}

/// Empties an area in a cell (its files belong to root of a cell) and removes it; the system log
/// says why one does not go.
pub fn clear(ctx: &Ctx, area: &Path) -> Result<(), Fault> {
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
    if let Err(fault) = &gone {
        let _ = fault.report(&ctx.layout.root, &format!("{} stays", area.display()));
    }
    gone
}

/// Makes the place `name` free: what lies there goes, or is moved out of the way.
fn vacate(ctx: &Ctx, name: &str) -> Result<(), Failure> {
    let root = &ctx.layout.root;
    let at = root.join(name);
    if clear(ctx, &at).is_ok() {
        return Ok(());
    }
    aside(root, &at).map_err(|fault| fault.report(root, &format!("{name} is in the way")))
}

/// Moves an area that does not go to the first free place for such.
fn aside(root: &Path, area: &Path) -> Result<(), Fault> {
    let to = lefts(root)
        .find(|to| !there(to))
        .ok_or_else(|| Fault::new(Cause::Cell, "no place is free"))?;
    std::fs::rename(area, to).map_err(|e| Fault::writing(&e))
}

fn lefts(root: &Path) -> impl Iterator<Item = PathBuf> + '_ {
    (0..PLACES).map(|n| root.join(format!("{LEFT}{n}")))
}

/// What earlier exchanges left below `root`.
pub fn leftovers(root: &Path) -> Vec<PathBuf> {
    [OLD, NEW]
        .map(|name| root.join(name))
        .into_iter()
        .chain(lefts(root))
        .filter(|at| there(at))
        .collect()
}

/// Removes what aborted unpackings left (not the replaced area: an app of it may still run).
pub(super) fn make_room(ctx: &Ctx) {
    let old = ctx.layout.root.join(OLD);
    for area in leftovers(&ctx.layout.root) {
        if area != old {
            let _ = clear(ctx, &area);
        }
    }
}

/// An exchange that ended between its two steps (the power went) left no area in place: the old one
/// takes its place again. At the service's start, before anybody asks for the area.
pub fn settle(layout: &Layout) {
    let (current, old) = (layout.runtime(), layout.root.join(OLD));
    if there(&current) || !area_ok(&old) {
        return;
    }
    if let Err(e) = std::fs::rename(&old, &current) {
        let _ = Fault::writing(&e).report(&layout.root, "the old area did not come back");
    }
}

/// Removes what earlier exchanges left (at the service's start, before an app of the old area can
/// run).
pub fn tidy(ctx: &Ctx) {
    for area in leftovers(&ctx.layout.root) {
        let _ = clear(ctx, &area);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_cannot_be_emptied_never_keeps_a_new_area_out() {
        let work = std::env::temp_dir().join(format!("ultar-foreign-left-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&work);
        std::fs::create_dir_all(work.join("linux.new/usr")).unwrap();
        // no cell comes about: nothing is emptied
        let ctx = Ctx {
            layout: Layout::new(&work),
            helper: "/nonexistent/helper".into(),
            sources: Vec::new(),
            trusted: work.join("keys"),
            room: work.join("room"),
        };
        assert_eq!(vacate(&ctx, NEW), Ok(()));
        assert!(!there(&work.join(NEW)));
        assert_eq!(leftovers(&work), [work.join("linux.left-0")]);
        // and again, until every place is taken
        for _ in 1..PLACES {
            std::fs::create_dir(work.join(NEW)).unwrap();
            assert_eq!(vacate(&ctx, NEW), Ok(()));
        }
        std::fs::create_dir(work.join(NEW)).unwrap();
        assert_eq!(vacate(&ctx, NEW), Err(Failure::Internal));
        assert_eq!(vacate(&ctx, OLD), Ok(()));
        let _ = std::fs::remove_dir_all(&work);
    }
}
