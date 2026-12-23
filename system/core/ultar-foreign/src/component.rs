//! The component „Linux-Programme“ (with Wine: „Windows-Programme“): the Linux area as a
//! signed component, installed from a drive or the person's areas (where the Ultar Store
//! puts its downloads) and unpacked by the service into `<root>/linux`
//! (`docs/integration/ultar-foreign.md`, „Der Linux-Bereich als Komponente“).
//!
//! A component is two files side by side:
//!
//! - `foreign.linux-runtime-<version>-<arch>.uap` – small and signed (ultar-pkg, kind `data`,
//!   checked against the device's built-in keys, `/etc/ultar/trusted-keys`). Its manifest
//!   names the archive, its size, its SHA-256 and the size of the unpacked tree
//!   (`[component]`).
//! - the archive (`foreign.linux-runtime-<version>-<arch>.tar.gz`) of any size: the package
//!   limits of the launcher and the Store and ultar-pkg's reading in memory only ever see
//!   the small file; the archive is streamed.
//!
//! Order of [`update`] (each step published on `foreign.progress`):
//!
//! 1. **Prepare** – the newest component of this device's architecture whose signature a
//!    built-in key confirms (each `.uap` is copied into the inbox first, opened without
//!    following links, so no link planted in a file area points the service elsewhere).
//! 2. **Confirm** – an administrator confirms in the system dialog (name, version, signer).
//! 3. **Prepare** – the archive is copied into the inbox while its SHA-256 is counted; only
//!    a copy that matches the signed digest goes on (what is unpacked is exactly what was
//!    checked, whatever happens to the drive meanwhile).
//! 4. **Install** – the unpacking cell ([`Mode::Unpack`]: root of the cell, the new area its
//!    only writable mount, no network, no `/proc`, no device nodes) unpacks into
//!    `<root>/linux.new`; device nodes, fifos and the insides of `proc`/`sys`/`dev`/`run`/`tmp`
//!    are left out, set-id bits are taken away. Its `etc/ultar-runtime` must name the signed
//!    version and components.
//! 5. The old area moves aside (`linux.old`, emptied in a cell at the service's next start,
//!    when no app of it runs any more), the new one takes its place.
//!
//! An area that holds the person's programs is not replaced (they would be gone): its
//! packages are updated from its signed sources ([`upgrade`], [`crate::sources`]) – as is one
//! for which no newer component is at hand. A component the caller names (the Store) is
//! never exchanged for that: it is taken or refused.

use crate::cellrun::{self, CellJob, Mode, INBOX_IN_CELL};
use crate::detect;
use crate::jobs::{self, Ctx};
use crate::layout::{area_ok, field_in};
use crate::sources::{Apt, UPGRADE};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use ultar_bus::messages::foreign::{Failure, Step};
use ultar_bus::{Client, Text, TextArg};

/// The id of the component in its signed manifest.
pub const ID: &str = "foreign.linux-runtime";
/// The beginning of a component's file name.
pub const PREFIX: &str = "foreign.linux-runtime-";
/// The longest a component's small signed file may be.
pub const MAX_UAP: u64 = 4 << 20;
/// How deep below a source the service looks (a drive's top, `Downloads` of an area).
const DEPTH: usize = 3;
/// How many entries it looks at below each source.
const MAX_ENTRIES: usize = 8192;
/// Room left over after the copy and the unpacked tree.
const SPARE: u64 = 256 << 20;
/// Longest wait for the unpacking cell.
const UNPACK_LIMIT: Duration = Duration::from_secs(90 * 60);
/// Longest wait for the cell that empties an area.
const CLEAR_LIMIT: Duration = Duration::from_secs(30 * 60);
/// Top directories of an area whose insides a cell mounts itself.
const MOUNTED: [&str; 5] = ["proc", "sys", "dev", "run", "tmp"];

/// The signed manifest of a component.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Manifest {
    /// [`ID`].
    pub id: String,
    /// Shown in the system dialog.
    #[serde(default)]
    pub name: String,
    /// The area's version (its `etc/ultar-runtime` names the same).
    pub version: String,
    /// `x86_64` or `aarch64`.
    pub arch: String,
    /// `data`.
    pub kind: String,
    /// The archive.
    pub component: Part,
}

