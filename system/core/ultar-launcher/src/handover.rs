//! Handing one open file over instead of a path (`ultar_bus::messages::launcher`,
//! `launcher_files.rs`; `docs/integration/file-picker.md`, `ultar-mesh.md`).
//!
//! The launcher reaches the person's file areas; the device mesh and apps without areas
//! do not. Here the launcher opens exactly one file and its answer carries the open
//! descriptor – the receiver never gets a path, a folder or a wider right:
//!
//! * a file to read: `O_RDONLY`, a regular file of one of the person's areas, every
//!   folder on the way opened one name at a time without following a link;
//! * a file to edit: the same, `O_RDWR` – only for the file the person chose to edit;
//! * a file to send: opened the moment the person chose it and kept under a ticket that
//!   the sending service redeems once ([`Handover::ticket`], [`Handover::send`]) – no
//!   service names a place;
//! * a file to write: always one this module just made (`O_CREAT | O_EXCL`), write-only.
//!   A received file is a hidden part file in the downloads until its sender says it is
//!   whole; then it gets a free name – nothing is ever replaced.
//!
//! The person's choice comes from the Files window alone (`files.picked`, which only
//! Files may publish): [`Handover::pick`] starts it with a ticket made here and parks
//! the request, [`Handover::picked`] answers it.

use crate::areas;
use crate::launcher::lock;
use rustix::fs::{
    fchmod, fchown, fstat, open, openat, renameat, statat, unlinkat, AtFlags, Dir, FileType, Gid,
    Mode, OFlags,
};
use rustix::io::Errno;
use std::fs::File;
use std::io::Read;
use std::os::fd::{AsFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use ultar_bus::messages::filepick::{self, Picked, Purpose};
use ultar_bus::messages::launcher::{
    file_name_ok, FileKeep, FileKeepReply, FileReceive, FileReceiveReply, FileSend, FileSendReply,
    FileTicket, Pick, PickReply, PickTicket, PickTicketReply, Ticket, ERROR_INVALID, ERROR_LIMIT,
    ERROR_START_FAILED, ERROR_STORAGE, MAX_FILE_BYTES, MAX_PICKS, MAX_PLACE, MAX_RECEIVING,
    MAX_TICKETS, PICK_SECONDS, RECEIVE_AREA, TICKET_SECONDS,
};
use ultar_bus::{BusError, Call, ErrorCode, IncomingRequest};

/// Start of the hidden name of a file that is still being received.
pub const PART_PREFIX: &str = ".ultar-part-";
/// A file nobody finished receiving for this long is removed.
const STALE: Duration = Duration::from_secs(24 * 60 * 60);
/// Deepest folder below an area a file is opened in.
const MAX_DEPTH: usize = 32;
/// Names tried for a kept file before giving up (`name (2).ext` …).
const MAX_NAMES: u32 = 1000;
/// The area the picker starts in when the app names none.
const PICK_START: &str = "files://documents/";

/// Why no file is handed over.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusal {
    /// Not a regular file of the person's areas, a link on the way, a bad name, an
    /// unknown ticket.
    Invalid,
    /// Too many files or choices are open.
    Limit,
    /// The area could not be read or written.
    Storage,
    /// The Files window could not be started.
    Start,
}

impl Refusal {
    /// The error a caller gets.
    pub fn code(self) -> ErrorCode {
        ErrorCode::Service(match self {
            Self::Invalid => ERROR_INVALID,
            Self::Limit => ERROR_LIMIT,
            Self::Storage => ERROR_STORAGE,
            Self::Start => ERROR_START_FAILED,
        })
    }
}

/// A file of one of the person's areas: the area and the names below it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Place {
    area: String,
    folders: Vec<String>,
    name: String,
}

fn part_ok(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\0'])
}

