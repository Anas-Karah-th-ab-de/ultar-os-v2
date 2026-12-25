//! `ultar-office-agent` – the `[service]` program of Ultar Office: the bus service `office`
//! for the local helper (see `ultar_office_suite::agent`). It runs in the app's cell with the
//! app's bus identity, handles one call at a time, and leaves by itself after a while without
//! a call; the helper asks the launcher to start it when it is needed again.
//!
//! `--bus PATH` (default `$ULTAR_BUS_SOCKET`); `--token-file FILE` only where the bus knows
//! its clients by token (tests); `--allow-root` is accepted and means nothing here.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use ultar_bus::messages::office::{
    self, Change, Describe, Described, Description, Read, Reply, ToolList, Tools,
};
use ultar_bus::{BusError, Call, Client, ClientOptions, ErrorCode, IncomingRequest};
use ultar_office_suite::agent::{self, Failure, PROGRAM_ENV};
use ultar_office_suite::run::{list, run, Office};
use ultar_office_suite::{describe, plan, Place};

/// Seconds without a call after which the service leaves.
const IDLE_S: u64 = 120;
/// Environment variable with other seconds of quiet (1 to 86400).
const IDLE_ENV: &str = "ULTAR_OFFICE_IDLE_S";
/// Environment variable with a shorter time limit of one call, in milliseconds.
const TIME_ENV: &str = "ULTAR_OFFICE_TIME_MS";
/// How long calls already on their way are waited for after the name is given back.
const DRAIN: Duration = Duration::from_millis(150);

fn var(name: &str, default: &str) -> String {
    std::env::var(name)
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| default.to_owned())
}

fn number(name: &str, range: std::ops::RangeInclusive<u64>, default: u64) -> u64 {
    let given = std::env::var(name).ok().and_then(|v| v.parse::<u64>().ok());
    given.filter(|n| range.contains(n)).unwrap_or(default)
}

struct Options {
    bus: PathBuf,
    token: Option<String>,
}

fn options(mut args: impl Iterator<Item = String>) -> Option<Options> {
    let mut bus = std::env::var_os("ULTAR_BUS_SOCKET").map(PathBuf::from);
    let mut token = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--bus" => bus = Some(PathBuf::from(args.next()?)),
            "--token-file" => {
                token = Some(
                    std::fs::read_to_string(args.next()?)
                        .ok()?
                        .trim()
                        .to_owned(),
                )
            }
            "--allow-root" => {}
            _ => return None,
        }
    }
    Some(Options { bus: bus?, token })
}

/// The office program as the cell gives it: the same program, data area and language as the
/// starter's, limited by the contract.
fn office() -> Option<Office> {
    let place = Place {
        app: PathBuf::from(var("ULTAR_OFFICE_APP", "/app")),
        data: PathBuf::from(var("ULTAR_OFFICE_DATA", "/data")),
        areas: PathBuf::from(var("ULTAR_AREAS", "/areas")),
        app_id: var("ULTAR_APP_ID", office::APP),
        language: var("ULTAR_LANG", "ar"),
    };
    let backups = place.data.join("backups");
    let start = plan(&place, &[]).ok()?;
    // Another program (tests, development) is started as it is, the package's through its loader.
    let other = std::env::var_os(PROGRAM_ENV).filter(|p| !p.is_empty());
    let lead = if other.is_some() {
        Vec::new()
    } else {
        start.args[..start.lead].to_vec()
    };
    let program = other.map_or(start.program, PathBuf::from);
    let mut office = Office::new(program, place.areas, start.env);
    office.lead = lead;
    office.backups = Some(backups);
    // the limit of the contract can be shortened, never raised
    office.time = Duration::from_millis(number(
        TIME_ENV,
        50..=office::TIME_LIMIT_MS,
        office::TIME_LIMIT_MS,
    ));
    Some(office)
}

/// The service's answer to a call that was run and has no result.
fn code(failure: &Failure) -> ErrorCode {
    ErrorCode::Service(match failure {
        Failure::Time => office::ERROR_TIME,
        Failure::Size => office::ERROR_SIZE,
        Failure::Tool(_) | Failure::Program => office::ERROR_PROGRAM,
    })
}