/// The archive a manifest pins.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Part {
    /// Its file name, next to the `.uap`.
    pub archive: String,
    /// Its size in bytes.
    pub size: u64,
    /// Its SHA-256 (hex).
    pub sha256: String,
    /// Bytes of the unpacked tree.
    pub unpacked: u64,
    /// `windows` when the area has Wine (as its `etc/ultar-runtime` says).
    #[serde(default)]
    pub components: String,
    /// The version of the Android runtime in the area (its `etc/ultar-runtime` line
    /// `android=`); empty: the area has none.
    #[serde(default)]
    pub android: String,
}

impl Manifest {
    /// Reads and checks the signed bytes: the right id, kind and architecture, a plain
    /// archive name next to the package and a digest of the right form.
    pub fn parse(bytes: &[u8], arch: &str) -> Option<Self> {
        let m: Self = toml::from_str(std::str::from_utf8(bytes).ok()?).ok()?;
        let name_ok = |n: &str| {
            n.starts_with(PREFIX)
                && n.ends_with(".tar.gz")
                && n.len() <= 128
                && n.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        };
        let text_ok = |t: &str| t.len() <= 64 && !t.chars().any(char::is_control);
        (m.id == ID
            && m.kind == "data"
            && m.arch == arch
            && name_ok(&m.component.archive)
            && m.component.sha256.len() == 64
            && m.component.sha256.bytes().all(|b| b.is_ascii_hexdigit())
            && !m.version.is_empty()
            && text_ok(&m.version)
            && text_ok(&m.name)
            && text_ok(&m.component.components)
            && text_ok(&m.component.android))
        .then_some(m)
    }
}

/// Versions compared by their numbers (`26.04-20261120` < `26.04-20261201`).
pub fn version_key(v: &str) -> Vec<u64> {
    v.split(|c: char| !c.is_ascii_digit())
        .filter(|p| !p.is_empty())
        .map(|p| p.parse().unwrap_or(u64::MAX))
        .collect()
}

/// The `.uap` files of components below the sources (plain files only, links never
/// followed, at most [`DEPTH`] levels and [`MAX_ENTRIES`] entries per source). The sources
/// are looked at in their order, each level by level: the person's areas (where the Store
/// puts its downloads) come before the drives. Before, the walk began with the last source and
/// went deep first: a mounted Linux disk used up the entries before `Downloads` was reached,
/// and the Store's component was „not accepted“ (G1, 17.12.2026).
pub fn candidates(sources: &[PathBuf]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for source in sources {
        let mut seen = 0usize;
        let mut queue = std::collections::VecDeque::from([(source.clone(), 0usize)]);
        'walk: while let Some((dir, depth)) = queue.pop_front() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for e in entries.flatten() {
                seen += 1;
                if seen > MAX_ENTRIES {
                    break 'walk;
                }
                let Ok(kind) = e.file_type() else { continue };
                let name = e.file_name().to_string_lossy().into_owned();
                if kind.is_dir() && depth + 1 < DEPTH && !name.starts_with('.') {
                    queue.push_back((e.path(), depth + 1));
                } else if kind.is_file() && name.starts_with(PREFIX) && name.ends_with(".uap") {
                    found.push(e.path());
                }
            }
        }
    }
    found.sort();
    found
}

/// A component whose signature a built-in key confirmed.
#[derive(Clone, Debug)]
pub struct Found {
    /// Its `.uap` (where the person has it).
    pub uap: PathBuf,
    /// Its manifest.
    pub manifest: Manifest,
    /// The trusted key that signed it (its file name in the key directory).
    pub signer: String,
}

/// Sets a copy in the inbox to `0644`: `OpenOptions::mode` is cut by the umask (077 in the
/// service), and a cell reads the inbox as nobody.
fn open_to_cells(file: &std::fs::File) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    file.set_permissions(std::fs::Permissions::from_mode(0o644))
}

/// Copies at most `limit` bytes of an opened file to `to` (`0644`).
fn copy_limited(from: &mut std::fs::File, to: &Path, limit: u64) -> std::io::Result<u64> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut out = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .open(to)?;
    open_to_cells(&out)?;
    let n = std::io::copy(&mut from.take(limit + 1), &mut out)?;
    if n > limit {
        return Err(std::io::Error::from(std::io::ErrorKind::FileTooLarge));
    }
    out.sync_all()?;
    Ok(n)
}

