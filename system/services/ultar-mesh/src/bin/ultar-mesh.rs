//! `ultar-mesh` – the device mesh (see the library documentation).
//!
//! ```text
//! ultar-mesh --bus PATH --state DIR --inbox DIR [--name TEXT] [--kind WORD] [--port N]
//!            [--announce N|off] [--peer ADDR,ADDR] [--opener APP] [--share DIR,DIR] [--files own|launcher]
//!            [--jobs DIR] [--relay URL --relay-token-file PATH] [--compositor PATH]
//!            [--public-key-file PATH] [--binding-file PATH] [--activities PATH]
//!            [--voice opus|pcm]
//!            [--log-socket PATH] [--token-file PATH]
//! ```
//!
//! `--public-key-file`: where the public mesh key is written for the account service;
//! `--binding-file`: where that service puts the device key's statement about it
//! (`docs/archiv/DEVICE-IDENTITY.md` §4.1). Without them the mesh key is not bound, and without a
//! binding this device does not sign in at the relay (the relay asks for it).
//! `--activities`: where the apps' reports of what is open are kept while the mesh is off and
//! this service sleeps (below `/run`). `--voice pcm`: the voice of calls between devices is not
//! coded, as with a device of an older version (`src/voice.rs`; standard: Opus where both
//! devices have it).

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::net::{Ipv4Addr, SocketAddr};
use std::process::ExitCode;
use ultar_mesh::device::{default_capabilities, kind_from};
use ultar_mesh::net::{Announcing, PORT};
use ultar_mesh::node::Config;
use ultar_mesh::relay::Login;
use ultar_mesh::service::{list, Listen};
use ultar_mesh::MeshService;
use ultar_service::log::{Level, Record};
use ultar_svckit::args::CommonArgs;
use ultar_svckit::msg::Msg;

const OPTIONS: [&str; 18] = [
    "files",
    "compositor",
    "state",
    "inbox",
    "name",
    "kind",
    "port",
    "announce",
    "peer",
    "opener",
    "share",
    "jobs",
    "relay",
    "relay-token-file",
    "public-key-file",
    "binding-file",
    "activities",
    "voice",
];

/// The option `name` is the second of `words`; `false`: the first, or not given.
fn choice(args: &CommonArgs, name: &str, words: [&str; 2]) -> Result<bool, Msg> {
    match args.option(name) {
        None => Ok(false),
        Some(word) if word == words[0] => Ok(false),
        Some(word) if word == words[1] => Ok(true),
        Some(_) => Err(Msg::BadArguments),
    }
}

/// The kind of this device: the one given, else what the edition of the system says
/// (the service manager passes `ULTAR_EDITION`: phone, desktop or server).
fn kind_word(args: &CommonArgs) -> String {
    let edition = || std::env::var("ULTAR_EDITION").ok();
    let word = args.option("kind").map(str::to_owned).or_else(edition);
    word.unwrap_or_else(|| "desktop".to_owned())
}

/// The name other devices see until the settings answer ([`ultar_mesh::own_name`]): the one
/// given, else the machine's own name when the service manager passes it on (`HOSTNAME`), else
/// the kind of device.
fn name(args: &CommonArgs) -> String {
    let own = || std::env::var("HOSTNAME").ok();
    let name = args.option("name").map(str::to_owned).or_else(own);
    match name.as_deref().map(str::trim) {
        Some(name) if !name.is_empty() => name.to_owned(),
        _ => kind_word(args),
    }
}

fn listen(args: &CommonArgs) -> Result<Listen, Msg> {
    let port = match args.option("port") {
        Some(text) => text.parse().map_err(|_| Msg::BadArguments)?,
        None => PORT,
    };
    let announce = match args.option("announce") {
        Some("off") => None,
        Some(text) => Some(Announcing::broadcast(
            text.parse().map_err(|_| Msg::BadArguments)?,
        )),
        None => Some(Announcing::broadcast(PORT)),
    };
    let mut peers = Vec::new();
    for peer in list(args.option("peer").unwrap_or("")) {
        peers.push(peer.parse().map_err(|_| Msg::BadArguments)?);
    }
    // The relay needs the account's device token: read from the file before every connection
    // (the account service writes it at sign-in); without both options there is no relay.
    let token_file = args
        .path("relay-token-file")
        .map_err(|_| Msg::BadArguments)?;
    // It enters this device's mesh key only with the device key's binding for it.
    let binding_file = args.path("binding-file").map_err(|_| Msg::BadArguments)?;
    let relay = args
        .option("relay")
        .zip(token_file)
        .map(|(url, file)| Login {
            url: url.to_owned(),
            token: String::new(),
            token_file: Some(file),
            binding_file,
            name: name(args).into(),
            kind: kind_word(args),
        });
    Ok(Listen {
        bind: SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)),
        announce,
        peers,
        relay,
        jobs: args.path("jobs").map_err(|_| Msg::BadArguments)?,
        opener: args.option("opener").unwrap_or("files").to_owned(),
    })
}

fn main() -> ExitCode {
    // No kernel right: sockets above port 1024 and its own two folders.
    ultar_svckit::main("ultar-mesh", &OPTIONS, None, |args, log| {
        let state = args.required_path("state").map_err(|_| Msg::BadArguments)?;
        let inbox = args.required_path("inbox").map_err(|_| Msg::BadArguments)?;
        let kind = kind_from(&kind_word(args));
        let capabilities = default_capabilities(kind);
        let config = Config {
            name: name(args),
            kind,
            capabilities: capabilities.clone(),
            apps: Vec::new(),
            inbox,
            share: list(args.option("share").unwrap_or(""))
                .into_iter()
                .map(Into::into)
                .collect(),
            // A device with a screen may show its windows on another device (remote view).
            remote_view: capabilities.contains(&ultar_bus::messages::mesh::Capability::Screen),
        };
        // The shared clipboard goes through the compositor (right ui.clipboard-bridge).
        let compositor = args.path("compositor").map_err(|_| Msg::BadArguments)?;
        let key_out = args
            .path("public-key-file")
            .map_err(|_| Msg::BadArguments)?;
        let binding = args.path("binding-file").map_err(|_| Msg::BadArguments)?;
        let activities = args.path("activities").map_err(|_| Msg::BadArguments)?;
        // `--files launcher`: the launcher opens the person's files and hands them over open.
        let by_launcher = choice(args, "files", ["own", "launcher"])?;
        let opus = !choice(args, "voice", ["opus", "pcm"])?;
        let started = MeshService::start_in(config, &state, listen(args)?);
        let started = started.map(|mut s| {
            s.set_opus(opus);
            if !s.with_identity(key_out.as_deref(), binding) {
                // the account service cannot bind the mesh key; pairing works as before
                log.emit(Record::new(Level::Warn, "mesh.key_publish_failed"));
            }
            if let Some(file) = &activities {
                s.runtime_mut().node.activities_in(file);
            }
            let s = if by_launcher {
                s.with_launcher_files()
            } else {
                s
            };
            match compositor {
                Some(socket) => s.with_compositor(socket),
                None => s,
            }
        });
        started.map_err(|e| {
            // why the service does not start (init restarts it; the console has the code only)
            let record = Record::new(Level::Warn, "mesh.start_failed").word("step", e.step);
            log.emit(record.signed("errno", i64::from(e.errno)));
            Msg::State
        })
    })
}
