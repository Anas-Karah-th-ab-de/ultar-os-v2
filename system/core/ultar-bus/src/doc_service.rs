//! The service side of [`crate::messages::doc_actions`]: what the document apps share when
//! their program runs with `--helper` – the way onto the bus, the document an address names, and
//! the loop that answers one request at a time and leaves when nobody asks any more.
//!
//! An app only brings the two functions that work on its documents ([`Actions`]). They get a
//! request whose form was checked and the file's path; they never see the areas or the bus.

use crate::messages::doc_actions::{
    FindDocuments, FindFiles, Request, Told, Way, ERROR_ACTION, ERROR_ARGS, ERROR_PLACE, MAX_ARG,
};
use crate::{BusError, Client, ClientOptions, ErrorCode, IncomingRequest, Message};
use serde::de::DeserializeOwned;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

/// Seconds without a request after which the service leaves.
const IDLE_S: u64 = 120;
/// How long requests already on their way are waited for after the name is given back.
const DRAIN: Duration = Duration::from_millis(150);

/// One action on the document at a path: what there is to tell, or an `ERROR_…` code.
pub type Work = fn(&Request, &Path) -> Result<Told, u32>;

/// Looks for words across all documents below the areas, or for files by their name.
pub type Search = fn(&str, &Path) -> Result<Told, u32>;

/// What an app does for the helper.
#[derive(Clone, Copy)]
pub struct Actions {
    /// The app: its id and the name of its service.
    pub app: &'static str,
    /// The actions that only look.
    pub look: Work,
    /// The actions that write the file (`None`: the app has none).
    pub change: Option<Work>,
    /// Words across all documents below the areas (`None`: the app does not offer it).
    pub find: Option<Search>,
    /// Files by their name below the areas (`None`: the app does not offer it).
    pub files: Option<Search>,
}

/// The file `place` names below `areas`, when it is a plain file and nothing on the way to it
/// is a link (a link could lead out of the person's areas, into the app's own data).
pub fn document(areas: &Path, place: &str) -> Option<PathBuf> {
    if !crate::messages::office::place_ok(place) || place.contains(['#', '?']) {
        return None;
    }
    let mut path = areas.to_path_buf();
    for part in place.strip_prefix("files://")?.split('/') {
        if part.is_empty() {
            continue;
        }
        path.push(decoded(part)?);
        let kind = std::fs::symlink_metadata(&path).ok()?.file_type();
        if kind.is_symlink() {
            return None;
        }
    }
    path.is_file().then_some(path)
}

/// One part of an address with its `%XX` resolved; `None`: an escape that is none, or no text.
pub fn decoded(part: &str) -> Option<String> {
    let mut out = Vec::with_capacity(part.len());
    let mut bytes = part.bytes();
    while let Some(b) = bytes.next() {
        if b != b'%' {
            out.push(b);
            continue;
        }
        let digit = |b: Option<u8>| char::from(b?).to_digit(16);
        let (high, low) = (digit(bytes.next())?, digit(bytes.next())?);
        out.push(u8::try_from(high * 16 + low).ok()?);
    }
    String::from_utf8(out).ok()
}

/// Does what `request` asks over `way`, after its form and its document were checked.
pub fn act(actions: &Actions, areas: &Path, way: Way, request: &Request) -> Result<Told, u32> {
    if let Some(code) = request.refused(actions.app, way) {
        return Err(code);
    }
    let work = match way {
        Way::Look => actions.look,
        Way::Change => actions.change.ok_or(ERROR_ACTION)?,
        Way::Window | Way::Find | Way::Files => return Err(ERROR_ACTION),
    };
    work(
        request,
        &document(areas, &request.place).ok_or(ERROR_PLACE)?,
    )
}

/// A request on the wire: the calls of the contract are all one [`Request`].
#[derive(serde::Serialize, serde::Deserialize)]
struct Asked(Request);

