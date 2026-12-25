//! What an app shows, offered for handing over to another device of the person ("continue on
//! another device", `docs/archiv/integration/mesh-handoff.md`): the file a document lives in, or a draft
//! of what was changed and not saved. The offer gives nothing until the person asks to hand over.

use std::fs::File;
use std::io::Write;
use std::os::fd::AsFd;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use ultar_bus::messages::launcher::{FileOffer, MAX_DRAFT_BYTES};
use ultar_bus::{BusError, Client, ErrorCode};

/// Longest wait for the launcher when the shown file is offered (best effort, on the
/// window's thread).
const OFFER_TIME: Duration = Duration::from_millis(300);
/// How long a document must not have changed before it is offered as a draft: typing does not
/// write the whole document again with every key. So long for a large one; one that is written
/// quickly goes after [`DRAFT_SOON`].
pub const DRAFT_REST: Duration = Duration::from_millis(1500);
/// The shortest rest: who types and goes on elsewhere at once takes the last word along.
pub const DRAFT_SOON: Duration = Duration::from_millis(400);
/// The rest is so many times what the last draft took of the window's time.
const REST_PER_WORK: u32 = 20;
/// How often in a row a launcher that does not answer in [`OFFER_TIME`] (a busy device) is asked
/// again, each time after twice as long as the time before.
const MOST_LATE: u32 = 6;
/// The bus identity of the service that sends files to the person's devices.
pub const SENDER: &str = "system.mesh";

/// Where a document starts to count its changes: every document of this process counts in a
/// range of its own, so no two ever have the same number ([`Offering::draft`]).
pub fn first_change() -> u64 {
    static DOCUMENTS: AtomicU64 = AtomicU64::new(0);
    DOCUMENTS.fetch_add(1, Ordering::Relaxed) << 32
}

/// Names the open `file` itself (device and inode), for [`Offering::id`].
pub fn file_key(file: &File) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let meta = file.metadata().ok()?;
    Some(format!("file:{}:{}", meta.dev(), meta.ino()))
}

/// How an offer went.
enum Offered {
    /// Its id.
    Taken(String),
    /// Not such a file, or nobody takes offers here.
    Refused,
    /// No answer in time.
    Late,
}

impl Offered {
    fn id(self) -> Option<String> {
        match self {
            Offered::Taken(id) => Some(id),
            Offered::Refused | Offered::Late => None,
        }
    }
}

fn offered(
    bus: &Client,
    file: Option<&File>,
    (draft, place): (Option<&str>, Option<&str>),
) -> Offered {
    let call = FileOffer {
        service: SENDER.to_owned(),
        draft: draft.map(str::to_owned),
        place: place.map(str::to_owned),
    };
    let fds: Vec<_> = file.into_iter().map(File::as_fd).collect();
    match bus.call_with_fds(&call, &fds, OFFER_TIME) {
        Ok((offer, _)) => Offered::Taken(offer.offer),
        // (the launcher starts again)
        Err(BusError::Remote(ErrorCode::UnknownService)) => Offered::Late,
        Err(BusError::Remote(_)) => Offered::Refused,
        Err(_) => Offered::Late,
    }
}

/// Offers the file at `address` in an area the app has itself (`file` is open on it), or the
/// place there the person chose to save at (`None`: the app makes the file itself).
pub(crate) fn offer_at(bus: &Client, address: &str, file: Option<&File>) -> Option<String> {
    offered(bus, file, (None, Some(address))).id()
}

/// Offers the app's open `file` for handing over to another device: the launcher checks
/// that it is a file the person chose for this app and answers with the offer's id – what
/// the app reports as its activity's file. `None`: no offer (no launcher, not such a file).
/// The offer gives nothing until the person asks to hand over.
pub fn offer(bus: &Client, file: &File) -> Option<String> {
    offered(bus, Some(file), (None, None)).id()
}

/// Offers `bytes` – what a save would write – as a draft that gets the name `name` on the other
/// device. `None`: no offer (no launcher, too large, a name no file can have).
pub fn offer_draft(bus: &Client, name: &str, bytes: &[u8]) -> Option<String> {
    drafted(bus, name, bytes).id()
}

fn drafted(bus: &Client, name: &str, bytes: &[u8]) -> Offered {
    let small = bytes.len() as u64 <= MAX_DRAFT_BYTES;
    match small.then(|| sealed(bytes)) {
        Some(Ok(copy)) => offered(bus, Some(&copy), (Some(name), None)),
        _ => Offered::Refused,
    }
}

