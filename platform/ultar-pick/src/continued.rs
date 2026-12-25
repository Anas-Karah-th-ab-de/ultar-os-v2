//! What a document app tells the device mesh about what it shows (`mesh.set_activity`), so that
//! the person can go on with it on another device: the same for every app – the title, the place
//! the person is at, and the file or the draft that travels ([`Offering`]). It is said again only
//! when it changed; the mesh may be asleep or away, nothing here waits for it.

use crate::offering::offer_at;
use crate::Offering;
use std::fs::File;
use std::time::Duration;
use ultar_bus::messages::mesh::{Activity, SetActivity};
use ultar_bus::Client;

/// How long the person stays at a place before the mesh hears of it: not every key is a call.
pub const SETTLED: Duration = Duration::from_millis(700);
/// Longest wait for the mesh's answer to [`opened`].
const SAID_TIME: Duration = Duration::from_millis(500);

/// What an app shows now.
#[derive(Clone, Copy, Debug, Default)]
pub struct Showing<'a> {
    /// The document's name, as the question on the other device shows it.
    pub title: &'a str,
    /// The place the person is at, behind the document's address, or behind `files:///` when it
    /// has none here (`files:///#line=3`, `files://documents/a.pdf#page=2`).
    pub place: Option<&'a str>,
    /// Names the saved file the document lives in (`None`: none); another text for every file.
    pub file: Option<&'a str>,
    /// There are changes that are not saved: a number that differs after every change, counted
    /// from [`crate::first_change`] in every document.
    pub unsaved: Option<u64>,
}

#[derive(PartialEq, Eq)]
struct Said {
    title: String,
    place: Option<String>,
    file: Option<String>,
}

/// Tells the mesh what one window of an app shows; when the window goes, that it shows nothing
/// any more.
pub struct Continued {
    app: &'static str,
    offering: Offering,
    said: Option<Said>,
    /// The place the person is at, and since when.
    at: (Option<String>, Duration),
    /// Whom it was said to.
    bus: Option<Client>,
}

/// Says what this process's window shows (`None`: nothing that can go on elsewhere).
fn say(bus: &Client, activity: Option<Activity>) {
    let window = Some(std::process::id());
    let _ = bus.tell(&SetActivity { activity, window });
}

impl Continued {
    /// For the app with the id `app` (as it names itself to the compositor).
    pub fn new(app: &'static str) -> Continued {
        Continued {
            app,
            offering: Offering::default(),
            said: None,
            at: (None, Duration::ZERO),
            bus: None,
        }
    }

    /// Tells what is shown now, when that changed; `now` is any clock that runs on. `open` opens
    /// the saved file when it has to be offered, `draft` gives the name the file shall get on the
    /// other device and what a save would write.
    pub fn tell(
        &mut self,
        bus: &Client,
        now: Duration,
        shows: Showing<'_>,
        open: impl FnOnce() -> Option<File>,
        draft: impl FnOnce() -> Option<(String, Vec<u8>)>,
    ) {
        let address = shows.place.and_then(|place| place.split('#').next());
        let address = address.filter(|address| *address != "files:///");
        let file = match shows.unsaved {
            Some(change) => (self.offering).draft(bus, (shows.file, change), now, draft),
            None => (self.offering).id_at(bus, (shows.file, address), open),
        };
        if self.at.0.as_deref() != shows.place {
            self.at = (shows.place.map(str::to_owned), now);
        }
        // the first word also ends what an earlier window with this number left behind
        let first = self.bus.is_none();
        self.bus.get_or_insert_with(|| bus.clone());
        if file.is_none() && address.is_none() {
            // nothing here can go on elsewhere: what was said before is about something else
            if self.said.take().is_some() || first {
                say(bus, None);
            }
            return;
        }
        let rests = now.saturating_sub(self.at.1) >= SETTLED;
        let same = |said: &Said| {
            let place = said.place.as_deref() == shows.place || !rests;
            said.file == file && said.title == shows.title && place
        };
        if self.said.as_ref().is_some_and(same) {
            return;
        }
        let said = Said {
            title: shows.title.to_owned(),
            place: shows.place.map(str::to_owned),
            file,
        };
        let activity = Activity {
            app: self.app.to_owned(),
            title: said.title.clone(),
            uri: said.place.clone(),
            file: said.file.clone(),
        };
        say(bus, Some(activity));
        self.said = Some(said);
    }
}

impl Drop for Continued {
    fn drop(&mut self) {
        if let (Some(bus), Some(_)) = (&self.bus, &self.said) {
            say(bus, None);
        }
    }
}

/// For a program from another system that opens and saves files by path (Ultar Office) and is
/// asked by nobody afterwards: tells that the app `app` shows the file at `address`
/// (`files://documents/a.docx`), which `file` is open on – `None`: the person chose that place to
/// save at, and the program makes the file itself. It counts for a window whose title names the
/// file. `false`: there is no mesh, or the file is none the app may hand over.
pub fn opened(
    bus: &Client,
    app: &str,
    (address, title): (&str, &str),
    file: Option<&File>,
) -> bool {
    let Some(offer) = offer_at(bus, address, file) else {
        return false;
    };
    let activity = Activity {
        app: app.to_owned(),
        title: title.to_owned(),
        uri: Some(address.to_owned()),
        file: Some(offer),
    };
    let set = SetActivity {
        activity: Some(activity),
        window: None,
    };
    // an answer is waited for: the caller may end right after this
    bus.call(&set, SAID_TIME).is_ok_and(|done| done.ok)
}
