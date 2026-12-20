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
use ultar_bus::messages::launcher::{
    Armed, Discarded, FileDiscard, FileOffer, FileOfferArm, Offer, SaveBegin, SaveBeginReply,
    SaveEnd, SaveEndReply, MAX_CHOSEN, MAX_OFFERS, MAX_SAVING,
};
use ultar_bus::{BusError, Call, ErrorCode, IncomingRequest};

mod answer;
mod pick;
mod receive;
mod save;

/// Start of the hidden name of a file that is still being received.
pub const PART_PREFIX: &str = ".ultar-part-";
/// Start of the hidden name of the copy a file is saved into before it replaces the file.
pub const SAVE_PREFIX: &str = ".ultar-save-";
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

/// A file of one of the person's areas: the area and the names below it – or a file on a
/// drive (a stick, a card, the disk of another system): then `area` is the drive's folder
/// below the drives root and the file is only ever handed over for reading.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Place {
    area: String,
    folders: Vec<String>,
    name: String,
    /// On a drive below the drives root, not in an area.
    drive: bool,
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
            drive: false,
        })
    }

    /// The file `text` names on a drive: a path below `drives_root` (what the Files window
    /// answers for a drive), at least the drive's folder and a name, without `.`, `..`,
    /// empty names or a trailing slash. `None` for anything else.
    pub fn parse_drive(text: &str, drives_root: &Path) -> Option<Self> {
        if text.len() > MAX_PLACE || text.chars().any(char::is_control) {
            return None;
        }
        let root = drives_root.to_str()?.trim_end_matches('/');
        if root.is_empty() {
            return None;
        }
        let rest = text.strip_prefix(root)?.strip_prefix('/')?;
        let mut names = Vec::new();
        for name in rest.split('/') {
            if !part_ok(name) || names.len() > MAX_DEPTH {
                return None;
            }
            names.push(name.to_owned());
        }
        let name = names.pop()?;
        let mut names = names.into_iter();
        let drive = names.next()?;
        Some(Self {
            area: drive,
            folders: names.collect(),
            name,
            drive: true,
        })
    }

    /// Whether the file lies on a drive (handed over for reading only).
    pub fn on_drive(&self) -> bool {
        self.drive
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
    /// The folder the person chose for received files: its area and the folders below
    /// (`None`: the downloads).
    into: Option<(String, Vec<String>)>,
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

/// A file the person chose for an app: handed over by the picker, or the one the app was
/// started to open. Only such a file can the app offer, save into or discard.
struct Chosen {
    caller: String,
    place: Place,
    /// Made by "save as" for this app (it may be discarded while it is empty).
    made: bool,
}

/// The file an app shows and offers for handing over.
struct Offered {
    id: String,
    caller: String,
    service: String,
    place: Place,
}

#[derive(Default)]
struct Offers {
    open: Vec<Offered>,
    /// Until when one offer can be redeemed: the person asked to hand over.
    armed: Option<Instant>,
}

/// A save into a handed-over file that is under way.
struct Saving {
    caller: String,
    ticket: u64,
    place: Place,
}

#[derive(Default)]
struct Saves {
    last: u64,
    open: Vec<Saving>,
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
    /// The folder the drives are mounted below (`None`: no file of a drive is handed over).
    drives: Option<PathBuf>,
    group: Option<u32>,
    receiving: Mutex<Receiving>,
    picks: Mutex<Vec<Waiting>>,
    tickets: Mutex<Vec<Issued>>,
    ticket_life: Duration,
    chosen: Mutex<Vec<Chosen>>,
    offers: Mutex<Offers>,
    saves: Mutex<Saves>,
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

/// The hidden name of the copy of save `ticket` (with this run's process id: a copy an
/// earlier run left behind is never in the way).
fn save_name(ticket: u64) -> String {
    format!("{SAVE_PREFIX}{}-{ticket}", std::process::id())
}

fn is_regular(mode: rustix::fs::RawMode) -> bool {
    FileType::from_raw_mode(mode) == FileType::RegularFile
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
    let n = rustix::rand::getrandom(&mut bytes, rustix::rand::GetRandomFlags::empty()).ok()?;
    if n != bytes.len() {
        return None;
    }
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
            drives: None,
            group,
            receiving: Mutex::default(),
            picks: Mutex::default(),
            tickets: Mutex::default(),
            ticket_life: Duration::from_secs(TICKET_SECONDS),
            chosen: Mutex::default(),
            offers: Mutex::default(),
            saves: Mutex::default(),
        };
        handover.remove_old_parts();
        handover
    }

    /// The same with tickets that are good for `life` instead of [`TICKET_SECONDS`].
    pub fn with_ticket_life(mut self, life: Duration) -> Self {
        self.ticket_life = life;
        self
    }

    /// The same with files on the drives below `drives_root` (`[paths] drives_root`): the
    /// person may choose one in the picker; it is handed over for reading only.
    pub fn with_drives(mut self, drives_root: Option<PathBuf>) -> Self {
        self.drives = drives_root;
        self
    }

    /// The person's choice `path` (what the Files window answers): a file of the areas, or
    /// one on a drive.
    fn place_of(&self, path: &str) -> Option<Place> {
        let in_area = self.areas.as_ref().and_then(|r| Place::parse(path, r));
        in_area.or_else(|| {
            let drives = self.drives.as_ref()?;
            Place::parse_drive(path, drives)
        })
    }

    /// The folder `place` lies in, each name opened without following a link.
    fn folder_of(&self, place: &Place) -> Result<OwnedFd, Refusal> {
        let root = match place.drive {
            true => self.drives.as_ref(),
            false => self.areas.as_ref(),
        };
        Self::below(root, &place.area, &place.folders)
    }

    /// The folder `folders` below `area`, each name opened without following a link.
    fn folder(&self, area: &str, folders: &[String]) -> Result<OwnedFd, Refusal> {
        Self::below(self.areas.as_ref(), area, folders)
    }

    fn below(root: Option<&PathBuf>, area: &str, folders: &[String]) -> Result<OwnedFd, Refusal> {
        let root = root.ok_or(Refusal::Invalid)?;
        // the root is the operator's path; from the area (or drive) on no link is followed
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
        let Some(found) = found else {
            drop(tickets);
            return self.send_offered(caller, ticket);
        };
        let issued = tickets.swap_remove(found);
        let (name, size) = (issued.name, issued.size);
        Ok((issued.file, FileSendReply { name, size }))
    }

    /// Remembers that the person chose `place` for `caller` (`made`: "save as" made it).
    fn remember(&self, caller: &str, place: &Place, made: bool) {
        let mut chosen = lock(&self.chosen);
        chosen.retain(|c| c.caller != caller || c.place != *place);
        let of_caller = |c: &Chosen| c.caller == caller;
        if chosen.iter().filter(|c| of_caller(c)).count() >= MAX_CHOSEN {
            if let Some(oldest) = chosen.iter().position(of_caller) {
                chosen.remove(oldest);
            }
        }
        chosen.push(Chosen {
            caller: caller.to_owned(),
            place: place.clone(),
            made,
        });
    }

    /// The app with the bus identity `identity` was started to open `uri` (Files, the
    /// shell or the mesh asked for it): a file of the person's areas named there counts
    /// as chosen for that app.
    pub fn opened_with(&self, identity: &str, uri: &str) {
        let file = uri.split(['#', '?']).next().unwrap_or(uri);
        let root = self.areas.as_ref();
        let place = root.and_then(|root| Place::parse(file, root));
        if let Some(place) = place.filter(|_| uri.starts_with("files://")) {
            self.remember(identity, &place, false);
        }
    }

    /// The place among those chosen for `caller` (`made_only`: those "save as" made) that
    /// `fd` is open on: a regular file with the device and inode of the file the launcher
    /// reaches itself at that place. A descriptor of anything else – a file nobody chose
    /// for this app, a file outside the areas, a folder, a device, a pipe – is no place.
    fn chosen_by(&self, caller: &str, fd: &OwnedFd, made_only: bool) -> Result<Place, Refusal> {
        let shown = fstat(fd).map_err(|_| Refusal::Invalid)?;
        if !is_regular(shown.st_mode) {
            return Err(Refusal::Invalid);
        }
        let places: Vec<Place> = lock(&self.chosen)
            .iter()
            .rev()
            .filter(|c| c.caller == caller && (c.made || !made_only))
            .map(|c| c.place.clone())
            .collect();
        let same = |place: &Place| {
            let own = self.existing(place, OFlags::RDONLY);
            let own = own.ok().and_then(|(file, _)| fstat(&file).ok());
            own.is_some_and(|own| own.st_dev == shown.st_dev && own.st_ino == shown.st_ino)
        };
        places.into_iter().find(same).ok_or(Refusal::Invalid)
    }

    /// `launcher.file_offer`: `caller` offers the file `fd` is open on for handing over by
    /// `service`. One offer per file (a new one replaces it), a bounded number per app.
    pub fn offer(&self, caller: &str, service: &str, fd: &OwnedFd) -> Result<Offer, Refusal> {
        let place = self.chosen_by(caller, fd, false)?;
        let id = random_ticket().ok_or(Refusal::Storage)?;
        let name = place.name.clone();
        let mut offers = lock(&self.offers);
        offers
            .open
            .retain(|o| o.caller != caller || o.place != place);
        let of_caller = |o: &Offered| o.caller == caller;
        if offers.open.iter().filter(|o| of_caller(o)).count() >= MAX_CHOSEN {
            if let Some(oldest) = offers.open.iter().position(of_caller) {
                offers.open.remove(oldest);
            }
        }
        if offers.open.len() >= MAX_OFFERS {
            return Err(Refusal::Limit);
        }
        offers.open.push(Offered {
            id: id.clone(),
            caller: caller.to_owned(),
            service: service.to_owned(),
            place,
        });
        Ok(Offer { offer: id, name })
    }

    /// `launcher.file_offer_arm`: the person asked to hand over; one offer can be redeemed
    /// until the time of a ticket is over.
    pub fn arm(&self) -> Armed {
        lock(&self.offers).armed = Some(Instant::now() + self.ticket_life);
        let seconds = self.ticket_life.as_secs();
        Armed { seconds }
    }

    /// Redeems the offer `id` for `caller`: the offered file as it is now, open for
    /// reading only – if the person asked to hand over, and then once.
    fn send_offered(&self, caller: &str, id: &str) -> Result<(File, FileSendReply), Refusal> {
        let place = {
            let mut offers = lock(&self.offers);
            let mut open = offers.open.iter();
            let offered = open.find(|o| o.id == id && o.service == caller);
            let place = offered.map(|o| o.place.clone()).ok_or(Refusal::Invalid)?;
            let armed = offers.armed.take();
            if !armed.is_some_and(|until| until > Instant::now()) {
                return Err(Refusal::Invalid);
            }
            place
        };
        let (file, size) = self.existing(&place, OFlags::RDONLY)?;
        let name = place.name;
        Ok((file, FileSendReply { name, size }))
    }

    /// `launcher.file_discard`: removes the file "save as" made for `caller` that `fd` is
    /// open on, while it is still empty.
    pub fn discard(&self, caller: &str, fd: &OwnedFd) -> Result<Discarded, Refusal> {
        let place = self.chosen_by(caller, fd, true)?;
        let dir = self.folder_of(&place)?;
        let name = place.name.as_str();
        let stat = statat(&dir, name, AtFlags::SYMLINK_NOFOLLOW).map_err(|_| Refusal::Invalid)?;
        if !is_regular(stat.st_mode) || stat.st_size != 0 {
            return Ok(Discarded { removed: false });
        }
        unlinkat(&dir, name, AtFlags::empty()).map_err(|_| Refusal::Storage)?;
        lock(&self.chosen).retain(|c| c.caller != caller || c.place != place);
        Ok(Discarded { removed: true })
    }
}