fn percent_decode(part: &str) -> Option<String> {
    let raw = part.as_bytes();
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'%' {
            let hex = std::str::from_utf8(raw.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(raw[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn percent_encode(part: &str) -> String {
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

impl Place {
    /// The file `text` names: a `files://<area>/<path>` URI, `/areas/<area>/<path>` (what
    /// an app sees) or a path below `areas_root` (what the device's services see). `None`
    /// for anything else – an unknown area, the trash, `..`, a folder's trailing slash.
    pub fn parse(text: &str, areas_root: &Path) -> Option<Self> {
        if text.len() > MAX_PLACE || text.chars().any(char::is_control) {
            return None;
        }
        let (rest, encoded) = match text.strip_prefix("files://") {
            Some(rest) => (rest, true),
            None => {
                let root = areas_root.to_str()?.trim_end_matches('/');
                let below = text.strip_prefix("/areas").or(text.strip_prefix(root))?;
                (below.strip_prefix('/')?, false)
            }
        };
        let mut names = Vec::new();
        for raw in rest.split('/') {
            let name = if encoded {
                percent_decode(raw)?
            } else {
                raw.to_owned()
            };
            if !part_ok(&name) || names.len() > MAX_DEPTH {
                return None;
            }
            names.push(name);
        }
        let name = names.pop()?;
        let mut names = names.into_iter();
        let area = names.next()?;
        let known = areas::KNOWN.contains(&area.as_str()) && area != "trash";
        known.then(|| Self {
            area,
            folders: names.collect(),
            name,
        })
    }

    /// The file's name.
    pub fn name(&self) -> &str {
        &self.name
    }
}

/// A file that is being received.
struct Part {
    caller: String,
    ticket: u64,
    name: String,
    size: u64,
    since: Instant,
}

#[derive(Default)]
struct Receiving {
    last_ticket: u64,
    open: Vec<Part>,
}

/// What a waiting caller gets for the person's choice.
enum Want {
    /// The chosen file itself, open ([`Pick`]).
    Descriptor(Purpose),
    /// A ticket with which the named service sends it ([`PickTicket`]).
    Ticket(String),
}

impl Want {
    /// What the Files window is asked to let the person choose.
    fn shown(&self) -> Purpose {
        match self {
            Self::Descriptor(purpose) => *purpose,
            Self::Ticket(_) => Purpose::File,
        }
    }
}

/// A caller that waits for the person's choice.
struct Waiting {
    caller: String,
    ticket: String,
    want: Want,
    request: IncomingRequest,
    until: Instant,
}

impl Waiting {
    /// Tells the caller that nothing was chosen.
    fn cancel(self) {
        let _ = match self.want {
            Want::Descriptor(_) => self.request.reply(&PickReply { name: None }),
            Want::Ticket(_) => self.request.reply(&PickTicketReply { chosen: None }),
        };
    }
}

/// A file the person chose to be sent: open, until its sender takes it.
struct Issued {
    ticket: String,
    service: String,
    file: File,
    name: String,
    size: u64,
    until: Instant,
}

/// The files the launcher hands over.
pub struct Handover {
    areas: Option<PathBuf>,
    group: Option<u32>,
    receiving: Mutex<Receiving>,
    picks: Mutex<Vec<Waiting>>,
    tickets: Mutex<Vec<Issued>>,
    ticket_life: Duration,
}

fn folder_flags() -> OFlags {
    OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC
}

fn new_file_flags() -> OFlags {
    OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC
}

fn part_name(ticket: u64) -> String {
    format!("{PART_PREFIX}{ticket}")
}

/// `name`, then `stem (2).ext`, `stem (3).ext` …
fn numbered(name: &str, n: u32) -> String {
    if n < 2 {
        return name.to_owned();
    }
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => format!("{stem} ({n}).{ext}"),
        _ => format!("{name} ({n})"),
    }
}

/// 32 hex digits nobody can guess; `None` when the kernel gives no random bytes.
fn random_ticket() -> Option<String> {
    let mut bytes = [0u8; 16];
    File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .ok()?;
    Some(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn decoded<C: Call>(request: &IncomingRequest) -> Result<C, ErrorCode> {
    request.decode::<C>().map_err(|error| match error {
        BusError::Malformed => ErrorCode::BadPayload,
        other => other.code(),
    })
}

impl Handover {
    /// Files below `areas_root` (`None`: nothing is handed over); what is made belongs
    /// to `group` (the person's files group). Part files a previous run left are removed.
    pub fn new(areas_root: Option<PathBuf>, group: Option<u32>) -> Self {
        let handover = Self {
            areas: areas_root,
            group,
            receiving: Mutex::default(),
            picks: Mutex::default(),
            tickets: Mutex::default(),
            ticket_life: Duration::from_secs(TICKET_SECONDS),
        };
        handover.remove_old_parts();
        handover
    }

    /// The same with tickets that are good for `life` instead of [`TICKET_SECONDS`].
    pub fn with_ticket_life(mut self, life: Duration) -> Self {
        self.ticket_life = life;
        self
    }

    /// The folder `folders` below `area`, each name opened without following a link.
    fn folder(&self, area: &str, folders: &[String]) -> Result<OwnedFd, Refusal> {
        let root = self.areas.as_ref().ok_or(Refusal::Invalid)?;
        // the root is the operator's path; from the area on no link is followed
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC;
        let mut dir = open(root, flags, Mode::empty()).map_err(|_| Refusal::Storage)?;
        for name in std::iter::once(area).chain(folders.iter().map(String::as_str)) {
            dir =
                openat(&dir, name, folder_flags(), Mode::empty()).map_err(|_| Refusal::Invalid)?;
        }
        Ok(dir)
    }

    fn remove_old_parts(&self) {
        let Ok(dir) = self.folder(RECEIVE_AREA, &[]) else {
            return;
        };
        let Ok(entries) = Dir::read_from(&dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name.to_bytes().starts_with(PART_PREFIX.as_bytes()) {
                let _ = unlinkat(&dir, name, AtFlags::empty());
            }
        }
    }

    /// The person chose the file at `place` to be sent by `service`: it is opened for
    /// reading only, now, and kept under a fresh ticket.
    pub fn ticket(&self, service: &str, place: &str) -> Result<Ticket, Refusal> {
        let root = self.areas.as_ref().ok_or(Refusal::Invalid)?;
        let place = Place::parse(place, root).ok_or(Refusal::Invalid)?;
        self.issue(service, &place)
    }

    fn issue(&self, service: &str, place: &Place) -> Result<Ticket, Refusal> {
        let (file, size) = self.existing(place, OFlags::RDONLY)?;
        let ticket = random_ticket().ok_or(Refusal::Storage)?;
        let now = Instant::now();
        let mut tickets = lock(&self.tickets);
        tickets.retain(|issued| issued.until > now);
        if tickets.len() >= MAX_TICKETS {
            return Err(Refusal::Limit);
        }
        let name = place.name.clone();
        tickets.push(Issued {
            ticket: ticket.clone(),
            service: service.to_owned(),
            file,
            name: name.clone(),
            size,
            until: now + self.ticket_life,
        });
        Ok(Ticket { ticket, name })
    }

    /// Redeems `ticket` for `caller`: the file the person chose, open for reading only.
    /// A ticket is good once, for the service it was made for, until its time is over.
    pub fn send(&self, caller: &str, ticket: &str) -> Result<(File, FileSendReply), Refusal> {
        let now = Instant::now();
        let mut tickets = lock(&self.tickets);
        tickets.retain(|issued| issued.until > now);
        let found = tickets
            .iter()
            .position(|issued| issued.ticket == ticket && issued.service == caller);
        let issued = tickets.swap_remove(found.ok_or(Refusal::Invalid)?);
        let (name, size) = (issued.name, issued.size);
        Ok((issued.file, FileSendReply { name, size }))
    }

    /// Opens the regular file at `place` – it must exist – with `access`: `RDONLY`, or
    /// `RDWR` for the file the person chose to edit. No link is followed.
    fn existing(&self, place: &Place, access: OFlags) -> Result<(File, u64), Refusal> {
        let dir = self.folder(&place.area, &place.folders)?;
        // non-blocking: a pipe planted under the name must not hold the launcher
        let flags = access | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
        let fd = openat(&dir, place.name.as_str(), flags, Mode::empty())
            .map_err(|_| Refusal::Invalid)?;
        let stat = fstat(&fd).map_err(|_| Refusal::Storage)?;
        let size = u64::try_from(stat.st_size).unwrap_or(u64::MAX);
        if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile || size > MAX_FILE_BYTES {
            return Err(Refusal::Invalid);
        }
        Ok((File::from(fd), size))
    }

    /// Makes `name` in `dir` – it must not exist – for writing only, for the person's
    /// files group.
    fn make(&self, dir: &OwnedFd, name: &str) -> Result<File, Errno> {
        let fd = openat(dir, name, new_file_flags(), Mode::from_raw_mode(0o660))?;
        let _ = fchmod(&fd, Mode::from_raw_mode(0o660));
        let _ = fchown(&fd, None, self.group.map(Gid::from_raw));
        Ok(File::from(fd))
    }

    fn create(&self, place: &Place) -> Result<File, Refusal> {
        let visible = !place.name.starts_with('.') && !place.name.chars().any(char::is_control);
        if !visible {
            return Err(Refusal::Invalid);
        }
        let dir = self.folder(&place.area, &place.folders)?;
        self.make(&dir, &place.name).map_err(|error| match error {
            Errno::EXIST | Errno::LOOP | Errno::ISDIR => Refusal::Invalid,
            _ => Refusal::Storage,
        })
    }

    /// Makes the part file of a file `caller` receives.
    pub fn receive(
        &self,
        caller: &str,
        name: &str,
        size: u64,
    ) -> Result<(File, FileReceiveReply), Refusal> {
        if !file_name_ok(name) || size > MAX_FILE_BYTES {
            return Err(Refusal::Invalid);
        }
        let dir = self.folder(RECEIVE_AREA, &[])?;
        let mut receiving = lock(&self.receiving);
        let now = Instant::now();
        receiving.open.retain(|part| {
            let fresh = now.duration_since(part.since) < STALE;
            if !fresh {
                let _ = unlinkat(&dir, part_name(part.ticket), AtFlags::empty());
            }
            fresh
        });
        if receiving.open.iter().filter(|p| p.caller == caller).count() >= MAX_RECEIVING {
            return Err(Refusal::Limit);
        }
        receiving.last_ticket += 1;
        let ticket = receiving.last_ticket;
        let file = self
            .make(&dir, &part_name(ticket))
            .map_err(|_| Refusal::Storage)?;
        receiving.open.push(Part {
            caller: caller.to_owned(),
            ticket,
            name: name.to_owned(),
            size,
            since: now,
        });
        Ok((file, FileReceiveReply { ticket }))
    }

    /// Ends the receiving of `ticket`: the whole file gets its name, anything else goes.
    pub fn keep(&self, caller: &str, ticket: u64, keep: bool) -> Result<FileKeepReply, Refusal> {
        let part = {
            let mut receiving = lock(&self.receiving);
            let found = receiving
                .open
                .iter()
                .position(|p| p.ticket == ticket && p.caller == caller);
            receiving.open.swap_remove(found.ok_or(Refusal::Invalid)?)
        };
        let dir = self.folder(RECEIVE_AREA, &[])?;
        let hidden = part_name(ticket);
        let kept = if keep {
            self.name_part(&dir, &hidden, &part)
        } else {
            Ok(None)
        };
        if !matches!(kept, Ok(Some(_))) {
            let _ = unlinkat(&dir, hidden.as_str(), AtFlags::empty());
        }
        kept.map(|name| FileKeepReply {
            uri: name.map(|n| format!("files://{RECEIVE_AREA}/{}", percent_encode(&n))),
        })
    }

    /// Gives the whole part file a free name. The name is taken first by making it
    /// (`O_EXCL`), then the part file moves onto that empty file of ours.
    fn name_part(
        &self,
        dir: &OwnedFd,
        hidden: &str,
        part: &Part,
    ) -> Result<Option<String>, Refusal> {
        let stat = statat(dir, hidden, AtFlags::SYMLINK_NOFOLLOW).map_err(|_| Refusal::Storage)?;
        let whole = FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile
            && u64::try_from(stat.st_size) == Ok(part.size);
        if !whole {
            return Err(Refusal::Invalid);
        }
        for n in 1..=MAX_NAMES {
            let name = numbered(&part.name, n);
            match self.make(dir, &name) {
                Ok(_) => {
                    return match renameat(dir, hidden, dir, name.as_str()) {
                        Ok(()) => Ok(Some(name)),
                        Err(_) => {
                            let _ = unlinkat(dir, name.as_str(), AtFlags::empty());
                            Err(Refusal::Storage)
                        }
                    };
                }
                Err(Errno::EXIST) => {}
                Err(_) => return Err(Refusal::Storage),
            }
        }
        Err(Refusal::Limit)
    }

    /// What the person's choice at `place` gives an app that asked with `purpose`.
    fn open_for(&self, purpose: Purpose, place: &Place) -> Result<File, Refusal> {
        match purpose {
            Purpose::File => self.existing(place, OFlags::RDONLY).map(|(file, _)| file),
            Purpose::Edit => self.existing(place, OFlags::RDWR).map(|(file, _)| file),
            Purpose::Save => self.create(place),
            Purpose::Folder => Err(Refusal::Invalid),
        }
    }

    /// Answers every waiting app whose time is over: nothing was chosen.
    fn expire(picks: &mut Vec<Waiting>, now: Instant) {
        let mut i = 0;
        while i < picks.len() {
            if picks[i].until <= now {
                picks.swap_remove(i).cancel();
            } else {
                i += 1;
            }
        }
    }

    fn take_pick(&self, ticket: &str) -> Option<Waiting> {
        let mut picks = lock(&self.picks);
        Self::expire(&mut picks, Instant::now());
        let found = picks.iter().position(|w| w.ticket == ticket)?;
        Some(picks.swap_remove(found))
    }

    /// What `request` (`pick` or `pick_ticket`) wants, and where the window starts.
    fn asked(request: &IncomingRequest) -> Result<(Want, String), ErrorCode> {
        if request.method() == PickTicket::METHOD {
            decoded::<PickTicket>(request).map(|call| (Want::Ticket(call.service), call.start))
        } else {
            decoded::<Pick>(request).map(|call| (Want::Descriptor(call.purpose), call.start))
        }
    }

    /// The picker request for `purpose` at `start`: its ticket and the URI that starts
    /// Files with it.
    fn pick_request(purpose: Purpose, start: &str) -> Result<(String, String), Refusal> {
        if purpose == Purpose::Folder {
            return Err(Refusal::Invalid);
        }
        let start = if start.is_empty() { PICK_START } else { start };
        if start.len() > MAX_PLACE || start.chars().any(char::is_control) {
            return Err(Refusal::Invalid);
        }
        let ticket = random_ticket().ok_or(Refusal::Storage)?;
        let uri = filepick::request_uri(start, purpose, &ticket).ok_or(Refusal::Invalid)?;
        Ok((ticket, uri))
    }

    /// `launcher.pick` and `launcher.pick_ticket`: starts the Files window as the picker (`start_picker` gets the
    /// URI and says whether it started) and keeps `request` until [`Self::picked`].
    pub fn pick(&self, request: IncomingRequest, start_picker: &dyn Fn(&str) -> bool) {
        let asked = Self::asked(&request).and_then(|(want, start)| {
            Self::pick_request(want.shown(), &start)
                .map(|r| (want, r))
                .map_err(Refusal::code)
        });
        let (want, (ticket, uri)) = match asked {
            Ok(asked) => asked,
            Err(code) => {
                let _ = request.fail(code);
                return;
            }
        };
        let caller = request.caller().to_owned();
        {
            let mut picks = lock(&self.picks);
            let now = Instant::now();
            Self::expire(&mut picks, now);
            // an app waits for one choice: its older request ends as cancelled
            if let Some(old) = picks.iter().position(|w| w.caller == caller) {
                picks.swap_remove(old).cancel();
            }
            if picks.len() >= MAX_PICKS {
                let _ = request.fail(Refusal::Limit.code());
                return;
            }
            picks.push(Waiting {
                caller,
                ticket: ticket.clone(),
                want,
                request,
                until: now + Duration::from_secs(PICK_SECONDS),
            });
        }
        if !start_picker(&uri) {
            if let Some(waiting) = self.take_pick(&ticket) {
                let _ = waiting.request.fail(Refusal::Start.code());
            }
        }
    }

    /// What Files said (`files.picked`): the caller that waits with this ticket gets the
    /// chosen file as an open descriptor (or a ticket for its sender), or "cancelled".
    /// Any other ticket is ignored.
    pub fn picked(&self, picked: &Picked) {
        let Some(waiting) = self.take_pick(&picked.ticket) else {
            return;
        };
        let Some(choice) = &picked.choice else {
            return waiting.cancel();
        };
        let Waiting { want, request, .. } = waiting;
        let root = self.areas.as_ref();
        let Some(place) = root.and_then(|root| Place::parse(&choice.path, root)) else {
            let _ = request.fail(Refusal::Invalid.code());
            return;
        };
        let _ = match want {
            Want::Descriptor(purpose) => match self.open_for(purpose, &place) {
                Ok(file) => {
                    let name = Some(place.name);
                    request.reply_with_fds(&PickReply { name }, &[file.as_fd()])
                }
                Err(refusal) => request.fail(refusal.code()),
            },
            Want::Ticket(service) => match self.issue(&service, &place) {
                Ok(ticket) => request.reply(&PickTicketReply {
                    chosen: Some(ticket),
                }),
                Err(refusal) => request.fail(refusal.code()),
            },
        };
    }

    fn answer_receive(&self, request: IncomingRequest) -> Result<(), BusError> {
        let call = match decoded::<FileReceive>(&request) {
            Ok(call) => call,
            Err(code) => return request.fail(code),
        };
        let caller = request.caller().to_owned();
        match self.receive(&caller, &call.name, call.size) {
            Ok((file, reply)) => {
                let sent = request.reply_with_fds(&reply, &[file.as_fd()]);
                if sent.is_err() {
                    let _ = self.keep(&caller, reply.ticket, false);
                }
                sent
            }
            Err(refusal) => request.fail(refusal.code()),
        }
    }

    fn answer_send(&self, request: IncomingRequest) -> Result<(), BusError> {
        let caller = request.caller().to_owned();
        match decoded::<FileSend>(&request).map(|call| self.send(&caller, &call.ticket)) {
            Ok(Ok((file, reply))) => request.reply_with_fds(&reply, &[file.as_fd()]),
            Ok(Err(refusal)) => request.fail(refusal.code()),
            Err(code) => request.fail(code),
        }
    }

    /// Answers `file_ticket`, `file_send`, `file_receive`, `file_keep`, `pick` and
    /// `pick_ticket`.
    pub fn answer(&self, request: IncomingRequest, start_picker: &dyn Fn(&str) -> bool) {
        let _ = match request.method() {
            "file_send" => self.answer_send(request),
            "file_ticket" => request.respond::<FileTicket>(|call| {
                self.ticket(&call.service, &call.place)
                    .map_err(Refusal::code)
            }),
            "file_receive" => self.answer_receive(request),
            "file_keep" => {
                let caller = request.caller().to_owned();
                request.respond::<FileKeep>(|call| {
                    self.keep(&caller, call.ticket, call.keep)
                        .map_err(Refusal::code)
                })
            }
            "pick" | "pick_ticket" => return self.pick(request, start_picker),
            _ => request.fail(ErrorCode::UnknownMethod),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(text: &str) -> Option<(String, Vec<String>, String)> {
        Place::parse(text, Path::new("/data/ultar/areas")).map(|p| (p.area, p.folders, p.name))
    }

    #[test]
    fn a_place_is_a_file_below_a_known_area_however_it_is_written() {
        let want = Some((
            "documents".to_owned(),
            vec!["a b".to_owned()],
            "n.txt".to_owned(),
        ));
        assert_eq!(place("files://documents/a%20b/n.txt"), want);
        assert_eq!(place("/areas/documents/a b/n.txt"), want);
        assert_eq!(place("/data/ultar/areas/documents/a b/n.txt"), want);
    }

    #[test]
    fn nothing_outside_the_areas_is_a_place() {
        for bad in [
            "",
            "/etc/passwd",
            "/data/ultar/areas",
            "/data/ultar/areas/documents",
            "/data/ultar/areas/documents/",
            "/data/ultar/areasx/documents/a",
            "/data/ultar/areas/secret/a",
            "/data/ultar/areas/trash/a",
            "/data/ultar/areas/documents/../../launcher/state",
            "/areas/documents/./a",
            "/areas/documents//a",
            "files://documents/%2E%2E/a",
            "files://documents/a%2Fb",
            "files://documents/a%00",
            "files://documents/a?pick=file",
            "file:///data/ultar/areas/documents/a",
            "documents/a",
        ] {
            let parsed = place(bad);
            let harmless = parsed.as_ref().is_some_and(|p| p.2 == "a?pick=file");
            assert!(parsed.is_none() || harmless, "{bad:?} -> {parsed:?}");
        }
        let deep = format!("/areas/documents/{}x", "d/".repeat(MAX_DEPTH + 2));
        assert_eq!(place(&deep), None);
    }

    #[test]
    fn by_the_shipped_policy_only_the_mesh_sends_and_only_files_speaks_for_the_choice() {
        let policy = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../rootfs/etc/ultar/bus-policy.toml"
        );
        let admins = crate::service::Admins::load(Some(Path::new(policy)));
        assert!(admins.allows_files("system.mesh"));
        for other in ["system.shell", "app.files", "app.editor", "app.store"] {
            assert!(!admins.allows_files(other), "{other}");
        }
        assert!(admins.allows_choice("app.files"));
        for other in ["system.mesh", "system.shell", "system.agentd", "app.editor"] {
            assert!(!admins.allows_choice(other), "{other}");
        }
        // a ticket is made for a service that may send, never for the one who asks
        assert!(admins.sends_for("app.files", "system.mesh"));
        assert!(!admins.sends_for("system.mesh", "system.mesh"));
        assert!(!admins.sends_for("app.files", "app.editor"));
    }

    #[test]
    fn a_taken_name_gets_a_number() {
        assert_eq!(numbered("a.txt", 1), "a.txt");
        assert_eq!(numbered("a.txt", 2), "a (2).txt");
        assert_eq!(numbered("a", 3), "a (3)");
        assert_eq!(numbered(".x", 2), ".x (2)");
        assert_eq!(percent_encode("a b.txt"), "a%20b.txt");
    }
}
