//! Packing items into an archive (OFFEN-PLAN 9.8b): zip, 7z or tar.zst; the first two with a password
//! (AES-256; 7z hides the names too), each in one file or in parts ([`super::volumes`]). Folders go
//! in with everything in them, links are left out; what is written becomes the archive only when it
//! is whole, and a failure or a cancel leaves nothing.

use super::archive::{CHUNK, MAX_ENTRIES, ZIP_LARGE};
use super::copy::{Job, Report};
use super::volumes::{Volumes, FIRST};
use super::zst::Packed;
use super::{Entry, Fs, FsError, Kind, Loc, MAX_DEPTH};
use flate2::{read::DeflateEncoder, Compression};
use sevenz_rust2::encoder_options::{AesEncoderOptions, Lzma2Options};
use sevenz_rust2::{EncoderConfiguration, EncoderMethod};
use std::fs::File;
use std::io::{Error, ErrorKind, Read};
use std::os::unix::fs::FileExt;
use std::time::{Duration, SystemTime};

/// A kind of archive Files makes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PackFormat {
    /// `.zip`: every system opens it.
    #[default]
    Zip,
    /// `.7z`: the smallest, slow to make.
    SevenZ,
    /// `.tar.zst`: fast, for Linux and Ultar devices.
    TarZst,
}

impl PackFormat {
    /// Every kind, in the order of the question.
    pub const ALL: [PackFormat; 3] = [PackFormat::Zip, PackFormat::SevenZ, PackFormat::TarZst];

    /// The ending of its files.
    pub fn ending(self) -> &'static str {
        match self {
            PackFormat::Zip => ".zip",
            PackFormat::SevenZ => ".7z",
            PackFormat::TarZst => ".tar.zst",
        }
    }

    /// Whether it can have a password.
    pub fn locks(self) -> bool {
        self != PackFormat::TarZst
    }
}

/// How something is packed.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct How {
    /// The kind of archive.
    pub format: PackFormat,
    /// Its password.
    pub password: Option<String>,
    /// Bytes of a part; `None`: one file.
    pub part: Option<u64>,
}

impl std::fmt::Debug for How {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // (a password reaches no log)
        let locked = self.password.is_some();
        write!(f, "{:?} locked={locked} part={:?}", self.format, self.part)
    }
}

/// What is read of a file: counted for the progress, ended by a cancel, and exactly as many bytes
/// as the archive was told (a file that shrank meanwhile fails).
struct Input<'a, 'j> {
    file: File,
    job: &'a mut Job<'j>,
    rest: u64,
}

impl Read for Input<'_, '_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.job.check().is_err() {
            // (not "interrupted": that is tried again)
            return Err(ErrorKind::ConnectionAborted.into());
        }
        let most = buf.len().min(CHUNK);
        let most = most.min(usize::try_from(self.rest).unwrap_or(usize::MAX));
        if most == 0 {
            return Ok(0);
        }
        let n = self.file.read(&mut buf[..most])?;
        if n == 0 {
            return Err(ErrorKind::UnexpectedEof.into());
        }
        self.rest -= n as u64;
        self.job.tick(n as u64, 0);
        Ok(n)
    }
}

/// A file goes into an archive.
struct Item<'a> {
    path: &'a str,
    entry: &'a Entry,
    /// Packing it again would save nothing ([`packed_already`]): it goes in as it is.
    dense: bool,
}

/// How many pieces of a file are tried, and how long each is.
const TRIED: (u64, usize) = (8, 64 << 10);
/// Smaller files are packed without a try.
const TRY_FROM: u64 = 1 << 20;

/// Whether `file` is packed already, like films, photos and archives: pieces from all over it are
/// tried with a fast packer, and less than one part in 32 saved is not worth the time (7z takes
/// half an hour for 3 GB of films).
fn packed_already(file: &File, size: u64) -> bool {
    if size < TRY_FROM {
        return false;
    }
    let (pieces, len) = TRIED;
    let mut piece = vec![0; len];
    let (mut read, mut small) = (0, 0);
    for i in 0..pieces {
        let Ok(n) = file.read_at(&mut piece, size / pieces * i) else {
            return false;
        };
        let mut tried = DeflateEncoder::new(&piece[..n], Compression::fast());
        let Ok(packed) = std::io::copy(&mut tried, &mut std::io::sink()) else {
            return false;
        };
        read += n as u64;
        small += packed;
    }
    small >= read - read / 32
}