impl Handover {
    /// The app `caller` ended and no instance of it runs any more (OFFEN 9.15): every new
    /// file "save as" made for it that is still empty is removed (it never wrote and never
    /// discarded it), the hidden copies of saves it began and never ended are removed, and
    /// what was chosen for it or offered by it is forgotten. Gives the number of files
    /// removed.
    pub fn app_ended(&self, caller: &str) -> usize {
        let mut removed = 0;
        let chosen: Vec<Chosen> = {
            let mut all = lock(&self.chosen);
            let (mine, rest) = std::mem::take(&mut *all)
                .into_iter()
                .partition(|c| c.caller == caller);
            *all = rest;
            mine
        };
        for made in chosen.iter().filter(|c| c.made && !c.place.drive) {
            let Ok(dir) = self.folder_of(&made.place) else {
                continue;
            };
            let name = made.place.name.as_str();
            let empty = statat(&dir, name, AtFlags::SYMLINK_NOFOLLOW)
                .is_ok_and(|st| is_regular(st.st_mode) && st.st_size == 0);
            if empty && unlinkat(&dir, name, AtFlags::empty()).is_ok() {
                removed += 1;
            }
        }
        let saves: Vec<Saving> = {
            let mut all = lock(&self.saves);
            let (mine, rest) = std::mem::take(&mut all.open)
                .into_iter()
                .partition(|s| s.caller == caller);
            all.open = rest;
            mine
        };
        for saving in saves {
            let Ok(dir) = self.folder_of(&saving.place) else {
                continue;
            };
            if unlinkat(&dir, save_name(saving.ticket), AtFlags::empty()).is_ok() {
                removed += 1;
            }
        }
        lock(&self.offers).open.retain(|o| o.caller != caller);
        removed
    }
}

#[cfg(test)]
mod tests;
