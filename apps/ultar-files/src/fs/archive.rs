//! Archives: unpacking `.zip`, `.tar`, `.tar.gz`/`.tgz` and `.rar` (`rar.rs`) into a new folder beside the
//! archive, and packing items into a `.zip`. An archive is hostile input: every entry name
//! is taken apart and walked one checked name at a time below the new folder (nothing can
//! land outside it), links and device entries are never created, nothing is made
//! executable, and the number of entries and the unpacked size are bounded (a small archive
//! cannot fill the disk unnoticed).

use super::copy::{Job, Report};
use super::{free_name, Fs, FsError, Kind, Loc, MAX_DEPTH};
use std::cell::Cell;
use std::io::{Read, Seek, SeekFrom, Write};
use std::rc::Rc;

/// Most entries unpacked from or packed into one archive.
pub const MAX_ENTRIES: u64 = 200_000;
/// Most bytes one archive may unpack to.
pub const MAX_UNPACKED: u64 = 64 << 30;
/// Read and write buffer.
const CHUNK: usize = 256 * 1024;
/// Entries of this size and more need the large-file form of the zip format.
const ZIP_LARGE: u64 = 0xFFFF_0000;

/// The archive formats Files unpacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// `.zip`.
    Zip,
    /// `.tar`.
    Tar,
    /// `.tar.gz`, `.tgz`.
    TarGz,
    /// `.tar.xz`, `.txz`.
    TarXz,
    /// `.tar.zst`, `.tzst`.
    TarZst,
    /// `.tar.bz2`, `.tbz2`, `.tbz`.
    TarBz2,
    /// `.7z`.
    SevenZ,
    /// `.rar` (RAR 1.5 to 7), read by `ultar-unrar` in a process without rights (`fs/rar.rs`).
    Rar,
}

/// The endings of [`Format`], longest first.
const ENDINGS: [(&str, Format); 13] = [
    (".tar.bz2", Format::TarBz2),
    (".tar.zst", Format::TarZst),
    (".tar.xz", Format::TarXz),
    (".tbz2", Format::TarBz2),
    (".tzst", Format::TarZst),
    (".tbz", Format::TarBz2),
    (".txz", Format::TarXz),
    (".7z", Format::SevenZ),
    (".tar.gz", Format::TarGz),
    (".tgz", Format::TarGz),
    (".tar", Format::Tar),
    (".zip", Format::Zip),
    (".rar", Format::Rar),
];

/// The format a file name says, with the name without that ending (the new folder's name).
pub fn format_of(name: &str) -> Option<(Format, &str)> {
    let lower = name.to_lowercase();
    ENDINGS.iter().find_map(|(end, format)| {
        let stem = name.len().checked_sub(end.len())?;
        (stem > 0 && lower.ends_with(end) && name.is_char_boundary(stem))
            .then(|| (*format, &name[..stem]))
    })
}

/// The names of an entry's path below the new folder. Empty parts and `.` are dropped (a
/// leading `/` only makes the path start at the new folder); `..` or a name Files would not
/// make itself refuses the entry.
pub(super) fn parts_of(path: &[u8]) -> Result<Vec<String>, FsError> {
    let text = std::str::from_utf8(path).map_err(|_| FsError::BadName)?;
    let mut parts = Vec::new();
    for part in text.split('/') {
        match part {
            "" | "." => {}
            ".." => return Err(FsError::BadName),
            name => {
                super::check_name(name)?;
                parts.push(name.to_owned());
            }
        }
    }
    // an entry nested too deep is left out like one with a bad name
    if parts.len() > MAX_DEPTH {
        return Err(FsError::BadName);
    }
    Ok(parts)
}

/// Counts what is read from the archive, for the progress.
pub(super) struct Counted<R> {
    pub(super) inner: R,
    pub(super) read: Rc<Cell<u64>>,
}

impl<R: Read> Read for Counted<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.read.set(self.read.get().saturating_add(n as u64));
        Ok(n)
    }
}

impl<R: Seek> Seek for Counted<R> {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.inner.seek(pos)
    }
}

