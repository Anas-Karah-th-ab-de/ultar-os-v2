//! The file chooser portal (`org.freedesktop.portal.FileChooser`) for the programs of one cell:
//! GTK, Qt, Firefox and Chromium ask it instead of showing their own chooser, which would only see
//! the cell. It passes the question to the launcher; the person chooses in the Files window.

use super::bus::{Bus, PORTAL_UNIQUE};
use super::wire::{field, Msg, Reader, Writer, NO_REPLY};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};
use ultar_bus::cellfiles::Ask;
use ultar_bus::messages::filepick::Purpose;
use ultar_bus::messages::launcher::file_name_ok;

const CHOOSER: &str = "org.freedesktop.portal.FileChooser";
const REQUEST: &str = "org.freedesktop.portal.Request";
const OBJECT: &str = "/org/freedesktop/portal/desktop";
/// The version of the chooser's interface.
const VERSION: u32 = 3;
/// The end of a request: chosen, cancelled, something else.
const CHOSEN: u32 = 0;
const CANCELLED: u32 = 1;
const OTHER: u32 = 2;
/// How long an answer waits for its program to listen.
const PATIENCE: Duration = Duration::from_secs(2);

struct Pending {
    handle: String,
    to: String,
    /// A file to save into.
    new: bool,
    /// More than one file may come.
    several: bool,
    /// Where the program finds what came.
    uris: Vec<String>,
    /// A file came that could not be copied.
    lost: bool,
}

/// The portal.
#[derive(Default)]
pub struct Portal {
    pending: BTreeMap<u32, Pending>,
    /// Answers on their way, and since when.
    ended: Vec<(Instant, Msg)>,
    last: u32,
}

