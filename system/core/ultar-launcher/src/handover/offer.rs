//! What an app shows, offered for handing over to another device (`launcher.file_offer`): the
//! file the person chose for it, or a **draft** – what it changed and has not saved, a sealed
//! copy in memory. Neither goes anywhere before the person asked for it
//! (`launcher.file_offer_arm`), and a draft lies nowhere: the other device stores it when the
//! person there said yes, here it is gone with the app or the next offer.

use super::*;
use rustix::fs::{fcntl_get_seals, SealFlags};
use std::sync::Arc;
use ultar_bus::messages::launcher::{Armed, Offer, MAX_DRAFT_BYTES, MAX_OFFERS};

/// Most bytes the drafts of all apps may take together; the oldest goes first.
const MAX_DRAFTS: u64 = 2 * MAX_DRAFT_BYTES;

/// A sealed copy in memory and the name it shall get on the other device.
#[derive(Clone)]
struct Draft {
    file: Arc<File>,
    name: String,
    size: u64,
}

/// What an offer stands for.
#[derive(Clone)]
enum What {
    /// A file the person chose for the app, as it is when it is taken.
    Saved(Place),
    /// What the app has not saved.
    Draft(Draft),
}

/// What an app shows and offers for handing over.
struct Offered {
    id: String,
    caller: String,
    service: String,
    what: What,
}

#[derive(Default)]
pub(super) struct Offers {
    open: Vec<Offered>,
    /// Until when one offer can be redeemed: the person asked to hand over.
    armed: Option<Instant>,
}

impl Offers {
    /// Forgets the offers of `caller` (`None`: everything, and that the person asked).
    pub(super) fn forget(&mut self, caller: Option<&str>) {
        match caller {
            Some(caller) => self.open.retain(|o| o.caller != caller),
            None => *self = Offers::default(),
        }
    }

    /// Makes room for another offer of `caller` that holds `memory`: its own oldest goes, and
    /// the oldest drafts as long as all of them together would take more than they may.
    fn make_room(&mut self, caller: &str, memory: u64) {
        if self.open.iter().filter(|o| o.caller == caller).count() >= MAX_CHOSEN {
            if let Some(oldest) = self.open.iter().position(|o| o.caller == caller) {
                self.open.remove(oldest);
            }
        }
        while memory + self.open.iter().map(|o| o.what.memory()).sum::<u64>() > MAX_DRAFTS {
            let Some(oldest) = self.open.iter().position(|o| o.what.memory() > 0) else {
                return;
            };
            self.open.remove(oldest);
        }
    }
}

impl What {
    fn name(&self) -> &str {
        match self {
            What::Saved(place) => &place.name,
            What::Draft(draft) => &draft.name,
        }
    }

    /// The memory it holds here.
    fn memory(&self) -> u64 {
        match self {
            What::Saved(_) => 0,
            What::Draft(draft) => draft.size,
        }
    }

    /// Whether `other` takes its place: the same file, or the app's draft of now.
    fn replaced_by(&self, other: &What) -> bool {
        match (self, other) {
            (What::Saved(old), What::Saved(new)) => old == new,
            (What::Draft(_), What::Draft(_)) => true,
            _ => false,
        }
    }
}

impl Draft {
    /// `fd` as a draft called `name`: a file in memory that nobody – not the app either – can
    /// change, shorten or let grow any more.
    fn new(fd: &OwnedFd, name: &str) -> Result<Draft, Refusal> {
        let whole = SealFlags::SEAL | SealFlags::SHRINK | SealFlags::GROW | SealFlags::WRITE;
        let sealed = fcntl_get_seals(fd).is_ok_and(|seals| seals.contains(whole));
        let stat = fstat(fd).map_err(|_| Refusal::Invalid)?;
        let size = u64::try_from(stat.st_size).unwrap_or(u64::MAX);
        let fits = is_regular(stat.st_mode) && size <= MAX_DRAFT_BYTES;
        if !sealed || !fits || !file_name_ok(name) {
            return Err(Refusal::Invalid);
        }
        let own = fd.try_clone().map_err(|_| Refusal::Storage)?;
        Ok(Draft {
            file: Arc::new(File::from(own)),
            name: name.to_owned(),
            size,
        })
    }

    /// The draft for the sending service: an open file of its own (its place in the file is
    /// nobody else's), for reading only.
    fn open(&self) -> Result<(File, FileSendReply), Refusal> {
        use std::os::fd::AsRawFd;
        let number = u32::try_from(self.file.as_raw_fd()).map_err(|_| Refusal::Storage)?;
        let again = ultar_sys::own_descriptor_path(number);
        let flags = OFlags::RDONLY | OFlags::CLOEXEC;
        let fd = open(again, flags, Mode::empty()).map_err(|_| Refusal::Storage)?;
        let reply = FileSendReply {
            name: self.name.clone(),
            size: self.size,
            draft: true,
        };
        Ok((File::from(fd), reply))
    }
}