/// One unpacking: where it writes and what it may still use.
pub(super) struct Unpack<'a, 'j> {
    job: &'a mut Job<'j>,
    fs: &'a Fs,
    dest: Loc,
    read: Rc<Cell<u64>>,
    seen: u64,
    entries: u64,
    bytes: u64,
    /// Only this one entry is wanted ([`extract_one`]): it lands in `dest` itself under a free
    /// name, every other entry is read past, and the walk ends once it is written.
    only: Option<Only>,
}

/// The one entry an [`extract_one`] looks for.
struct Only {
    parts: Vec<String>,
    /// Where it was written.
    written: Option<Loc>,
    /// Why writing it failed.
    failed: Option<FsError>,
}

impl Unpack<'_, '_> {
    /// One more entry (the bound on their number), and the archive bytes read so far.
    pub(super) fn entry(&mut self) -> Result<(), FsError> {
        // the one wanted entry is out: the rest of the archive is not read
        // ([`extract_one`] tells this end from a cancel by `written`)
        if self.only.as_ref().is_some_and(|o| o.written.is_some()) {
            return Err(FsError::Cancelled);
        }
        self.job.check()?;
        self.entries += 1;
        if self.entries > MAX_ENTRIES {
            return Err(FsError::TooDeep);
        }
        self.progress();
        Ok(())
    }

    /// Whether the person cancelled (looked at while a reader waits).
    pub(super) fn cancelled(&mut self) -> bool {
        self.job.check().is_err()
    }

    /// `n` more archive bytes were read elsewhere (the RAR unpacker reads the archive itself).
    pub(super) fn read_more(&mut self, n: u64) {
        self.read.set(self.read.get().saturating_add(n));
    }

    fn progress(&mut self) {
        let now = self.read.get();
        self.job.tick(now.saturating_sub(self.seen), 0);
        self.seen = now;
    }

    /// The folder `parts` below the new folder, made where it is missing. Something else of
    /// that name (a file an earlier entry made) refuses the entry.
    pub(super) fn folder(&mut self, parts: &[String]) -> Result<Loc, FsError> {
        if self.only.is_some() {
            // one file is taken out: no folder of the archive is made
            return Ok(self.dest.clone());
        }
        let mut loc = self.dest.clone();
        for part in parts {
            loc = loc.child(part)?;
            match self.fs.stat(&loc) {
                Ok(e) if e.kind == Kind::Folder => {}
                Ok(_) => return Err(FsError::Exists),
                Err(FsError::NotFound) => self.fs.mkdir(&loc)?,
                Err(e) => return Err(e),
            }
        }
        Ok(loc)
    }

    /// Writes the file `parts` from `input`; a file that fails leaves nothing behind.
    pub(super) fn file(&mut self, parts: &[String], input: &mut dyn Read) -> Result<(), FsError> {
        let Some((name, folders)) = parts.split_last() else {
            return Err(FsError::BadName);
        };
        let loc = match &self.only {
            Some(only) if only.parts.as_slice() != parts => return self.pass(input),
            // the wanted entry: beside the archive, under a name not taken yet
            Some(_) => {
                let dest = self.dest.clone();
                let taken = |n: &str| dest.child(n).map_or(true, |l| self.fs.exists(&l));
                let free = free_name(name, taken).ok_or(FsError::Exists)?;
                dest.child(&free)?
            }
            None => self.folder(folders)?.child(name)?,
        };
        let (dir, name) = self.fs.parent(&loc)?;
        let mut output = Fs::create_in(&dir, &name, 0o644)?;
        let result = self.pump(input, &mut output);
        match (&result, &mut self.only) {
            (Err(e), only) => {
                drop(output);
                let _ = self.fs.remove_one(&loc, false);
                if let Some(only) = only {
                    only.failed = Some(*e);
                }
            }
            (Ok(()), Some(only)) => only.written = Some(loc),
            (Ok(()), None) => {}
        }
        result
    }

    /// Reads past an entry that is not wanted (the stream formats know the next entry only
    /// behind this one's data).
    fn pass(&mut self, input: &mut dyn Read) -> Result<(), FsError> {
        let mut buf = vec![0u8; CHUNK];
        loop {
            self.job.check()?;
            if input.read(&mut buf).map_err(|e| FsError::from_io(&e))? == 0 {
                return Ok(());
            }
            self.progress();
        }
    }

