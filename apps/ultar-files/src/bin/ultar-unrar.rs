//! `ultar-unrar` – reads a RAR archive for Files, in a process of its own without rights.
//!
//! The decoder (`rarchive`, MIT, from rustyfiles) is fast but uses `unsafe` in its inner loops
//! and reads hostile input, so it never runs inside Files: Files starts this program with the
//! archive as standard input (a descriptor Files opened itself, below a granted area, without
//! following a link) and one end of a socket pair as standard output. Before it reads a byte of
//! the archive this program
//!
//! * forbids privilege gain, drops every Ultar kernel right, refuses the dangerous system calls
//!   (`ultar_sys::seccomp`), and on Linux sets its limits (address space, open files, no core
//!   dump; the Ultar kernel ignores limits so far – the dictionary bound below holds there too),
//! * takes nothing from its environment or its arguments except the mode (`list` or `extract`),
//! * opens nothing but its own standard input again (`ultar_sys::own_descriptor_path`, an own
//!   read position) – or, for a set of parts (`name.part1.rar` …), the parts by name in the one
//!   folder Files hands over as an open descriptor with the first byte on the socket (its
//!   working folder then; Files
//!   checked that every part there is a plain file).
//!
//! It never writes a file: names and bytes go over the socket (`ultar_files::unrar_wire`), and
//! Files writes them with its own checked walk below the new folder, within its own bounds.
//!
//! Exit: 0 after [`Frame::Done`], 1 after [`Frame::Fail`], 2 for a wrong call.