/// Answers a search: `words` is what the request asks for (`None`: it cannot be read).
fn searched(search: Search, areas: &Path, words: Option<String>, incoming: IncomingRequest) {
    let _ = match words {
        Some(words) if words.len() <= MAX_ARG => match search(&words, areas) {
            Ok(told) => incoming.reply(&told),
            Err(code) => incoming.fail(ErrorCode::Service(code)),
        },
        Some(_) => incoming.fail(ErrorCode::Service(ERROR_ARGS)),
        None => incoming.fail(ErrorCode::BadPayload),
    };
}

fn answer(actions: &Actions, areas: &Path, incoming: IncomingRequest) {
    if let Some(find) = actions.find.filter(|_| incoming.method() == "find") {
        let asked = incoming.decode_raw::<FindDocuments>().ok();
        let asked = asked.filter(|_| incoming.version() == FindDocuments::VERSION);
        return searched(find, areas, asked.map(|a| a.words), incoming);
    }
    if let Some(files) = actions.files.filter(|_| incoming.method() == "files") {
        let asked = incoming.decode_raw::<FindFiles>().ok();
        let asked = asked.filter(|_| incoming.version() == FindFiles::VERSION);
        return searched(files, areas, asked.map(|a| a.name), incoming);
    }
    let way = match incoming.method() {
        "look" => Way::Look,
        "change" if actions.change.is_some() => Way::Change,
        _ => {
            let _ = incoming.fail(ErrorCode::UnknownMethod);
            return;
        }
    };
    let asked: Option<Asked> = (incoming.version() == Told::VERSION)
        .then(|| decode(&incoming))
        .flatten();
    let _ = match asked.map(|Asked(request)| act(actions, areas, way, &request)) {
        Some(Ok(told)) => incoming.reply(&told),
        Some(Err(code)) => incoming.fail(ErrorCode::Service(code)),
        None => incoming.fail(ErrorCode::BadPayload),
    };
}

fn decode<T: DeserializeOwned>(incoming: &IncomingRequest) -> Option<T> {
    incoming.decode_raw::<T>().ok()
}

struct Options {
    bus: PathBuf,
    areas: PathBuf,
    token: Option<String>,
}

fn options(mut args: impl Iterator<Item = String>) -> Option<Options> {
    let env = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let mut bus = env("ULTAR_BUS_SOCKET");
    let mut areas = env("ULTAR_AREAS").unwrap_or_else(|| PathBuf::from("/areas"));
    let mut token = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--helper" => {}
            "--bus" => bus = Some(args.next()?.into()),
            "--areas" => areas = args.next()?.into(),
            "--token-file" => {
                let text = std::fs::read_to_string(args.next()?).ok()?;
                token = Some(text.trim().to_owned());
            }
            // the same arguments as the window's, which mean nothing here
            "--compositor" | "--lang" | "--data" => {
                args.next()?;
            }
            "--allow-root" => {}
            _ => return None,
        }
    }
    Some(Options {
        bus: bus?,
        areas,
        token,
    })
}

fn idle() -> Duration {
    let given = std::env::var("ULTAR_HELPER_IDLE_S").ok();
    let seconds = given.and_then(|v| v.parse::<u64>().ok());
    Duration::from_secs(
        seconds
            .filter(|s| (1..=86_400).contains(s))
            .unwrap_or(IDLE_S),
    )
}

/// Whether the program was started as the service (`--helper`) and not as the window.
pub fn wanted() -> bool {
    std::env::args().skip(1).any(|a| a == "--helper")
}

/// The service program of an app: registers its name, answers one request at a time and ends
/// after a while without one; the next caller has the launcher start it again. `args` are the
/// program's arguments: `--bus PATH` (default `$ULTAR_BUS_SOCKET`), `--areas DIR` (default
/// `$ULTAR_AREAS`, `/areas`), `--token-file FILE` only where the bus knows its clients by token
/// (tests). `$ULTAR_HELPER_IDLE_S`: seconds of quiet before it leaves (default 120).
pub fn main(actions: &Actions, args: impl Iterator<Item = String>) -> ExitCode {
    serve(actions.app, args, |areas, request| {
        answer(actions, areas, request);
    })
}