/// An archive being written.
trait Packer {
    fn folder(&mut self, path: &str, entry: &Entry) -> std::io::Result<()>;
    fn file(&mut self, item: &Item<'_>, input: &mut dyn Read) -> std::io::Result<()>;
    /// The list of everything is written.
    fn finish(self: Box<Self>) -> std::io::Result<Volumes>;
}

struct Zip {
    zip: zip::ZipWriter<Volumes>,
    password: Option<String>,
}

fn of_zip(e: zip::result::ZipError) -> Error {
    match e {
        zip::result::ZipError::Io(e) => e,
        e => Error::other(e),
    }
}

/// When the entry was changed, as a zip says it: the time of the clock here.
fn zip_time(entry: &Entry) -> Option<zip::DateTime> {
    use ultar_i18n::{calendar::Date, tz::session_offset};
    let offset = session_offset(entry.modified);
    let day = Date::from_unix_seconds(entry.modified, offset).ok()?;
    let clock = entry.modified.saturating_add(i64::from(offset));
    let clock = clock.rem_euclid(86_400);
    let part = |unit: i64, most: i64| u8::try_from(clock / unit % most).unwrap_or(0);
    let (h, m, s) = (part(3600, 24), part(60, 60), part(1, 60));
    let year = u16::try_from(day.year()).ok()?;
    zip::DateTime::from_date_and_time(year, day.month(), day.day(), h, m, s).ok()
}

/// How an entry goes into the zip: a file packed, and with a password locked with AES-256.
fn zip_options<'k>(
    entry: &Entry,
    password: Option<&'k str>,
) -> zip::write::FileOptions<'k, 'static, ()> {
    // (before 25.12.2026 a folder had the rights of a file: unzip on Linux made one nobody opens)
    let folder = entry.kind == Kind::Folder;
    let options = zip::write::FileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .unix_permissions(if folder { 0o755 } else { 0o644 })
        .last_modified_time(zip_time(entry).unwrap_or_default())
        .large_file(entry.size >= ZIP_LARGE);
    match password {
        Some(p) => options.with_aes_encryption(zip::AesMode::Aes256, p),
        None => options,
    }
}

impl Packer for Zip {
    fn folder(&mut self, path: &str, entry: &Entry) -> std::io::Result<()> {
        let options = zip_options(entry, None);
        let done = self.zip.add_directory(path, options);
        done.map_err(of_zip)
    }

    fn file(&mut self, item: &Item<'_>, input: &mut dyn Read) -> std::io::Result<()> {
        let mut options = zip_options(item.entry, self.password.as_deref());
        if item.dense {
            options = options.compression_method(zip::CompressionMethod::Stored);
        }
        self.zip.start_file(item.path, options).map_err(of_zip)?;
        std::io::copy(input, &mut self.zip).map(|_| ())
    }

    fn finish(self: Box<Self>) -> std::io::Result<Volumes> {
        self.zip.finish().map_err(of_zip)
    }
}

struct SevenZ {
    to: sevenz_rust2::ArchiveWriter<Volumes>,
    /// What locks the archive, with a password.
    lock: Option<AesEncoderOptions>,
}

/// The dictionary of a 7z archive: its packer takes about eleven times as much memory.
const DICTIONARY: u32 = 8 << 20;
/// The key comes from hashing the password 2^19 times, as 7-Zip does it (the crate alone: 2^8
/// times, which makes guessing two thousand times as cheap).
const HASHED: u8 = 19;

fn of_7z(e: sevenz_rust2::Error) -> Error {
    match e {
        sevenz_rust2::Error::Io(e, _) => e,
        e => Error::other(e.to_string()),
    }
}

fn changed(entry: &Entry) -> SystemTime {
    let seconds = u64::try_from(entry.modified).unwrap_or(0);
    SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
}

impl SevenZ {
    fn new(to: Volumes, password: Option<&str>) -> std::io::Result<SevenZ> {
        let to = sevenz_rust2::ArchiveWriter::new(to).map_err(of_7z)?;
        let lock = password.map(|p| AesEncoderOptions {
            num_cycles_power: HASHED,
            ..AesEncoderOptions::new(p.into())
        });
        Ok(SevenZ { to, lock })
    }

