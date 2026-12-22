//! Taking one file out of an archive (OFFEN 9.8b): the same walk as unpacking (`archive`), with
//! every entry but the wanted one read past and nothing but that file written.

use super::archive::{format_of, parts_of, walk, Format, Only, Unpack};
use super::copy::{Job, Report};
use super::{Fs, FsError, Loc};

/// The archive's format, the entry's names and the folder the file lands in.
fn wanted(
    fs: &Fs,
    archive: &Loc,
    path: &str,
) -> Result<(Format, Vec<String>, Loc, std::fs::File), FsError> {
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
    extract_one_into(job, fs, archive, path, password, None)
}

/// [`extract_one`] into the folder `into` the person chose (board ArchivePeek: the system's
/// folder choice; `None`: beside the archive).
pub fn extract_one_into(
    job: &mut Job<'_>,
    fs: &Fs,
    archive: &Loc,
    path: &str,
    password: Option<&str>,
    into: Option<&Loc>,
) -> Report {
    let mut report = Report::default();
    let (format, parts, dest, file) = match wanted(fs, archive, path) {
        Ok((format, parts, beside, file)) => (format, parts, into.cloned().unwrap_or(beside), file),
        Err(e) => {
            report.failed.push((archive.clone(), e));
            return report;
        }
    };
    job.start(file.metadata().map_or(0, |m| m.len()), 0);
    let only = Only {
        parts,
        written: None,
        failed: None,
    };
    let (mut unpack, input) = Unpack::start(job, fs, dest, file, Some(only));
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