    fn pump(&mut self, input: &mut dyn Read, output: &mut std::fs::File) -> Result<(), FsError> {
        let mut buf = vec![0u8; CHUNK];
        loop {
            self.job.check()?;
            let n = input.read(&mut buf).map_err(|e| FsError::from_io(&e))?;
            if n == 0 {
                return Ok(());
            }
            self.bytes = self.bytes.saturating_add(n as u64);
            if self.bytes > MAX_UNPACKED {
                return Err(FsError::NoSpace);
            }
            output
                .write_all(&buf[..n])
                .map_err(|e| FsError::from_io(&e))?;
            self.progress();
        }
    }
}

/// An entry that could not be unpacked: the archive goes on with the next one, except when
/// the person cancelled, the disk is full or the bounds are reached.
fn ends_all(e: FsError) -> bool {
    matches!(
        e,
        FsError::Cancelled | FsError::NoSpace | FsError::TooDeep | FsError::Permission
    )
}

/// Opens `archive` and makes the folder it unpacks into: beside it, named like the archive
/// without its ending (a taken name gets a number).
fn new_folder(fs: &Fs, archive: &Loc) -> Result<(Format, Loc, std::fs::File, u64), FsError> {
    let (format, stem) = archive
        .name()
        .and_then(format_of)
        .ok_or(FsError::BadRecord)?;
    // the parts of a RAR set unpack into one folder named after the set
    let stem = match format {
        Format::Rar => super::rar_set::folder_stem(stem),
        _ => stem,
    };
    let parent = archive.parent().ok_or(FsError::BadName)?;
    let taken = |n: &str| parent.child(n).map_or(true, |l| fs.exists(&l));
    let name = free_name(stem, taken).ok_or(FsError::Exists)?;
    let dest = parent.child(&name)?;
    let file = fs.open_read(archive)?;
    let size = file.metadata().map_or(0, |m| m.len());
    fs.mkdir(&dest)?;
    Ok((format, dest, file, size))
}

/// Unpacks `archive` into a new folder beside it, named like the archive without its
/// ending. `done` names the archive and the new folder (undo moves that folder to the
/// trash); `failed` lists the archive once per entry that was left out, with the reason.
pub fn extract(job: &mut Job<'_>, fs: &Fs, archive: &Loc) -> Report {
    extract_with(job, fs, archive, None)
}

/// As [`extract`], with the password of a locked zip or 7z archive. A wrong password leaves
/// its entries out (they cannot be read) and, when nothing could be read, no folder behind.
pub fn extract_with(job: &mut Job<'_>, fs: &Fs, archive: &Loc, password: Option<&str>) -> Report {
    let mut report = Report::default();
    let (format, dest, file, size) = match new_folder(fs, archive) {
        Ok(made) => made,
        Err(e) => {
            report.failed.push((archive.clone(), e));
            return report;
        }
    };
    job.start(size, 0);
    let read = Rc::new(Cell::new(0));
    let input = Counted {
        inner: file,
        read: read.clone(),
    };
    let mut unpack = Unpack {
        job,
        fs,
        dest: dest.clone(),
        read,
        seen: 0,
        entries: 0,
        bytes: 0,
        only: None,
    };
    let mut failed = Vec::new();
    let end = walk(
        &mut unpack,
        format,
        fs,
        archive,
        input,
        password,
        &mut failed,
    );
    // an archive of which nothing could be read (damaged, or locked without the right
    // password) leaves no empty folder behind
    let unread = end.is_err() || !failed.is_empty();
    let nothing = unread && fs.list(&dest).is_ok_and(|l| l.is_empty());
    if nothing {
        let _ = fs.remove_one(&dest, true);
    } else {
        report.done.push((archive.clone(), dest));
    }
    report
        .failed
        .extend(failed.into_iter().map(|e| (archive.clone(), e)));
    match end {
        Ok(()) => {}
        Err(FsError::Cancelled) => report.cancelled = true,
        Err(e) => report.failed.push((archive.clone(), e)),
    }
    report
}

