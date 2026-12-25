//! The system's file choice for Ultar Office (OFFEN-PLAN 9.2d): this program asks the launcher
//! (`launcher.pick`), the person chooses in the Files window inside the security frame, and the
//! choice becomes a path again – ibisOffice opens and saves by path.
//!
//! - A file in an area of the office's own manifest: the launcher names the path the office's
//!   cell shows; it passes the same last check as every path printed here ([`Roots`]).
//! - Any other file (a picture of the person's pictures) comes as a descriptor for reading: a
//!   working copy for reading only goes into the app's own data ([`copy_in`]). Saving over it
//!   fails and leads to "Save as"; the person's file stays as it is.
//! - "Save as" offers the office's own areas only. The format is the one the name's ending
//!   belongs to; a name without one gets the ending of the suggested name's format.
//! - Several files, folders, or a system without the choice: `None` – the program's own window.

use crate::args::{Format, Mode, Request, Save, Title};
use crate::name::{has_ending, is_shown_name, with_ending};
use crate::output::{answer as checked, line, Answer, EXIT_CANCELLED, EXIT_CHOSEN};
use crate::place::{FsError, Kind, Loc, Probe, Roots};
use crate::state::Outcome;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use ultar_bus::messages::filepick::Purpose;
use ultar_bus::messages::launcher::{Pick, PICK_CALL_SECONDS};
use ultar_bus::{Client, ClientOptions};

/// Most working copies kept; the oldest go first.
pub const KEEP: usize = 20;
/// Largest file that is copied in.
const MOST: u64 = 2 << 30;
/// Most questions for one file to save (a name without an ending is asked for once more when
/// the name with the ending is taken).
const TRIES: usize = 8;

/// What the launcher said.
#[derive(Debug)]
pub enum Chosen {
    /// A file, or a place for a new one, as this cell shows it.
    Path(PathBuf),
    /// Another file of the person, open for reading, and its name.
    File(File, String),
    /// The person chose nothing.
    Cancelled,
    /// There is no such choice here (no bus, no launcher, not allowed).
    Refused,
}

/// Asks the person (the launcher; a stand-in in the tests).
pub trait Choice {
    /// The choice for `purpose`, starting at the `files://` place `start`.
    fn ask(&self, purpose: Purpose, start: &str) -> Chosen;
}

/// The launcher on the bus.
pub struct Launcher(Client);

impl Launcher {
    /// Connects to the bus at `socket` as `app_id`; `None` without one.
    pub fn connect(socket: &Path, app_id: &str) -> Option<Launcher> {
        let client = Client::connect(socket, ClientOptions::named(app_id));
        client.ok().map(Launcher)
    }
}

impl Choice for Launcher {
    fn ask(&self, purpose: Purpose, start: &str) -> Chosen {
        let ask = Pick {
            purpose,
            start: start.to_owned(),
            by_path: true,
        };
        let wait = Duration::from_secs(PICK_CALL_SECONDS);
        let Ok((reply, mut fds)) = self.0.call_with_fds(&ask, &[], wait) else {
            return Chosen::Refused;
        };
        match (reply.name, reply.path, fds.pop()) {
            (Some(_), Some(path), None) => Chosen::Path(path.into()),
            (Some(name), None, Some(fd)) => Chosen::File(File::from(fd), name),
            (None, None, None) => Chosen::Cancelled,
            _ => Chosen::Refused,
        }
    }
}

/// The answer for `request` from the system's choice; working copies go below `copies`.
/// `None`: this request, or this system, needs the program's own window.
pub fn answer(
    request: &Request,
    roots: &Roots,
    copies: &Path,
    choice: &dyn Choice,
) -> Option<Result<Answer, FsError>> {
    let start = |name: &str| address(roots, request.start.as_deref(), name);
    match &request.mode {
        Mode::Open(open) if open.multiple || open.folders => None,
        Mode::Open(open) => {
            // a picture to insert or data to import is only read
            let purpose = match open.title {
                Title::Open => Purpose::Edit,
                Title::Import | Title::Picture => Purpose::File,
            };
            match choice.ask(purpose, &start("")) {
                Chosen::Path(path) => Some(opened(roots, &path)),
                Chosen::File(file, name) => Some(copied(copies, &name, file)),
                Chosen::Cancelled => Some(checked(roots, &Outcome::Cancelled)),
                Chosen::Refused => None,
            }
        }
        Mode::Save(save) => {
            let wanted = format_of(&save.name, &save.formats).unwrap_or(0);
            let ending = save.formats.get(wanted).map_or(&[][..], |f| &f.endings);
            let first = start(&with_ending(&save.name, ending));
            saved(roots, save, (wanted, first), choice)
        }
    }
}

fn opened(roots: &Roots, path: &Path) -> Result<Answer, FsError> {
    let loc = roots.locate(path).ok_or(FsError::Outside)?;
    let outcome = Outcome::Opened {
        kind: Kind::File,
        locs: vec![loc],
    };
    checked(roots, &outcome)
}