fn one(
    office: &Office,
    change: bool,
    tool: &str,
    args: &str,
    place: &str,
) -> Result<Reply, ErrorCode> {
    let job = agent::job(change, tool, args, place, &office.areas)
        .map_err(|refusal| ErrorCode::Service(refusal.code()))?;
    match run(office, &job) {
        Ok(result) => Ok(Reply {
            result,
            error: String::new(),
        }),
        Err(Failure::Tool(error)) => Ok(Reply {
            result: String::new(),
            error,
        }),
        Err(failure) => Err(code(&failure)),
    }
}

/// The tools asked for, from the program's own list; it is asked for that list once.
fn described(
    office: &Office,
    known: &mut Vec<Described>,
    names: &[String],
) -> Result<Description, ErrorCode> {
    if known.is_empty() {
        *known = list(office).map_err(|failure| code(&failure))?;
    }
    Ok(describe::chosen(known, names))
}

fn serve(office: &Office, known: &mut Vec<Described>, request: IncomingRequest) {
    let method = request.method().to_owned();
    let _ = if method == Tools::METHOD {
        request.respond(|call: Tools| Ok::<ToolList, ErrorCode>(office::tool_list(call.kind)))
    } else if method == Describe::METHOD {
        request.respond(|call: Describe| described(office, known, &call.tools))
    } else if method == Read::METHOD {
        // reading never runs the program in a way that could change a file
        request.respond(|call: Read| one(office, false, &call.tool, &call.args, &call.place))
    } else if method == Change::METHOD {
        request.respond(|call: Change| one(office, true, &call.tool, &call.args, &call.place))
    } else {
        request.fail(ErrorCode::UnknownMethod)
    };
}

/// `ultar-office-agent link <address>`: tells the person, through the system's notifications, that the address of
/// a link was copied (the app has no network and starts no other app; the window's client put it on the clipboard).
fn link(mut args: impl Iterator<Item = String>) -> ExitCode {
    let (Some(address), Some(options)) = (args.next(), options(args)) else {
        eprintln!("ultar-office-agent link ADDRESS [--bus PATH] [--token-file FILE]");
        return ExitCode::from(64);
    };
    let Some(post) = ultar_office_suite::link_notice(&address) else {
        return ExitCode::from(65);
    };
    let client_options = ClientOptions {
        token: options.token,
        reconnect: false,
        connect_retry_for: Duration::from_secs(2),
        ..ClientOptions::named("ultar-office-link")
    };
    match Client::connect(&options.bus, client_options)
        .and_then(|client| client.call(&post, Duration::from_secs(5)))
    {
        Ok(_) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ultar-office-agent: link: {error}");
            ExitCode::from(69)
        }
    }
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1).peekable();
    if args.peek().is_some_and(|first| first == "link") {
        args.next();
        return link(args);
    }
    let Some(options) = options(args) else {
        eprintln!("ultar-office-agent [--bus PATH] [--token-file FILE]");
        return ExitCode::from(64);
    };
    let Some(office) = office() else {
        eprintln!("ultar-office-agent: no place");
        return ExitCode::from(66);
    };
    let idle = Duration::from_secs(number(IDLE_ENV, 1..=86_400, IDLE_S));
    // No reconnecting: a service without its bus has nobody to serve; it ends, and the next
    // caller has it started again.
    let client_options = ClientOptions {
        token: options.token,
        reconnect: false,
        connect_retry_for: Duration::from_secs(5),
        ..ClientOptions::named("ultar-office-agent")
    };
    let client = match Client::connect(&options.bus, client_options) {
        Ok(client) => client,
        Err(error) => {
            eprintln!("ultar-office-agent: bus: {error}");
            return ExitCode::from(69);
        }
    };
    let endpoint = match client.register(office::SERVICE) {
        Ok(endpoint) => endpoint,
        Err(error) => {
            eprintln!("ultar-office-agent: register: {error}");
            return ExitCode::from(77);
        }
    };
    let mut known = Vec::new();
    loop {
        match endpoint.recv_timeout(idle) {
            Ok(request) => serve(&office, &mut known, request),
            Err(BusError::Timeout) => {
                // Nobody needed the service: give the name back, answer what was already on
                // its way, and end. The next caller has it started again.
                if client.release(office::SERVICE).is_err() {
                    return ExitCode::FAILURE;
                }
                while let Ok(request) = endpoint.recv_timeout(DRAIN) {
                    serve(&office, &mut known, request);
                }
                return ExitCode::SUCCESS;
            }
            Err(_) => return ExitCode::FAILURE,
        }
    }
}