    /// How what comes next goes in: packed, or as it is; with a password locked, each time from a
    /// start of its own, so that two files that begin alike do not look alike.
    fn next(&mut self, dense: bool) {
        let mut methods: Vec<EncoderConfiguration> = Vec::new();
        if let Some(lock) = &self.lock {
            let iv = AesEncoderOptions::new(lock.password.clone()).iv;
            methods.push(AesEncoderOptions { iv, ..lock.clone() }.into());
        }
        if !dense {
            let mut packing = Lzma2Options::from_level(5);
            packing.set_dictionary_size(DICTIONARY);
            methods.push(packing.into());
        } else if methods.is_empty() {
            methods.push(EncoderConfiguration::new(EncoderMethod::COPY));
        }
        self.to.set_content_methods(methods);
    }
}

/// The entry with the time its file was changed, and what a system with rights makes of it: a
/// folder that can be opened, a file that can be read.
fn dated(mut e: sevenz_rust2::ArchiveEntry, entry: &Entry) -> sevenz_rust2::ArchiveEntry {
    let folder = entry.kind == Kind::Folder;
    let (kind, mode) = if folder {
        (0x10, 0o40_755)
    } else {
        (0x20, 0o100_644)
    };
    e.has_windows_attributes = true;
    e.windows_attributes = kind | 0x8000 | (mode << 16);
    if let Ok(time) = sevenz_rust2::NtTime::try_from(changed(entry)) {
        e.has_last_modified_date = true;
        e.last_modified_date = time;
    }
    e
}

impl Packer for SevenZ {
    fn folder(&mut self, path: &str, entry: &Entry) -> std::io::Result<()> {
        let e = dated(sevenz_rust2::ArchiveEntry::new_directory(path), entry);
        let done = self.to.push_archive_entry::<&[u8]>(e, None);
        done.map(|_| ()).map_err(of_7z)
    }

    fn file(&mut self, item: &Item<'_>, input: &mut dyn Read) -> std::io::Result<()> {
        let e = sevenz_rust2::ArchiveEntry::new_file(item.path);
        // (an empty file has no packed bytes at all)
        let input = (item.entry.size > 0).then_some(input);
        self.next(item.dense);
        let done = self.to.push_archive_entry(dated(e, item.entry), input);
        done.map(|_| ()).map_err(of_7z)
    }

    fn finish(mut self: Box<Self>) -> std::io::Result<Volumes> {
        // with a password the list of names is locked too
        self.next(false);
        self.to.finish()
    }
}

struct TarZst(tar::Builder<Packed<Volumes>>);

impl TarZst {
    fn head(entry: &Entry, kind: tar::EntryType, mode: u32) -> tar::Header {
        let mut head = tar::Header::new_gnu();
        head.set_entry_type(kind);
        head.set_size(entry.size);
        head.set_mode(mode);
        head.set_mtime(u64::try_from(entry.modified).unwrap_or(0));
        head
    }
}

impl Packer for TarZst {
    fn folder(&mut self, path: &str, entry: &Entry) -> std::io::Result<()> {
        let empty = Entry {
            size: 0,
            ..entry.clone()
        };
        let mut head = TarZst::head(&empty, tar::EntryType::Directory, 0o755);
        let path = format!("{path}/");
        self.0.append_data(&mut head, path, std::io::empty())
    }

    fn file(&mut self, item: &Item<'_>, input: &mut dyn Read) -> std::io::Result<()> {
        // (its packer leaves a dense block as it is by itself)
        let mut head = TarZst::head(item.entry, tar::EntryType::Regular, 0o644);
        self.0.append_data(&mut head, item.path, input)
    }

    fn finish(self: Box<Self>) -> std::io::Result<Volumes> {
        self.0.into_inner()?.finish()
    }
}

fn packer(to: Volumes, how: &How) -> std::io::Result<Box<dyn Packer>> {
    let password = how.password.as_deref().filter(|p| !p.is_empty());
    if password.is_some() && !how.format.locks() {
        // (never an open archive where a locked one was asked for)
        return Err(ErrorKind::Unsupported.into());
    }
    Ok(match how.format {
        PackFormat::Zip => Box::new(Zip {
            zip: zip::ZipWriter::new(to),
            password: password.map(str::to_owned),
        }),
        PackFormat::SevenZ => Box::new(SevenZ::new(to, password)?),
        PackFormat::TarZst => Box::new(TarZst(tar::Builder::new(Packed::new(to)))),
    })
}