/// A fresh inbox directory for `job` (`0755`, only the service writes there).
fn job_dir(ctx: &Ctx, job: u64) -> std::io::Result<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let dir = ctx.layout.inbox().join(format!("runtime-{job}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755))?;
    Ok(dir)
}

/// The newest valid component for this device below the sources.
pub fn newest(ctx: &Ctx, dir: &Path) -> Option<Found> {
    newest_named(ctx, dir, "")
}

/// Like [`newest`]; with a `package`, only components whose small file has this name (the
/// one the Ultar Store downloaded).
pub fn newest_named(ctx: &Ctx, dir: &Path, package: &str) -> Option<Found> {
    let mut best: Option<Found> = None;
    for (i, uap) in candidates(&ctx.sources).into_iter().enumerate() {
        let named = uap.file_name().is_some_and(|n| n == package);
        if !package.is_empty() && !named {
            continue;
        }
        let Some(path) = uap.to_str() else { continue };
        let Ok(mut opened) = detect::open_source(&ctx.sources, path) else {
            continue;
        };
        let copy = dir.join(format!("{i}.uap"));
        if copy_limited(&mut opened.file, &copy, MAX_UAP).is_err() {
            let _ = std::fs::remove_file(&copy);
            continue;
        }
        let signed = ultar_pkg::verify_signed(&copy, &ctx.trusted);
        let _ = std::fs::remove_file(&copy);
        let Ok(signed) = signed else { continue };
        let Some(manifest) = Manifest::parse(&signed.bytes, std::env::consts::ARCH) else {
            continue;
        };
        let newer = best
            .as_ref()
            .is_none_or(|b| version_key(&manifest.version) > version_key(&b.manifest.version));
        if newer {
            best = Some(Found {
                uap,
                manifest,
                signer: signed.key_name,
            });
        }
    }
    best
}

/// Copies the archive of `found` to `to` while counting its SHA-256; fine when the copy
/// has the signed size and digest.
fn fetch(ctx: &Ctx, found: &Found, to: &Path, progress: &dyn Fn(Step, u8)) -> Result<(), Failure> {
    use std::os::unix::fs::OpenOptionsExt;
    let part = &found.manifest.component;
    let archive = found
        .uap
        .parent()
        .map(|p| p.join(&part.archive))
        .ok_or(Failure::Damaged)?;
    let path = archive.to_str().ok_or(Failure::Damaged)?;
    let mut opened = detect::open_source(&ctx.sources, path).map_err(|_| Failure::Damaged)?;
    if opened.size != part.size {
        return Err(Failure::Damaged);
    }
    let mut out = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .open(to)
        .map_err(|_| Failure::Internal)?;
    // readable for the unpacking cell whatever the service's umask (077 left 0600: the cell's
    // root counts as nobody outside its own mounts and could not open the archive, G1 18.12.2026)
    open_to_cells(&out).map_err(|_| Failure::Internal)?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let (mut done, mut shown) = (0u64, 0u8);
    loop {
        let n = opened.file.read(&mut buf).map_err(|_| Failure::Damaged)?;
        if n == 0 {
            break;
        }
        done += n as u64;
        if done > part.size {
            return Err(Failure::Damaged);
        }
        hash.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(|_| Failure::Space)?;
        let percent = 10 + (done * 20 / part.size.max(1)) as u8;
        if percent != shown {
            shown = percent;
            progress(Step::Prepare, percent);
        }
    }
    out.sync_all().map_err(|_| Failure::Space)?;
    let digest: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    (done == part.size && digest.eq_ignore_ascii_case(&part.sha256))
        .then_some(())
        .ok_or(Failure::Damaged)
}

/// Free bytes where the service keeps the area.
fn free(root: &Path) -> u64 {
    rustix::fs::statvfs(root).map_or(0, |s| s.f_bavail.saturating_mul(s.f_frsize))
}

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

/// What [`update`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Updated {
    /// The new area is in place (its version).
    Installed(String),
    /// The area is already this version or newer.
    Unchanged,
    /// The administrator did not confirm.
    Cancelled,
}

/// The confirmation text.
fn confirm_text(found: &Found) -> Text {
    let part = &found.manifest.component;
    Text {
        key: if !part.android.is_empty() {
            "foreign.confirm.runtime.android"
        } else if choose::has_windows(part) {
            "foreign.confirm.runtime.windows"
        } else {
            "foreign.confirm.runtime"
        }
        .into(),
        args: vec![
            TextArg::Verbatim(found.manifest.version.clone()),
            TextArg::Verbatim(found.signer.chars().take(64).collect()),
        ],
    }
}

/// Who asked for an update and for what.
#[derive(Clone, Debug)]
pub struct Request {
    /// The caller's bus identity (named in the system dialog).
    pub caller: String,
    /// The small file the caller means (`RuntimeUpdate::package`); empty: the newest.
    pub package: String,
    /// Programs of the person live in the area.
    pub holds_apps: bool,
}