/// Walks `archive` of `format` through `unpack`.
fn walk(
    unpack: &mut Unpack<'_, '_>,
    format: Format,
    fs: &Fs,
    archive: &Loc,
    input: Counted<std::fs::File>,
    password: Option<&str>,
    failed: &mut Vec<FsError>,
) -> Result<(), FsError> {
    match format {
        Format::Zip => unzip(unpack, input, password, failed),
        Format::Tar => untar(unpack, input, failed),
        Format::SevenZ => super::archive_more::un7z(unpack, input, password, failed),
        Format::Rar => {
            let set = super::rar_set::of(fs, archive);
            super::rar::unrar(unpack, input.inner, set, password, failed)
        }
        packed => match super::archive_more::unpacked(packed, input) {
            Ok(mut plain) => untar(unpack, &mut plain, failed),
            Err(e) => Err(e),
        },
    }
}

/// Takes the one file `path` (as a look into the archive lists it,
/// [`super::archive_more::Listed::path`]) out of `archive`: it lands beside the archive under
/// its own name (a taken name gets a number); nothing else is written. `done` names the
/// archive and the new file (undo moves it to the trash). A path that is no file of the
/// archive (missing, a folder, a link) fails with [`FsError::NotFound`], a path that points
/// outside with [`FsError::BadName`], a wrong password with [`FsError::WrongPassword`].
pub fn extract_one(
    job: &mut Job<'_>,
    fs: &Fs,
    archive: &Loc,
    path: &str,
    password: Option<&str>,
) -> Report {
    let mut report = Report::default();
    let made = (|| {
        let (format, _) = archive
            .name()
            .and_then(format_of)
            .ok_or(FsError::BadRecord)?;
        let parts = parts_of(path.as_bytes())?;
        if parts.is_empty() {
            return Err(FsError::BadName);
        }
        let dest = archive.parent().ok_or(FsError::BadName)?;
        let file = fs.open_read(archive)?;
        Ok((format, parts, dest, file))
    })();
    let (format, parts, dest, file) = match made {
        Ok(made) => made,
        Err(e) => {
            report.failed.push((archive.clone(), e));
            return report;
        }
    };
    job.start(file.metadata().map_or(0, |m| m.len()), 0);
    let read = Rc::new(Cell::new(0));
    let input = Counted {
        inner: file,
        read: read.clone(),
    };
    let mut unpack = Unpack {
        job,
        fs,
        dest,
        read,
        seen: 0,
        entries: 0,
        bytes: 0,
        only: Some(Only {
            parts,
            written: None,
            failed: None,
        }),
    };
    // failures of other entries (a bad name, a link) do not concern the one taken out
    let mut others = Vec::new();
    let end = walk(
        &mut unpack,
        format,
        fs,
        archive,
        input,
        password,
        &mut others,
    );
    let (written, failed) = unpack.only.map_or((None, None), |o| (o.written, o.failed));
    match (written, failed, end) {
        // the end the walk was given once the file was out
        (Some(file), _, _) => report.done.push((archive.clone(), file)),
        (None, Some(e), _) => report.failed.push((archive.clone(), e)),
        (None, None, Err(FsError::Cancelled)) => report.cancelled = true,
        (None, None, Err(e)) => report.failed.push((archive.clone(), e)),
        // read through: no file of that path (a locked one counts as unreadable)
        (None, None, Ok(())) => {
            let e = if others.contains(&FsError::WrongPassword) {
                FsError::WrongPassword
            } else {
                FsError::NotFound
            };
            report.failed.push((archive.clone(), e));
        }
    }
    report
}

/// Keeps a failed entry as a failure and goes on, or ends the unpacking.
pub(super) fn note(result: Result<(), FsError>, failed: &mut Vec<FsError>) -> Result<(), FsError> {
    match result {
        Err(e) if ends_all(e) => Err(e),
        Err(e) => {
            failed.push(e);
            Ok(())
        }
        Ok(()) => Ok(()),
    }
}