/// The address of `path`.
fn uri(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut out = "file://".to_owned();
    for b in path.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~".contains(b) {
            out.push(char::from(*b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// A name as the launcher takes it; what it would refuse is left out of the suggestion.
pub(super) fn suggestion(name: &str) -> String {
    let name: String = (name.chars())
        .map(|c| {
            if "/\\:".contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .take(120)
        .collect();
    let name = name.trim().trim_start_matches('.').trim().to_owned();
    if file_name_ok(&name) {
        name
    } else {
        "document".to_owned()
    }
}

fn unknown(msg: &Msg, what: &str) -> Msg {
    let name = format!("org.freedesktop.DBus.Error.{what}");
    msg.error(PORTAL_UNIQUE, &name, "not offered in this app's cell")
}

impl Portal {
    /// Answers the call `msg`; the question for the launcher, if it is one.
    pub fn call(&mut self, bus: &mut Bus, msg: &Msg) -> Option<Ask> {
        let (interface, member) = (msg.get(field::INTERFACE), msg.get(field::MEMBER));
        let answer = match (interface, member) {
            (CHOOSER, "OpenFile" | "SaveFile") => return self.ask(bus, msg, member == "SaveFile"),
            (REQUEST, "Close") => {
                let (path, sender) = (msg.get(field::PATH), msg.get(field::SENDER));
                self.pending
                    .retain(|_, p| p.handle != path || p.to != sender);
                msg.answer(PORTAL_UNIQUE)
            }
            ("org.freedesktop.DBus.Peer", "Ping") => msg.answer(PORTAL_UNIQUE),
            ("org.freedesktop.DBus.Properties", "Get" | "GetAll") => properties(msg, member),
            _ => unknown(msg, "UnknownMethod"),
        };
        if msg.flags & NO_REPLY == 0 {
            bus.send(answer);
        }
        None
    }

    fn ask(&mut self, bus: &mut Bus, msg: &Msg, new: bool) -> Option<Ask> {
        let mut body = Reader::new(&msg.body);
        let read = body.text().and_then(|_| body.text());
        let options = read.and_then(|_| body.options());
        let Some(options) = options.filter(|_| msg.get(field::SIGNATURE) == "ssa{sv}") else {
            bus.send(unknown(msg, "InvalidArgs"));
            return None;
        };
        let option = |name: &str| options.iter().find(|(n, _)| *n == name).map(|(_, v)| *v);
        self.last += 1;
        let id = self.last;
        let plain = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let token = option("handle_token").filter(|t| t.len() <= 128 && t.chars().all(plain));
        let token = token.map_or_else(|| format!("ultar{id}"), str::to_owned);
        let to = msg.get(field::SENDER).to_owned();
        let sender = to.trim_start_matches(':').replace('.', "_");
        let handle = format!("{OBJECT}/request/{sender}/{token}");
        let answer = msg.answer(PORTAL_UNIQUE);
        bus.send(answer.body("o", Writer::default().text(&handle)));
        let folder = option("directory") == Some("1");
        let several = !new && option("multiple") == Some("1");
        let pending = Pending {
            handle,
            to,
            new,
            several,
            uris: Vec::new(),
            lost: false,
        };
        self.pending.insert(id, pending);
        if folder {
            // no folder is ever handed over (as for every other app)
            self.end(bus, id, OTHER);
            return None;
        }
        let (purpose, name) = match (new, several) {
            (true, _) => (
                Purpose::Save,
                suggestion(option("current_name").unwrap_or("")),
            ),
            (false, true) => (Purpose::Several, String::new()),
            (false, false) => (Purpose::Edit, String::new()),
        };
        Some(Ask::Pick { id, purpose, name })
    }

    /// Whether the program still waits for the question `id`, and whether for a file to save into.
    pub fn waits(&self, id: u32) -> Option<bool> {
        self.pending.get(&id).map(|p| p.new)
    }

    /// The program finds a file the person chose at `path` (`None`: it could not be copied).
    pub fn file(&mut self, bus: &mut Bus, id: u32, path: Option<&Path>) {
        let Some(pending) = self.pending.get_mut(&id) else {
            return;
        };
        pending.uris.extend(path.map(uri));
        pending.lost |= path.is_none();
        if !pending.several {
            self.over(bus, id, false);
        }
    }

    /// No (more) file comes (`refused`: the question was not even asked).
    pub fn over(&mut self, bus: &mut Bus, id: u32, refused: bool) {
        let code = match self.pending.get(&id) {
            Some(p) if !p.uris.is_empty() => CHOSEN,
            Some(p) if !refused && !p.lost => CANCELLED,
            _ => OTHER,
        };
        self.end(bus, id, code);
    }

    fn end(&mut self, bus: &mut Bus, id: u32, code: u32) {
        let Some(Pending {
            handle, to, uris, ..
        }) = self.pending.remove(&id)
        else {
            return;
        };
        // The list is in every answer, empty without a file: GTK reads it without looking whether it
        // is there, and a GTK 4 program hangs for good if it is not
        let uris = uris.iter().map(String::as_str).filter(|_| code == CHOSEN);
        let body = Writer::default()
            .u32(code)
            .array(8, |w| w.entry().text("uris").signature("as").texts(uris));
        let msg = Msg::signal(PORTAL_UNIQUE, &to, &handle, REQUEST, "Response");
        self.ended.push((Instant::now(), msg.body("ua{sv}", body)));
        self.deliver(bus);
    }

    /// Sends the answers whose program listens; `true`: some still wait. Qt asks for the signals of
    /// a request only once it has heard of the request: an answer that comes at once (nobody could
    /// be asked) would be lost, and the program would wait for its dialog for ever.
    pub fn deliver(&mut self, bus: &mut Bus) -> bool {
        self.ended.retain(|(since, msg)| {
            let now = bus.hears(msg) || since.elapsed() >= PATIENCE;
            if now {
                bus.send(msg.clone());
            }
            !now
        });
        !self.ended.is_empty()
    }

    /// The launcher is gone: every open question ends.
    pub fn end_all(&mut self, bus: &mut Bus) {
        for id in self.pending.keys().copied().collect::<Vec<_>>() {
            self.end(bus, id, OTHER);
        }
    }
}

/// The one property there is: the version of the chooser. Asking for another portal's gets an
/// error, which tells the toolkits that it does not exist here.
fn properties(msg: &Msg, member: &str) -> Msg {
    let mut body = Reader::new(&msg.body);
    let interface = body.text().unwrap_or("");
    let answer = msg.answer(PORTAL_UNIQUE);
    let version = |w: Writer| w.signature("u").u32(VERSION);
    match (interface, member) {
        (CHOOSER, "Get") if body.text() == Some("version") => {
            answer.body("v", version(Writer::default()))
        }
        (CHOOSER, "GetAll") => {
            let all = Writer::default().array(8, |w| version(w.entry().text("version")));
            answer.body("a{sv}", all)
        }
        _ => unknown(msg, "UnknownProperty"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_suggested_name_is_one_the_launcher_takes() {
        assert_eq!(suggestion("Bericht 1.txt"), "Bericht 1.txt");
        assert_eq!(suggestion("../a/b:c"), "_a_b_c");
        assert_eq!(suggestion(""), "document");
        assert_eq!(suggestion("..."), "document");
        assert!(file_name_ok(&suggestion(&"م".repeat(300))));
        assert_eq!(uri(Path::new("/data/a b/م")), "file:///data/a%20b/%D9%85");
    }
}