/// Installs or replaces the Linux area from a component below the sources (on a worker
/// thread).
pub fn update(ctx: &Ctx, client: &Client, job: u64, req: &Request) -> Result<Updated, Failure> {
    jobs::step(client, job, Step::Prepare, 2, Vec::new());
    let dir = job_dir(ctx, job).map_err(|_| Failure::Internal)?;
    let result = update_in(ctx, client, job, req, &dir);
    let _ = std::fs::remove_dir_all(&dir);
    result
}

fn update_in(
    ctx: &Ctx,
    client: &Client,
    job: u64,
    req: &Request,
    dir: &Path,
) -> Result<Updated, Failure> {
    let layout = &ctx.layout;
    let (caller, holds_apps) = (req.caller.as_str(), req.holds_apps);
    let installed = layout.runtime_installed();
    let from_sources = installed && req.package.is_empty();
    let found = match newest_named(ctx, dir, &req.package) {
        Some(found) => found,
        None if from_sources => return upgrade(ctx, client, job, caller),
        // no component on a drive or in the areas: it comes from the Store (network)
        None => return Err(Failure::Network),
    };
    let area = installed.then(|| choose::Area {
        version: layout.runtime_version(),
        windows: layout.windows_installed(),
        android: layout.android_installed(),
    });
    match choose::decide(area.as_ref(), &found.manifest, !req.package.is_empty()) {
        choose::Decision::Install if installed && holds_apps && from_sources => {
            return upgrade(ctx, client, job, caller);
        }
        choose::Decision::Install => {}
        choose::Decision::Unchanged if from_sources => return upgrade(ctx, client, job, caller),
        choose::Decision::Unchanged => return Ok(Updated::Unchanged),
        // a part of the area the person uses would be gone
        choose::Decision::Loses => return Err(Failure::Refused),
    }
    if installed && holds_apps {
        return Err(Failure::Refused);
    }
    let part = &found.manifest.component;
    let needed = part
        .size
        .saturating_add(part.unpacked)
        .saturating_add(SPARE);
    if free(&layout.root) < needed {
        return Err(Failure::Space);
    }
    jobs::step(client, job, Step::Confirm, 5, Vec::new());
    if !jobs::confirm(client, caller, confirm_text(&found))? {
        return Ok(Updated::Cancelled);
    }
    let progress = |step, percent| jobs::step(client, job, step, percent, Vec::new());
    put_in_place(ctx, &found, dir, &progress).map(Updated::Installed)
}

/// The packages of the installed area from its signed sources, after an administrator confirmed.
fn upgrade(ctx: &Ctx, client: &Client, job: u64, caller: &str) -> Result<Updated, Failure> {
    let area = ctx.layout.runtime();
    let apt = Apt::of(ctx, &area, None);
    // nobody is asked for what cannot be done here
    if !apt.has_network() {
        return Err(Failure::Network);
    }
    if free(&ctx.layout.root) < SPARE {
        return Err(Failure::Space);
    }
    jobs::step(client, job, Step::Confirm, 5, Vec::new());
    let text = Text {
        key: "foreign.confirm.update".into(),
        args: Vec::new(),
    };
    if !jobs::confirm(client, caller, text)? {
        return Ok(Updated::Cancelled);
    }
    jobs::step(client, job, Step::Install, 20, Vec::new());
    let percent = |p| jobs::step(client, job, Step::Install, p, Vec::new());
    Ok(match apt.with_sources(&UPGRADE, true, &percent)? {
        0 => Updated::Unchanged,
        _ => Updated::Installed(ctx.layout.runtime_version()),
    })
}