fn unzip(
    unpack: &mut Unpack<'_, '_>,
    input: impl Read + Seek,
    password: Option<&str>,
    failed: &mut Vec<FsError>,
) -> Result<(), FsError> {
    let mut zip = zip::ZipArchive::new(input).map_err(|_| FsError::BadRecord)?;
    for index in 0..zip.len() {
        unpack.entry()?;
        let one = (|| {
            // an encrypted or damaged entry
            let entry = match password {
                Some(p) => zip.by_index_decrypt(index, p.as_bytes()),
                None => zip.by_index(index),
            };
            let mut entry = entry.map_err(|e| match e {
                zip::result::ZipError::InvalidPassword => FsError::WrongPassword,
                _ => FsError::BadRecord,
            })?;
            let parts = parts_of(entry.name_raw())?;
            if entry.is_dir() {
                return unpack.folder(&parts).map(|_| ());
            }
            if entry.is_symlink() || !entry.is_file() {
                return Err(FsError::Link);
            }
            unpack.file(&parts, &mut entry)
        })();
        note(one, failed)?;
    }
    Ok(())
}

fn untar(
    unpack: &mut Unpack<'_, '_>,
    input: impl Read,
    failed: &mut Vec<FsError>,
) -> Result<(), FsError> {
    let mut tar = tar::Archive::new(input);
    let entries = tar.entries().map_err(|_| FsError::BadRecord)?;
    for entry in entries {
        unpack.entry()?;
        // a damaged header: nothing after it can be trusted
        let mut entry = entry.map_err(|_| FsError::BadRecord)?;
        let one = (|| {
            let kind = entry.header().entry_type();
            // extended headers describe the next entry; the reader applies them itself
            if kind.is_pax_global_extensions() || kind.is_pax_local_extensions() {
                return Ok(());
            }
            let parts = parts_of(&entry.path_bytes())?;
            if kind.is_dir() {
                return unpack.folder(&parts).map(|_| ());
            }
            if !kind.is_file() {
                // links (symbolic and hard), devices, pipes: never made
                return Err(FsError::Link);
            }
            unpack.file(&parts, &mut entry)
        })();
        note(one, failed)?;
    }
    Ok(())
}

/// One packing: the zip being written and what it holds so far.
struct Pack<'a, 'j, W: Write + Seek> {
    job: &'a mut Job<'j>,
    fs: &'a Fs,
    zip: zip::ZipWriter<W>,
    entries: u64,
}

impl<W: Write + Seek> Pack<'_, '_, W> {
    fn options(size: u64) -> zip::write::SimpleFileOptions {
        zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .unix_permissions(0o644)
            .large_file(size >= ZIP_LARGE)
    }

    /// Adds `loc` as `path` (folders with everything in them; links are left out).
    fn add(&mut self, loc: &Loc, path: &str, depth: usize) -> Result<(), FsError> {
        self.job.check()?;
        self.entries += 1;
        if depth > MAX_DEPTH || self.entries > MAX_ENTRIES {
            return Err(FsError::TooDeep);
        }
        let entry = self.fs.stat(loc)?;
        let bad = |_| FsError::Io;
        match entry.kind {
            Kind::Folder => {
                self.zip
                    .add_directory(format!("{path}/"), Self::options(0))
                    .map_err(bad)?;
                self.job.tick(0, 1);
                for child in self.fs.list(loc)? {
                    let inner = format!("{path}/{}", child.name);
                    self.add(&loc.child(&child.name)?, &inner, depth + 1)?;
                }
                Ok(())
            }
            Kind::File => {
                let mut input = self.fs.open_read(loc)?;
                self.zip
                    .start_file(path, Self::options(entry.size))
                    .map_err(bad)?;
                let mut buf = vec![0u8; CHUNK];
                loop {
                    self.job.check()?;
                    let n = input.read(&mut buf).map_err(|e| FsError::from_io(&e))?;
                    if n == 0 {
                        break;
                    }
                    self.zip
                        .write_all(&buf[..n])
                        .map_err(|e| FsError::from_io(&e))?;
                    self.job.tick(n as u64, 0);
                }
                self.job.tick(0, 1);
                Ok(())
            }
            // a link could point anywhere, and the archive may be opened elsewhere
            Kind::Link | Kind::Other => {
                self.job.tick(0, 1);
                Ok(())
            }
        }
    }
}