/// One packing: what is written and what it holds so far.
struct Pack<'a, 'j> {
    job: &'a mut Job<'j>,
    fs: &'a Fs,
    to: Box<dyn Packer>,
    entries: u64,
}

impl Pack<'_, '_> {
    /// Adds `loc` as `path` (folders with everything in them; links are left out).
    fn add(&mut self, loc: &Loc, path: &str, depth: usize) -> Result<(), FsError> {
        self.job.check()?;
        self.entries += 1;
        if depth > MAX_DEPTH || self.entries > MAX_ENTRIES {
            return Err(FsError::TooDeep);
        }
        let entry = self.fs.stat(loc)?;
        match entry.kind {
            Kind::Folder => {
                let done = self.to.folder(path, &entry);
                done.map_err(|e| FsError::from_io(&e))?;
                for child in self.fs.list(loc)? {
                    let inner = format!("{path}/{}", child.name);
                    self.add(&loc.child(&child.name)?, &inner, depth + 1)?;
                }
            }
            Kind::File => {
                let file = self.fs.open_read(loc)?;
                let item = Item {
                    path,
                    entry: &entry,
                    dense: packed_already(&file, entry.size),
                };
                let mut input = Input {
                    file,
                    job: self.job,
                    rest: entry.size,
                };
                let done = self.to.file(&item, &mut input);
                self.job.check()?;
                done.map_err(|e| FsError::from_io(&e))?;
            }
            // a link could point anywhere, and the archive may be opened elsewhere
            Kind::Link | Kind::Other => {}
        }
        self.job.tick(0, 1);
        Ok(())
    }
}

/// The name an archive of `sources` gets, without the ending: the one item's, else `fallback`
/// (the folder's).
pub fn stem(sources: &[Loc], fallback: &str) -> String {
    let stem = match sources {
        [one] => one.name().unwrap_or(fallback),
        _ => fallback,
    };
    stem.to_owned()
}

/// The name of the zip for `sources` ([`stem`]).
pub fn zip_name(sources: &[Loc], fallback: &str) -> String {
    format!("{}.zip", stem(sources, fallback))
}

/// `name`, or the first free one with a number before the archive's ending.
fn free(fs: &Fs, folder: &Loc, name: &str, ending: &str) -> Option<String> {
    let there = |n: &str| folder.child(n).map_or(true, |l| fs.exists(&l));
    let taken = |n: &str| there(n) || there(&format!("{n}{FIRST}"));
    if !taken(name) {
        return Some(name.to_owned());
    }
    let stem = name.strip_suffix(ending);
    super::name::numbered(stem.unwrap_or(name), ending, taken)
}

/// Packs `sources` into the new archive `name` (a free name is taken) in the folder `folder`.
/// Written beside it under hidden names that go when it fails or is cancelled. `done` names the
/// first source and the archive – each part of one in parts (undo moves them to the trash).
pub fn pack(
    job: &mut Job<'_>,
    fs: &Fs,
    sources: &[Loc],
    (folder, name): (&Loc, &str),
    how: &How,
) -> Report {
    let mut report = Report::default();
    let Some(first) = sources.first() else {
        return report;
    };
    job.measure(sources);
    let result = (|| {
        let name = free(fs, folder, name, how.format.ending()).ok_or(FsError::Exists)?;
        let to = Volumes::new(fs.dir(folder)?, &name, how.part);
        let mut pack = Pack {
            job,
            fs,
            to: packer(to, how).map_err(|e| FsError::from_io(&e))?,
            entries: 0,
        };
        for source in sources {
            let path = source.name().ok_or(FsError::BadName)?.to_owned();
            pack.add(source, &path, 0)?;
        }
        let whole = pack.to.finish().map_err(|e| FsError::from_io(&e))?;
        whole.finish()
    })();
    match result {
        Ok(names) => {
            let made = names.iter().filter_map(|n| folder.child(n).ok());
            report.done.extend(made.map(|made| (first.clone(), made)));
        }
        Err(FsError::Cancelled) => report.cancelled = true,
        Err(e) => report.failed.push((first.clone(), e)),
    }
    report
}