/// The same loop for a service `name` of another app: `answer` gets each request (and where the
/// areas are).
pub fn serve(
    name: &str,
    args: impl Iterator<Item = String>,
    mut answer: impl FnMut(&Path, IncomingRequest),
) -> ExitCode {
    let Some(options) = options(args) else {
        eprintln!("{name} --helper [--bus PATH] [--areas DIR] [--token-file FILE]");
        return ExitCode::from(64);
    };
    // no reconnecting: a service without its bus has nobody to serve; it ends
    let client_options = ClientOptions {
        token: options.token,
        reconnect: false,
        connect_retry_for: Duration::from_secs(5),
        ..ClientOptions::named(name)
    };
    let client = match Client::connect(&options.bus, client_options) {
        Ok(client) => client,
        Err(error) => {
            eprintln!("{name}: bus: {error}");
            return ExitCode::from(69);
        }
    };
    let endpoint = match client.register(name) {
        Ok(endpoint) => endpoint,
        Err(error) => {
            eprintln!("{name}: register: {error}");
            return ExitCode::from(77);
        }
    };
    let idle = idle();
    loop {
        match endpoint.recv_timeout(idle) {
            Ok(request) => answer(&options.areas, request),
            Err(BusError::Timeout) => {
                // give the name back, answer what was already on its way, and end
                if client.release(name).is_err() {
                    return ExitCode::FAILURE;
                }
                while let Ok(request) = endpoint.recv_timeout(DRAIN) {
                    answer(&options.areas, request);
                }
                return ExitCode::SUCCESS;
            }
            Err(_) => return ExitCode::FAILURE,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::messages::doc_actions::{PDF, SHEET};

    fn seen(request: &Request, path: &Path) -> Result<Told, u32> {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
        Ok(Told::done(&format!(
            "{} {}",
            request.action,
            name.unwrap_or_default()
        )))
    }

    const READER: Actions = Actions {
        app: PDF,
        look: seen,
        change: None,
        find: None,
        files: None,
    };

    #[test]
    fn only_plain_files_below_the_areas_are_documents() {
        let dir = std::env::temp_dir().join(format!("doc-service-{}", std::process::id()));
        let documents = dir.join("documents/a b");
        std::fs::create_dir_all(&documents).unwrap();
        std::fs::write(documents.join("x.pdf"), b"x").unwrap();
        std::fs::write(dir.join("key"), b"secret").unwrap();
        std::os::unix::fs::symlink(dir.join("key"), documents.join("link.pdf")).unwrap();
        std::os::unix::fs::symlink(&dir, dir.join("documents/up")).unwrap();
        let found = document(&dir, "files://documents/a%20b/x.pdf");
        assert_eq!(found, Some(documents.join("x.pdf")));
        for bad in [
            "files://documents/a%20b",
            "files://documents/a%20b/none.pdf",
            "files://documents/a%20b/link.pdf",
            "files://documents/up/key",
            "files://documents/../key",
            "files://documents/a%20b/x.pdf#page=1",
        ] {
            assert_eq!(document(&dir, bad), None, "{bad}");
        }
        let ask = Request {
            action: "copy_text".into(),
            place: "files://documents/a%20b/x.pdf".into(),
            args: Vec::new(),
        };
        let told = act(&READER, &dir, Way::Look, &ask).unwrap();
        assert_eq!(told.text, "copy_text x.pdf");
        assert_eq!(act(&READER, &dir, Way::Change, &ask), Err(ERROR_ACTION));
        let link = Request {
            place: "files://documents/a%20b/link.pdf".into(),
            ..ask
        };
        assert_eq!(act(&READER, &dir, Way::Look, &link), Err(ERROR_PLACE));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_app_without_changes_takes_none() {
        let sheet = Actions {
            app: SHEET,
            ..READER
        };
        let write = Request {
            action: "add_sheet".into(),
            place: "files://documents/a.xlsx".into(),
            args: vec![("name".into(), "x".into())],
        };
        let nowhere = Path::new("/nonexistent");
        assert_eq!(act(&sheet, nowhere, Way::Change, &write), Err(ERROR_ACTION));
    }
}