/// The name of the zip for `sources`: the one item's name, else `fallback` (the folder's).
pub fn zip_name(sources: &[Loc], fallback: &str) -> String {
    let stem = match sources {
        [one] => one.name().unwrap_or(fallback),
        _ => fallback,
    };
    format!("{stem}.zip")
}

/// Packs `sources` into the new zip `name` (a free name is taken) in the folder `folder`.
/// Written beside it as a part file and renamed when complete; a failure or a cancel leaves
/// nothing. `done` names the first source and the zip (undo moves the zip to the trash).
pub fn pack(job: &mut Job<'_>, fs: &Fs, sources: &[Loc], folder: &Loc, name: &str) -> Report {
    let mut report = Report::default();
    let Some(first) = sources.first() else {
        return report;
    };
    job.measure(sources);
    let result = (|| {
        let taken = |n: &str| folder.child(n).map_or(true, |l| fs.exists(&l));
        let name = free_name(name, taken).ok_or(FsError::Exists)?;
        let target = folder.child(&name)?;
        let part = folder.child(&format!(".{name}.part"))?;
        let dir = fs.dir(folder)?;
        let part_name = part.name().unwrap_or_default().to_owned();
        let output = Fs::create_in(&dir, &part_name, 0o644)?;
        let mut pack = Pack {
            job,
            fs,
            zip: zip::ZipWriter::new(output),
            entries: 0,
        };
        let written = sources
            .iter()
            .try_for_each(|s| {
                let path = s.name().ok_or(FsError::BadName)?.to_owned();
                pack.add(s, &path, 0)
            })
            .and_then(|()| pack.zip.finish().map_err(|_| FsError::Io))
            .and_then(|file| file.sync_all().map_err(|e| FsError::from_io(&e)))
            .and_then(|()| fs.rename(&part, &target, false));
        if written.is_err() {
            let _ = fs.remove_one(&part, false);
        }
        written.map(|()| target)
    })();
    match result {
        Ok(target) => report.done.push((first.clone(), target)),
        Err(FsError::Cancelled) => report.cancelled = true,
        Err(e) => report.failed.push((first.clone(), e)),
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_say_the_format() {
        for (name, format, stem) in [
            ("a.zip", Format::Zip, "a"),
            ("صور 2026.ZIP", Format::Zip, "صور 2026"),
            ("b.tar", Format::Tar, "b"),
            ("c.tar.gz", Format::TarGz, "c"),
            ("d.TGZ", Format::TarGz, "d"),
            ("e.v2.tar.gz", Format::TarGz, "e.v2"),
            ("f.rar", Format::Rar, "f"),
        ] {
            assert_eq!(format_of(name), Some((format, stem)), "{name}");
        }
        for name in [".zip", "a.gz", ".rar", "zip", "a.zip.txt", ""] {
            assert_eq!(format_of(name), None, "{name}");
        }
    }

    #[test]
    fn entry_paths_stay_below_the_new_folder() {
        assert_eq!(parts_of(b"a/b/c.txt").unwrap(), ["a", "b", "c.txt"]);
        assert_eq!(parts_of(b"/etc//./passwd").unwrap(), ["etc", "passwd"]);
        assert_eq!(parts_of(b"dir/").unwrap(), ["dir"]);
        assert!(parts_of(b"").unwrap().is_empty());
        for bad in [
            &b"../x"[..],
            b"a/../../x",
            b"a/b\0c",
            b"a/\xff\xfe",
            b"a/b\nc",
        ] {
            assert!(parts_of(bad).is_err(), "{bad:?}");
        }
        let deep = "d/".repeat(MAX_DEPTH + 1);
        assert_eq!(parts_of(deep.as_bytes()), Err(FsError::BadName));
    }

    #[test]
    fn the_zip_is_named_after_the_one_item_or_the_folder() {
        let docs = Loc::root(crate::fs::AreaId::Documents);
        let a = docs.child("a.txt").unwrap();
        let b = docs.child("b").unwrap();
        assert_eq!(zip_name(std::slice::from_ref(&a), "Documents"), "a.txt.zip");
        assert_eq!(zip_name(&[a, b], "Documents"), "Documents.zip");
    }
}