fn copied(copies: &Path, name: &str, file: File) -> Result<Answer, FsError> {
    let path = copy_in(copies, name, file).map_err(|_| FsError::Other)?;
    Ok(Answer {
        code: EXIT_CHOSEN,
        stdout: format!("{}\n", line(&path)?),
    })
}

/// "Save as": the place, and the format its name's ending belongs to. A name without a known
/// ending gets the one of the format `wanted`; when that name is taken the person is asked
/// again with it, so that nothing is replaced unasked.
fn saved(
    roots: &Roots,
    save: &Save,
    (wanted, mut start): (usize, String),
    choice: &dyn Choice,
) -> Option<Result<Answer, FsError>> {
    for _ in 0..TRIES {
        let path = match choice.ask(Purpose::Save, &start) {
            Chosen::Path(path) => path,
            Chosen::Cancelled => break,
            Chosen::File(..) | Chosen::Refused => return None,
        };
        let place = roots.locate(&path);
        let place = place.and_then(|l| Some((l.parent()?, l.parts.last()?.clone())));
        let Some((folder, mut name)) = place else {
            return Some(Err(FsError::Outside));
        };
        let format = match format_of(&name, &save.formats) {
            None if !save.formats.is_empty() => {
                name = with_ending(&name, &save.formats[wanted].endings);
                match roots.probe(&folder, &name) {
                    Ok(Probe::Free) => Some(wanted),
                    Ok(_) => {
                        start = address(roots, roots.path(&folder).as_deref(), &name);
                        continue;
                    }
                    Err(e) => return Some(Err(e)),
                }
            }
            format => format,
        };
        let outcome = Outcome::Saved {
            folder,
            name,
            format,
        };
        return Some(checked(roots, &outcome));
    }
    Some(Ok(Answer {
        code: EXIT_CANCELLED,
        stdout: String::new(),
    }))
}

/// The format `name` belongs to by its ending; a format for every file only when no other fits.
fn format_of(name: &str, formats: &[Format]) -> Option<usize> {
    let fits = |f: &Format| f.endings.iter().any(|e| has_ending(name, e));
    let any = |f: &Format| f.endings.is_empty();
    (formats.iter().position(fits)).or_else(|| formats.iter().position(any))
}

/// The `files://` place of the folder `folder` (the documents, when it is no folder below a
/// root) and the name `name` in it.
pub(crate) fn address(roots: &Roots, folder: Option<&Path>, name: &str) -> String {
    let loc = folder.and_then(|f| roots.locate(f));
    let mut parts: Vec<&str> = match &loc {
        Some(Loc { root, parts }) => (roots.all().get(*root).map(|r| r.name.as_str()))
            .into_iter()
            .chain(parts.iter().map(String::as_str))
            .collect(),
        None => vec!["documents"],
    };
    parts.push(name);
    let encoded: Vec<String> = parts.iter().map(|p| encode(p)).collect();
    format!("files://{}", encoded.join("/"))
}

fn encode(part: &str) -> String {
    let mut out = String::with_capacity(part.len());
    for b in part.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// A working copy of `file` for reading only: `<copies>/<number>/<name>`. At most [`KEEP`] are
/// kept, whole or not at all.
pub fn copy_in(copies: &Path, name: &str, file: File) -> std::io::Result<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
    let mut private = std::fs::DirBuilder::new();
    private.mode(0o700);
    private.recursive(true).create(copies)?;
    let last = forget_old(copies)?;
    let dir = copies.join((last + 1).to_string());
    private.recursive(false).create(&dir)?;
    let name = if is_shown_name(name) { name } else { "file" };
    let path = dir.join(name);
    let mut open = std::fs::OpenOptions::new();
    let mut copy = open.write(true).create_new(true).mode(0o600).open(&path)?;
    let written = std::io::copy(&mut file.take(MOST + 1), &mut copy);
    let whole = match written {
        Ok(n) if n <= MOST => copy.flush(),
        Ok(_) => Err(std::io::ErrorKind::FileTooLarge.into()),
        Err(e) => Err(e),
    };
    let ready = whole.and_then(|()| copy.set_permissions(std::fs::Permissions::from_mode(0o400)));
    if let Err(e) = ready {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e);
    }
    Ok(path)
}

/// Removes the oldest copies until one more fits; answers the highest number there was.
fn forget_old(copies: &Path) -> std::io::Result<u64> {
    let mut numbers: Vec<u64> = (std::fs::read_dir(copies)?.flatten())
        .filter_map(|e| e.file_name().to_str()?.parse().ok())
        .collect();
    numbers.sort_unstable();
    let old = (numbers.len() + 1).saturating_sub(KEEP);
    for number in &numbers[..old] {
        std::fs::remove_dir_all(copies.join(number.to_string()))?;
    }
    Ok(numbers.last().copied().unwrap_or(0))
}