impl Handover {
    /// The place the address `named` says, and what a manifest calls the area it lies in.
    fn named_place(&self, named: &str) -> Option<(Place, String)> {
        let Some(on_drive) = named.strip_prefix("files://removable/") else {
            let place = Place::parse(named, self.areas.as_ref()?)?;
            let area = place.area.clone();
            return Some((place, area));
        };
        let drives = self.drives.as_ref()?;
        let path = drives.join(place::percent_decode(on_drive)?);
        let place = Place::parse_drive(path.to_str()?, drives)?;
        Some((place, crate::areas::DRIVES.to_owned()))
    }

    /// The place of the file `fd` is open on in one of the areas `own` that the app has itself:
    /// `named` is where the app says it lies, and only the very same file there counts.
    fn own_file(&self, fd: &OwnedFd, named: &str, own: &[String]) -> Option<Place> {
        let (place, area) = self.named_place(named)?;
        let shown = fstat(fd).ok()?;
        let its = is_regular(shown.st_mode) && own.contains(&area);
        (its && self.leads_to(&place, &shown)).then_some(place)
    }

    /// The place `named`, when the person chose it for `caller` to save a file there that the
    /// app makes itself.
    fn chosen_place(&self, caller: &str, named: &str) -> Option<Place> {
        let (place, _) = self.named_place(named)?;
        let chosen = lock(&self.chosen);
        let mut its = chosen.iter().filter(|c| c.caller == caller);
        its.any(|c| c.place == place).then_some(place)
    }

    /// What `caller` offers with `call`: the draft or the file `fd` is open on, or (`None`) the
    /// place the person chose for a file the app makes itself.
    fn what(
        &self,
        (caller, own): (&str, &[String]),
        call: &FileOffer,
        fd: Option<&OwnedFd>,
    ) -> Option<What> {
        let named = call.place.as_deref();
        let place = match (&call.draft, fd) {
            (Some(name), fd) => return Draft::new(fd?, name).ok().map(What::Draft),
            (None, None) => self.chosen_place(caller, named?),
            (None, Some(fd)) => (self.chosen_by(caller, fd, false).ok()).or_else(|| {
                let place = self.own_file(fd, named?, own)?;
                self.note_own(caller, &place);
                Some(place)
            }),
        };
        place.map(What::Saved)
    }

    /// `launcher.file_offer`: `caller` offers what `fd` is open on for handing over by
    /// `service` – the file it shows, or (`draft`: the name it shall get) a sealed copy of what
    /// it has not saved. The file is one the person chose for the app, or lies in one of the
    /// areas `own` it has itself. One offer per file and one draft per app (a new one replaces
    /// it), a bounded number per app.
    pub fn offer(
        &self,
        who: (&str, &[String]),
        call: &FileOffer,
        fd: Option<&OwnedFd>,
    ) -> Result<Offer, Refusal> {
        let what = self.what(who, call, fd).ok_or(Refusal::Invalid)?;
        let caller = who.0;
        let id = random_ticket().ok_or(Refusal::Storage)?;
        let name = what.name().to_owned();
        let mut offers = lock(&self.offers);
        offers
            .open
            .retain(|o| o.caller != caller || !o.what.replaced_by(&what));
        offers.make_room(caller, what.memory());
        if offers.open.len() >= MAX_OFFERS {
            return Err(Refusal::Limit);
        }
        offers.open.push(Offered {
            id: id.clone(),
            caller: caller.to_owned(),
            service: call.service.clone(),
            what,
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

    /// Redeems the offer `id` for `caller`: the offered file as it is now, or the draft, open
    /// for reading only – if the person asked to hand over, and then once.
    pub(super) fn send_offered(
        &self,
        caller: &str,
        id: &str,
    ) -> Result<(File, FileSendReply), Refusal> {
        let what = {
            let mut offers = lock(&self.offers);
            let mut open = offers.open.iter();
            let offered = open.find(|o| o.id == id && o.service == caller);
            let what = offered.map(|o| o.what.clone()).ok_or(Refusal::Invalid)?;
            let armed = offers.armed.take();
            if !armed.is_some_and(|until| until > Instant::now()) {
                return Err(Refusal::Invalid);
            }
            what
        };
        let place = match what {
            What::Saved(place) => place,
            What::Draft(draft) => return draft.open(),
        };
        let (file, size) = self.existing(&place, OFlags::RDONLY)?;
        let reply = FileSendReply {
            name: place.name,
            size,
            draft: false,
        };
        Ok((file, reply))
    }
}