use rarchive::{Archive, Entry, Error, Sink};
use std::io::{BufWriter, Read, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;
use ultar_files::unrar_wire::{
    read_password, write_data, write_frame, Failure, Frame, Kind, Written, MAX_NAME,
};

/// Largest dictionary of an entry this program decodes (RAR 5 allows 4 GiB, RAR 7 more, WinRAR's
/// default is 32 MiB): a bigger one is refused before any memory is taken. The decoder's window is
/// the smaller of the dictionary and the unpacked size. Files' cell allows 384 MiB in all
/// (`ultar-app.toml`), the app itself takes about 60.
const MAX_DICT: u64 = 256 << 20;
/// Address space of this process on Linux (the window, the decoder's threads with their stacks and
/// buffers; address space is more than memory used).
const ADDRESS_SPACE: u64 = 2 << 30;
/// Memory the decoder may hold for blocks in flight.
const BUDGET: u64 = 256 << 20;
/// Open descriptors (the archive or each part of a set, re-opened once per reader thread, and
/// the socket).
const OPEN_FILES: u64 = 4096;
/// The algorithms of RAR 1.5 to 4 have the numbers from this one on (`Entry::algo`), later ones 0
/// and 1.
const OLDEST: u8 = 15;
/// Longest name of a part.
const MAX_PART_NAME: usize = 255;

fn main() {
    let mode = std::env::args().nth(1);
    let list = match mode.as_deref() {
        Some("list") => true,
        Some("extract") => false,
        _ => std::process::exit(2),
    };
    harden();
    let Some(socket) = socket() else {
        std::process::exit(2);
    };
    let Ok(mut reading) = socket.try_clone() else {
        std::process::exit(2);
    };
    let mut out = BufWriter::with_capacity(1 << 20, socket);
    let code = match (set(&mut reading), read_password(&mut reading)) {
        (Ok(set), Ok(password)) => {
            // the parts are opened by their names in the folder Files handed over
            let path = match set {
                Some((dir, name)) => ultar_sys::enter_folder(dir.as_fd()).map(|()| name),
                None => Ok(ultar_sys::own_descriptor_path(0)),
            };
            match path {
                Ok(path) => run(&path, list, password.as_deref(), &mut out),
                Err(_) => Err(Failure::Io),
            }
        }
        _ => Err(Failure::Io),
    };
    let last = match code {
        Ok(()) => Frame::Done,
        Err(why) => Frame::Fail(why),
    };
    let _ = write_frame(&mut out, &last);
    let _ = out.flush();
    std::process::exit(if last == Frame::Done { 0 } else { 1 });
}

/// The first byte: `V` with the folder of a set (and then the chosen part's name), or `-`.
fn set(socket: &mut UnixStream) -> Result<Option<(OwnedFd, String)>, Failure> {
    let mut first = [0u8; 1];
    let got =
        ultar_sys::fdpass::recv_with_fds(socket.as_fd(), &mut first, 1).map_err(|_| Failure::Io)?;
    match (got.bytes, first[0], got.fds.into_iter().next()) {
        (1, b'-', None) => Ok(None),
        (1, b'V', Some(dir)) => {
            let name = read_password(socket)
                .map_err(|_| Failure::Io)?
                .unwrap_or_default();
            let lower = name.to_ascii_lowercase();
            let rar = lower.ends_with(".rar")
                || lower.rsplit_once('.').is_some_and(|(_, e)| {
                    e.len() == 3 && e.starts_with('r') && e[1..].bytes().all(|b| b.is_ascii_digit())
                });
            let plain = !name.is_empty()
                && name.len() <= MAX_PART_NAME
                && !name.contains(['/', '\0'])
                && name != "."
                && name != "..";
            if rar && plain {
                Ok(Some((dir, name)))
            } else {
                Err(Failure::Damaged)
            }
        }
        _ => Err(Failure::Io),
    }
}

/// Standard output as the socket it is (Files passes one end of a socket pair).
fn socket() -> Option<UnixStream> {
    let fd = std::io::stdout().as_fd().try_clone_to_owned().ok()?;
    Some(UnixStream::from(fd))
}

/// Every step that can be taken is taken; a step the kernel lacks is skipped (the process
/// still has no rights and only its two descriptors).
fn harden() {
    use ultar_sys::Resource;
    let _ = ultar_sys::set_umask(0o077);
    if ultar_sys::set_no_new_privileges().is_err() {
        // without it the system call filter cannot be installed either: refuse to read
        std::process::exit(2);
    }
    // Ultar kernel: drop every right (Linux has none: the call fails there and nothing changes)
    let _ = ultar_sys::ultar_drop_rights(u64::MAX);
    if ultar_sys::seccomp::refuse_dangerous_calls().is_err() {
        std::process::exit(2);
    }
    let _ = ultar_sys::set_limit(Resource::Core, 0, 0);
    let _ = ultar_sys::set_limit(Resource::AddressSpace, ADDRESS_SPACE, ADDRESS_SPACE);
    let _ = ultar_sys::set_limit(Resource::OpenFiles, OPEN_FILES, OPEN_FILES);
    let _ = std::env::set_current_dir("/");
}

fn failure(e: &Error) -> Failure {
    match e {
        Error::NeedPassword => Failure::NeedPassword,
        Error::BadPassword => Failure::BadPassword,
        Error::OldFormat | Error::Unsupported(_) => Failure::Unsupported,
        Error::Io(_) => Failure::Io,
        Error::NotArchive | Error::Corrupt(_) | Error::BadChecksum(_) => Failure::Damaged,
    }
}

/// Only RAR is read here: zip and 7z have their own reviewed readers in Files, and the other
/// code paths of the decoder crate are never reached.
fn is_rar(path: &str) -> bool {
    let Ok(mut f) = std::fs::File::open(path) else {
        return false;
    };
    let mut sig = [0u8; 7];
    f.read_exact(&mut sig).is_ok() && &sig[..6] == b"Rar!\x1a\x07" && sig[6] <= 1
}

/// Reads the archive at `archive_path`: standard input opened again for an own read position, or
/// a part of a set in the folder Files handed over.
fn run(
    archive_path: &str,
    list: bool,
    password: Option<&str>,
    out: &mut dyn Write,
) -> Result<(), Failure> {
    if !is_rar(archive_path) {
        return Err(Failure::Damaged);
    }
    let mut archive =
        Archive::open_with_password(archive_path, password).map_err(|e| failure(&e))?;
    archive.set_memory_budget(BUDGET);
    if list {
        for e in archive.entries() {
            let kind = match kind(e) {
                Kind::File if e.encrypted => Kind::Locked,
                k => k,
            };
            entry(out, e, kind)?;
        }
        return Ok(());
    }
    if archive.entries().iter().any(|e| e.dict_size > MAX_DICT) {
        return Err(Failure::TooLarge);
    }
    if archive.needs_password() && password.is_none() {
        return Err(Failure::NeedPassword);
    }
    let mut sink = Frames {
        out,
        failed: None,
        in_file: false,
    };
    let result = archive.extract(&mut sink);
    if let Some(why) = sink.failed {
        return Err(why);
    }
    result.map_err(|e| failure(&e))
}

fn kind(e: &Entry) -> Kind {
    if e.is_link {
        Kind::Link
    } else if e.is_dir {
        Kind::Folder
    } else {
        Kind::File
    }
}

/// When `e` was last written.
fn written(e: &Entry) -> Written {
    let since = |t: std::time::SystemTime| t.duration_since(std::time::UNIX_EPOCH).ok();
    let at = e.mtime.and_then(since);
    // (before RAR 5 an archive has the time of a clock, and the decoder takes that for UTC here)
    let clock = e.algo >= OLDEST;
    match (at.and_then(|d| i64::try_from(d.as_secs()).ok()), e.dos_time) {
        (Some(seconds), _) if clock => Written::Clock(seconds),
        (Some(seconds), _) => Written::At(seconds),
        (None, Some(stamp)) => Written::Dos(stamp),
        (None, None) => Written::Unknown,
    }
}

/// An entry frame; a Windows separator in a name is a separator (RAR never allows `\` in a
/// name), so `..\x` is refused by Files like `../x`.
fn entry(out: &mut dyn Write, e: &Entry, kind: Kind) -> Result<(), Failure> {
    let mut name = e.name.replace('\\', "/").into_bytes();
    name.truncate(MAX_NAME);
    let frame = Frame::Entry {
        kind,
        size: e.size,
        packed: e.packed_size,
        written: written(e),
        name,
    };
    write_frame(out, &frame).map_err(|_| Failure::Io)
}

/// Sends what the decoder unpacks to Files, entry by entry.
struct Frames<'a> {
    out: &'a mut dyn Write,
    failed: Option<Failure>,
    /// A file's bytes are wanted now (the decoder also ends entries it was told to skip).
    in_file: bool,
}

impl Frames<'_> {
    fn keep<T>(&mut self, r: Result<T, Failure>) -> std::io::Result<T> {
        r.map_err(|why| {
            self.failed.get_or_insert(why);
            std::io::Error::other("unrar: socket")
        })
    }
}

impl Sink for Frames<'_> {
    fn begin(&mut self, e: &Entry) -> std::io::Result<bool> {
        let kind = kind(e);
        let sent = entry(self.out, e, kind);
        self.keep(sent)?;
        // only a file's bytes are wanted (a link's target is never sent)
        self.in_file = kind == Kind::File;
        Ok(self.in_file)
    }

    fn data(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        if !self.in_file {
            return Ok(());
        }
        let sent = write_data(self.out, bytes).map_err(|_| Failure::Io);
        self.keep(sent)
    }

    fn end(&mut self, _: &Entry) -> std::io::Result<()> {
        if !std::mem::take(&mut self.in_file) {
            return Ok(());
        }
        let sent = write_frame(self.out, &Frame::End).map_err(|_| Failure::Io);
        self.keep(sent)
    }
}
