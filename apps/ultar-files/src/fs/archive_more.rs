//! More of the archives: the packed tar forms (gzip, xz, zstd, bzip2), 7z, and looking into an
//! archive without unpacking it. All decoders are pure Rust and bounded: an archive is hostile
//! input (the same rules as `archive`: checked names, no links, bounded entries and bytes).

use super::archive::{format_of, note, parts_of, Format, Unpack};
use super::volumes::Source;
use super::{Fs, FsError, Loc};
use sevenz_rust2::EntryDecision;
use std::io::{BufReader, Read, Seek};

/// Memory a decoder may take for its dictionary (KiB): 7z and xz archives name their own.
const DECODER_KB: u32 = 192 * 1024;
/// Most unpacked bytes a look into a packed tar reads before it stops (its entries are only
/// known by reading through it).
const LOOK_BYTES: u64 = 256 << 20;
/// Most entries a look into an archive lists.
pub const MAX_LISTED: usize = 2000;

/// The tar stream inside a packed tar file.
pub(super) fn unpacked<'a>(
    format: Format,
    input: impl Read + 'a,
) -> Result<Box<dyn Read + 'a>, FsError> {
    Ok(match format {
        Format::Tar => Box::new(input),
        Format::TarGz => Box::new(flate2::read::GzDecoder::new(input)),
        Format::TarXz => {
            let input = BufReader::new(input);
            Box::new(lzma_rust2::XzReader::new_mem_limit(input, true, DECODER_KB))
        }
        // (one frame or many)
        Format::TarZst => Box::new(super::zst::Unpacked::new(input)),
        // (several streams in a row, as parallel packers write them, are one file)
        Format::TarBz2 => Box::new(bzip2::read::MultiBzDecoder::new(input)),
        Format::Zip | Format::SevenZ | Format::Rar => return Err(FsError::BadRecord),
    })
}

fn reader<R: Read + Seek>(
    input: R,
    password: Option<&str>,
) -> Result<sevenz_rust2::ArchiveReader<R>, FsError> {
    // without the right password: an archive whose list is locked too, or one that is none
    let password = password.map_or(
        sevenz_rust2::Password::empty(),
        sevenz_rust2::Password::from,
    );
    sevenz_rust2::ArchiveReader::new_with_memory_limit(input, password, DECODER_KB as usize)
        .map_err(|_| FsError::BadRecord)
}

/// Unpacks a 7z archive.
pub(super) fn un7z(
    unpack: &mut Unpack<'_, '_>,
    input: impl Read + Seek,
    password: Option<&str>,
    failed: &mut Vec<FsError>,
) -> Result<(), FsError> {
    let mut archive = reader(input, password).map_err(|e| match e {
        // the list itself is locked and did not open with the given password
        FsError::BadRecord if password.is_some() => FsError::WrongPassword,
        e => e,
    })?;
    let mut end = Ok(());
    let walked = archive.for_each_entries_with_decision(|entry, data| {
        let one = unpack.entry().and_then(|()| {
            let parts = parts_of(entry.name().as_bytes());
            let date = super::dates::of_7z(entry);
            let one = parts.and_then(|parts| {
                if entry.is_directory() {
                    unpack.made(&parts, date)
                } else if entry.is_anti_item() {
                    Err(FsError::Link)
                } else {
                    unpack.file(&parts, date, data)
                }
            });
            note(one, failed)
        });
        // cancelled, full, or a bound reached: nothing after it is tried, or it would hide that
        end = one;
        Ok(match end {
            Ok(()) => EntryDecision::Continue,
            Err(_) => EntryDecision::Stop,
        })
    });
    end?;
    walked.map_err(|e| match e {
        // a password was given and the content does not open with it
        sevenz_rust2::Error::MaybeBadPassword(_) if password.is_some() => FsError::WrongPassword,
        _ => FsError::BadRecord,
    })
}