/// A copy of `bytes` in memory that nobody can change any more: what the person hands over is
/// what they saw, and the launcher may keep it.
fn sealed(bytes: &[u8]) -> std::io::Result<File> {
    use rustix::fs::{fcntl_add_seals, memfd_create, MemfdFlags, SealFlags};
    let flags = MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING;
    let mut file = File::from(memfd_create("ultar-draft", flags)?);
    file.write_all(bytes)?;
    let whole = SealFlags::SEAL | SealFlags::SHRINK | SealFlags::GROW | SealFlags::WRITE;
    fcntl_add_seals(&file, whole)?;
    Ok(file)
}

/// The offer of what an app shows; the launcher is asked again only when the app shows
/// another file, or changed what it shows.
#[derive(Default)]
pub struct Offering {
    /// What the offer stands for: a file, or a document and its change.
    shown: Option<String>,
    id: Option<String>,
    /// The document the offer is of.
    document: Option<String>,
    /// The change that shall be offered once it stood for a while, and since when.
    waits: Option<(u64, Duration)>,
    /// How often in a row the launcher did not answer in time.
    late: u32,
    /// Not before then is it asked again about a saved file.
    again: Option<Instant>,
    /// How long the last draft took.
    work: Duration,
}

impl Offering {
    /// How long to wait before the launcher is asked (again).
    fn rest(&self) -> Duration {
        (self.work * REST_PER_WORK).clamp(DRAFT_SOON, DRAFT_REST) * (1 << self.late)
    }

    /// The offer's id for the file the app shows now. `shown` names that file for the app
    /// (its address or name; `None`: nothing to offer), `open` opens it when it has to be
    /// offered.
    pub fn id(
        &mut self,
        bus: &Client,
        shown: Option<&str>,
        open: impl FnOnce() -> Option<File>,
    ) -> Option<String> {
        self.id_at(bus, (shown, None), open)
    }

    /// Like [`Offering::id`] for an app that has areas of the person's files itself: `place` is
    /// the file's address there (`files://media-music/a.mp3`), so that a file nobody chose one by
    /// one – the next song of an album – can go too.
    pub fn id_at(
        &mut self,
        bus: &Client,
        (shown, place): (Option<&str>, Option<&str>),
        open: impl FnOnce() -> Option<File>,
    ) -> Option<String> {
        if self.document.as_deref() != shown {
            *self = Offering {
                document: shown.map(str::to_owned),
                ..Offering::default()
            };
        }
        let due = self.again.is_none_or(|at| Instant::now() >= at);
        if self.shown.as_deref() != shown && due {
            let file = shown.and_then(|_| open());
            match file.map(|f| offered(bus, Some(&f), (None, place))) {
                Some(Offered::Late) if self.late < MOST_LATE => {
                    self.again = Some(Instant::now() + self.rest());
                    self.late += 1;
                }
                answer => {
                    self.id = answer.and_then(Offered::id);
                    self.shown = shown.map(str::to_owned);
                    (self.late, self.again) = (0, None);
                }
            }
        }
        self.id.clone()
    }

    /// The offer's id for a document with changes that are **not saved**: `file` names the file
    /// it lives in (as in [`Offering::id`]; `None`: it was never saved), `change` differs after
    /// every change (counted from [`first_change`]), `now` is any clock that runs on, `content`
    /// gives the name the file shall get and what a save would write. Offered once nothing
    /// changed for a while ([`DRAFT_SOON`] to [`DRAFT_REST`]); until then, and when no draft can
    /// be made of it, what was offered of this document before stands – the saved file, or an
    /// older draft.
    pub fn draft(
        &mut self,
        bus: &Client,
        (file, change): (Option<&str>, u64),
        now: Duration,
        content: impl FnOnce() -> Option<(String, Vec<u8>)>,
    ) -> Option<String> {
        let unnamed = || format!("new {}", change >> 32);
        let document = file.map_or_else(unnamed, str::to_owned);
        if self.document.as_ref() != Some(&document) {
            *self = Offering {
                document: Some(document.clone()),
                ..Offering::default()
            };
        }
        let shown = format!("{document} #{change}");
        if self.shown.as_ref() == Some(&shown) {
            return self.id.clone();
        }
        let since = match self.waits {
            Some((waits, since)) if waits == change => since,
            _ => {
                self.late = 0;
                now
            }
        };
        self.waits = Some((change, since));
        if now.saturating_sub(since) >= self.rest() {
            let begun = Instant::now();
            let made = content().map(|(name, bytes)| drafted(bus, &name, &bytes));
            self.work = begun.elapsed();
            if matches!(made, Some(Offered::Late)) && self.late < MOST_LATE {
                self.waits = Some((change, now));
                self.late += 1;
                return self.id.clone();
            }
            self.shown = Some(shown);
            self.id = made.and_then(Offered::id).or(self.id.take());
            self.late = 0;
        }
        self.id.clone()
    }
}
