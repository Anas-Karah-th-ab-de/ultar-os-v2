//! Packing items into a `.zip` (moved out of `archive.rs`): folders with everything in them,
//! links left out, written to a hidden part file that becomes the archive only when whole.

use super::archive::{CHUNK, MAX_ENTRIES, ZIP_LARGE};
use super::copy::{Job, Report};
use super::{free_name, Fs, FsError, Kind, Loc, MAX_DEPTH};
use std::io::{Read, Seek, Write};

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