/// Whether `archive` needs a password to be unpacked: a zip with a locked entry, or a 7z
/// archive whose list or first file cannot be read without one. Other formats have none.
pub fn locked(fs: &Fs, archive: &Loc) -> bool {
    let Some((format, _)) = archive.name().and_then(format_of) else {
        return false;
    };
    let Ok(file) = Source::open(fs, archive) else {
        return false;
    };
    match format {
        Format::Zip => zip::ZipArchive::new(file).is_ok_and(|mut zip| {
            (0..zip.len().min(MAX_LISTED))
                .any(|i| zip.by_index_raw(i).is_ok_and(|entry| entry.encrypted()))
        }),
        Format::SevenZ => {
            use sevenz_rust2::Error::{MaybeBadPassword, PasswordRequired};
            let needs =
                |e: &sevenz_rust2::Error| matches!(e, PasswordRequired | MaybeBadPassword(_));
            let password = sevenz_rust2::Password::empty();
            match sevenz_rust2::ArchiveReader::new_with_memory_limit(
                file,
                password,
                DECODER_KB as usize,
            ) {
                Err(e) => needs(&e),
                // reading the first file's start shows whether the content is locked
                Ok(mut archive) => archive
                    .for_each_entries_with_decision(|_, data| {
                        let mut byte = [0u8; 1];
                        let read = data.read(&mut byte).map(|_| EntryDecision::Stop);
                        read.map_err(Into::into)
                    })
                    .is_err_and(|e| needs(&e)),
            }
        }
        Format::Rar => {
            let set = super::rar_set::of(fs, archive);
            let file = file.into_file();
            file.is_some_and(|f| super::rar::locked(f, set))
        }
        _ => false,
    }
}

/// One entry of an archive, as a look into it shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    /// Its path inside the archive, as the archive says (shown, never opened).
    pub path: String,
    /// Unpacked size in bytes (0 for a folder).
    pub size: u64,
    /// A folder.
    pub folder: bool,
}

/// What a look into an archive found.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Listing {
    /// The first entries, at most [`MAX_LISTED`].
    pub entries: Vec<Listed>,
    /// The archive has more entries than listed.
    pub more: bool,
}

impl Listing {
    /// Takes one entry; `false` when the list is full (the walk can end).
    pub(super) fn take(&mut self, path: &[u8], size: u64, folder: bool) -> bool {
        if self.entries.len() >= MAX_LISTED {
            self.more = true;
            return false;
        }
        // control characters of a hostile name never reach the screen
        let path: String = String::from_utf8_lossy(path)
            .chars()
            .filter(|c| !c.is_control())
            .take(512)
            .collect();
        self.entries.push(Listed { path, size, folder });
        true
    }
}

/// The entries of `archive` without unpacking anything. A packed tar is read from its start
/// until the list is full; zip and 7z name their entries in a table.
pub fn list(fs: &Fs, archive: &Loc) -> Result<Listing, FsError> {
    let (format, _) = archive
        .name()
        .and_then(format_of)
        .ok_or(FsError::BadRecord)?;
    let file = Source::open(fs, archive)?;
    let mut out = Listing::default();
    match format {
        Format::Zip => {
            let mut zip = zip::ZipArchive::new(file).map_err(|_| FsError::BadRecord)?;
            for index in 0..zip.len() {
                let Ok(entry) = zip.by_index_raw(index) else {
                    continue;
                };
                if !out.take(entry.name_raw(), entry.size(), entry.is_dir()) {
                    break;
                }
            }
        }
        Format::Rar => {
            let file = file.into_file().ok_or(FsError::BadRecord)?;
            return super::rar::list(file, super::rar_set::of(fs, archive));
        }
        Format::SevenZ => {
            let archive = reader(file, None)?;
            for entry in &archive.archive().files {
                if !out.take(entry.name().as_bytes(), entry.size(), entry.is_directory()) {
                    break;
                }
            }
        }
        packed => {
            let mut tar = tar::Archive::new(unpacked(packed, file)?.take(LOOK_BYTES));
            for entry in tar.entries().map_err(|_| FsError::BadRecord)? {
                let Ok(entry) = entry else {
                    // the budget ended inside the archive (or it is damaged from here on):
                    // what was read so far is shown; an archive with nothing readable is none
                    out.more = !out.entries.is_empty();
                    if out.entries.is_empty() {
                        return Err(FsError::BadRecord);
                    }
                    break;
                };
                let folder = entry.header().entry_type().is_dir();
                if !out.take(&entry.path_bytes(), entry.size(), folder) {
                    break;
                }
            }
        }
    }
    Ok(out)
}