/// Copies, checks and unpacks the archive of `found` (the administrator confirmed) and puts
/// the new area in place of the old one; `dir`: an inbox directory of the job.
pub fn put_in_place(
    ctx: &Ctx,
    found: &Found,
    dir: &Path,
    progress: &dyn Fn(Step, u8),
) -> Result<String, Failure> {
    let layout = &ctx.layout;
    let part = &found.manifest.component;
    let archive = dir.join("runtime.tar.gz");
    let _ = std::fs::remove_file(&archive);
    if let Err(failure) = fetch(ctx, found, &archive, progress) {
        let _ = std::fs::remove_file(&archive);
        return Err(failure);
    }
    progress(Step::Install, 35);
    let new = layout.root.join("linux.new");
    clear(ctx, &new)?;
    std::fs::create_dir(&new).map_err(|_| Failure::Internal)?;
    // the cell's root unpacks into it (the service's umask would leave 0700)
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755))
            .map_err(|_| Failure::Internal)?;
    }
    let cell = CellJob {
        mode: Mode::Unpack,
        runtime: new.clone(),
        inbox: Some(dir.to_owned()),
        net: false,
        program: vec![format!("{INBOX_IN_CELL}/runtime.tar.gz")],
    };
    let unpacked = cellrun::run(&ctx.helper, &cell, UNPACK_LIMIT);
    let _ = std::fs::remove_file(&archive);
    let fresh = area_ok(&new);
    let ok = matches!(unpacked, Ok(ref r) if r.code == Some(0))
        && fresh
        && field_in(&new, "version") == found.manifest.version
        && field_in(&new, "components") == part.components
        && field_in(&new, "android") == part.android;
    if !ok {
        refused(&unpacked, fresh, &new);
        let _ = clear(ctx, &new);
        return Err(Failure::Damaged);
    }
    progress(Step::Install, 95);
    let current = layout.runtime();
    let old = layout.root.join("linux.old");
    if std::fs::symlink_metadata(&current).is_ok() {
        clear(ctx, &old)?;
        std::fs::rename(&current, &old).map_err(|_| Failure::Internal)?;
    }
    std::fs::rename(&new, &current).map_err(|_| Failure::Internal)?;
    Ok(found.manifest.version.clone())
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

/// Whether `path` (an entry of an archive) is unpacked: relative, normal, not the
/// root itself, not inside a directory a cell mounts.
pub fn entry_ok(path: &Path) -> bool {
    use std::path::Component;
    let mut parts = Vec::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::Normal(p) => parts.push(p.to_string_lossy().into_owned()),
            _ => return false,
        }
    }
    match parts.as_slice() {
        [] => false,
        [first, _, ..] if MOUNTED.contains(&first.as_str()) => false,
        _ => true,
    }
}

/// Unpacks the gzip'ed tar `archive` into `into` (in the unpacking cell: `/`). Owners are
/// kept when `owners` (root of the cell with `cell_chown`); device nodes, fifos and
/// sockets are left out; set-id bits are taken away.
pub fn unpack(archive: &Path, into: &Path, owners: bool) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let file = std::fs::File::open(archive)?;
    let gz = flate2::read::GzDecoder::new(std::io::BufReader::with_capacity(1 << 20, file));
    let mut ar = tar::Archive::new(gz);
    ar.set_preserve_permissions(true);
    ar.set_preserve_ownerships(owners);
    ar.set_preserve_mtime(true);
    ar.set_unpack_xattrs(false);
    if owners {
        // the area's root belongs to root, as every directory in it
        rustix::fs::chown(
            into,
            Some(rustix::fs::Uid::ROOT),
            Some(rustix::fs::Gid::ROOT),
        )?;
    }
    for entry in ar.entries()? {
        let mut e = entry?;
        let kind = e.header().entry_type();
        if !(kind.is_file() || kind.is_dir() || kind.is_symlink() || kind.is_hard_link()) {
            continue;
        }
        let path = e.path()?.into_owned();
        if !entry_ok(&path) {
            continue;
        }
        if !e.unpack_in(into)? {
            return Err(std::io::Error::from(std::io::ErrorKind::InvalidData));
        }
        if kind.is_file() {
            let at = into.join(&path);
            let mode = std::fs::symlink_metadata(&at)?.permissions().mode();
            if mode & 0o6000 != 0 {
                std::fs::set_permissions(&at, std::fs::Permissions::from_mode(mode & 0o1777))?;
            }
        }
    }
    Ok(())
}

/// Empties `dir` (in the cell that clears an area: `/`).
pub fn empty(dir: &Path) -> std::io::Result<()> {
    for e in std::fs::read_dir(dir)? {
        let e = e?;
        if e.file_type()?.is_dir() {
            std::fs::remove_dir_all(e.path())?;
        } else {
            std::fs::remove_file(e.path())?;
        }
    }
    Ok(())
}

/// Removes what an earlier replacement left aside (at the service's start, before an app
/// of the old area can run).
pub fn tidy(ctx: &Ctx) {
    for name in ["linux.old", "linux.new"] {
        let _ = clear(ctx, &ctx.layout.root.join(name));
    }
}

pub mod choose;
#[cfg(test)]
mod tests;
