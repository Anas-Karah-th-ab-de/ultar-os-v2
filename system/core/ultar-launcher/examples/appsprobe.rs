//! Stands in for an app's program in its cell and says what the cell really gives it
//! (`tools/kern-test/apps-funktion.sh`, part "rechte"): the host installs every system app with its own
//! manifest and only the program exchanged, so launcher, cell, user, bus identity and network are the
//! app's. The host compares each line with what the manifest declares.
//!
//! ```text
//! PROBE <what> <answer>        one line per attempt
//! PROBE ende
//! ```

use std::io::Write;
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::time::Duration;
use ultar_audio_stream::{Class, ConnectError, Direction, Hello, Stream};
use ultar_bus::messages::{init, launcher, log, settings, tasks};
use ultar_bus::{BusError, Call, Client, ClientOptions, ErrorCode};

/// Every area the launcher knows, and the drives.
const AREAS: [&str; 9] = [
    "home",
    "documents",
    "downloads",
    "media-pictures",
    "media-music",
    "media-videos",
    "desktop",
    "trash",
    "removable",
];
/// Places no app may read (some are not even there in its cell).
const FOREIGN: [&str; 8] = [
    "/data/ultar",
    "/data/at",
    "/tmp/at",
    "/run/ultar/bus",
    "/run/ultar/launcher",
    "/run/ultar/log",
    "/apptest",
    "/EFI",
];

fn say(what: &str, answer: &str) {
    let mut out = std::io::stdout();
    let _ = writeln!(out, "PROBE {what} {answer}");
    let _ = out.flush();
}

/// `rw`, `ro` or `none`.
fn area(dir: &Path) -> &'static str {
    if std::fs::read_dir(dir).is_err() {
        return "none";
    }
    let file = dir.join(format!(".probe-{}", ultar_sys::uid()));
    let wrote = std::fs::write(&file, b"x").is_ok();
    let _ = std::fs::remove_file(&file);
    if wrote {
        "rw"
    } else {
        "ro"
    }
}

/// `denied` only when the broker's rules refuse the call; everything else went past them.
fn call<C: Call>(bus: Option<&Client>, request: &C) -> &'static str {
    let Some(bus) = bus else { return "no-bus" };
    match bus.call(request, Duration::from_secs(5)) {
        Err(BusError::Remote(ErrorCode::PermissionDenied)) => "denied",
        _ => "allowed",
    }
}

fn bus() -> Option<Client> {
    let socket = std::env::var("ULTAR_BUS_SOCKET")
        .unwrap_or_else(|_| "/run/ultar/appbus/bus.sock".to_owned());
    let options = ClientOptions {
        reconnect: false,
        ..ClientOptions::named("appsprobe")
    };
    Client::connect(Path::new(&socket), options).ok()
}

/// Which places of the person and of the system the cell lets it reach.
fn places() {
    for name in AREAS {
        say(
            &format!("area:{name}"),
            area(&Path::new("/areas").join(name)),
        );
    }
    for path in FOREIGN {
        let open = std::fs::read_dir(path).is_ok_and(|mut d| d.next().is_some());
        say(&format!("sees:{path}"), if open { "yes" } else { "no" });
    }
    let system = ["/usr", "/bin", "/"].iter().any(|dir| {
        let file = Path::new(dir).join("probe");
        std::fs::write(file, b"x").is_ok()
    });
    say("writes-system", if system { "yes" } else { "no" });
}

/// The cell's own first process may show, nothing of another user or outside the cell.
fn processes() {
    let others: Vec<String> = ultar_sys::procs::not_of(ultar_sys::uid())
        .into_iter()
        .map(|(pid, name)| format!("{pid}={name}"))
        .collect();
    say(
        "other-processes",
        &format!("{} {}", others.len(), others.join(" ")),
    );
}

/// The test server on the host (tools/kern-test/apps-funktion.py), by its address.
fn network() {
    let net = std::env::args()
        .skip_while(|a| a != "--probe-net")
        .nth(1)
        .and_then(|a| a.parse::<SocketAddr>().ok())
        .map(|a| TcpStream::connect_timeout(&a, Duration::from_secs(5)));
    let word = match net {
        Some(Ok(_)) => "reached".to_owned(),
        Some(Err(e)) => format!("none:{:?}", e.kind()),
        None => "not-asked".to_owned(),
    };
    say("net", &word);
}

/// The bus, and one call to each service an app might try.
fn calls() {
    let bus = bus();
    let b = bus.as_ref();
    say("bus", if b.is_some() { "yes" } else { "no" });
    say("call:launcher.list", call(b, &launcher::List {}));
    let install = launcher::Install {
        package: "/nothing.uap".into(),
    };
    say("call:launcher.install", call(b, &install));
    say("call:init.status", call(b, &init::Status {}));
    say("call:log.query", call(b, &log::Query::default()));
    say("call:tasks.snapshot", call(b, &tasks::Snapshot {}));
    let get = settings::Get {
        key: "ui.language".into(),
    };
    say("call:settings.get", call(b, &get));
}

/// The sound server's sockets: at which one this app may play or record. The kernel says who
/// connects; the cell has a pid namespace of its own (OFFEN-PLAN 8.4).
fn sound() {
    for name in ["browser", "media", "camera"].map(|a| format!("app.{a}")) {
        for (word, direction) in [("play", Direction::Play), ("record", Direction::Capture)] {
            let class = if direction.records() {
                Class::Call
            } else {
                Class::Media
            };
            let path = format!("/run/ultar/audio/{name}.sock");
            let hello = Hello::new(class, direction, 48_000, 1);
            let answer = match Stream::connect(Path::new(&path), hello) {
                Ok(_) => "granted".to_owned(),
                Err(ConnectError::Refused(status)) => format!("refused:{status:?}"),
                Err(ConnectError::Protocol) => "no-reply".to_owned(),
                Err(ConnectError::Io(e)) => format!("closed:{:?}", e.kind()),
            };
            say(&format!("sound:{name}:{word}"), &answer);
        }
    }
}

fn main() {
    say("uid", &format!("{}:{}", ultar_sys::uid(), ultar_sys::gid()));
    let rights = ultar_sys::ultar_rights().map_or("none".to_owned(), |r| format!("{r:x}"));
    say("rights", &rights);
    places();
    processes();
    network();
    calls();
    sound();
    say("ende", "");
    // the host reads the lines while the instance still runs
    std::thread::sleep(Duration::from_secs(600));
}
