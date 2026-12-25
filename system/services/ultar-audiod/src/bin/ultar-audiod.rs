//! `ultar-audiod` – the sound server (see the library documentation).
//!
//! ```text
//! ultar-audiod --bus PATH --state DIR [--root DIR] [--log-socket PATH] [--token-file PATH]
//!              [--policy FILE --stream-dir DIR --streams ID[:GID],...]
//!              [--device NODE [--cards FILE] | --alsa-play NODE [--alsa-capture NODE] | --play-file FILE --capture-file FILE]
//! ```
//! * `--root` is the directory the sound cards' controls are found below (`/`).
//! * `--device` is the kernel's card (`/dev/ultar/pcm`); with it the service keeps the
//!   kernel right `sound` and is the only holder of the card. `--cards` is what the kernel says of
//!   that card and the ones beside it (`/proc/ultar/ton`). `--alsa-play` (and
//!   `--alsa-capture`) name the ALSA stream nodes of a Linux card (`/dev/snd/pcmC0D0p`,
//!   `/dev/snd/pcmC0D0c`). `--play-file` and
//!   `--capture-file` make two plain files the card (development, tests).
//! * `--streams` lists the programs that get a stream socket below `--stream-dir`, one
//!   socket per identity (group `GID` may connect); what each may do comes from the bus
//!   policy `--policy` (`audio.play`, `audio.ring`, `audio.call`, `audio.capture`).

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use ultar_audiod::cards::Nodes;
use ultar_audiod::device::{AlsaDevice, Device, FileDevice, NodeDevice, SplitDevice};
use ultar_audiod::engine::{Engine, Opener};
use ultar_audiod::inputs::Choice;
use ultar_audiod::nodecards::NodeCards;
use ultar_audiod::sound::listeners;
use ultar_audiod::AudioService;
use ultar_bus::Policy;
use ultar_hal_linux::SoundCards;
use ultar_service::harden::{Right, RightSet};
use ultar_svckit::msg::Msg;
use ultar_svckit::CommonArgs;

/// The ALSA stream of output `id` (`card<N>`) for the stream `node` of the default card
/// (`pcmC<M>D<d>p` → `pcmC<N>D<d>p`), if that card has such a stream.
fn alsa_of(node: &Path, id: Option<&str>) -> PathBuf {
    let other = (|| {
        let n: u32 = id?.strip_prefix("card")?.parse().ok()?;
        let name = node.file_name()?.to_str()?;
        let rest = name.strip_prefix("pcmC")?;
        let tail = &rest[rest.find('D')?..];
        Some(node.with_file_name(format!("pcmC{n}{tail}"))).filter(|p| p.exists())
    })();
    other.unwrap_or_else(|| node.to_owned())
}

/// The Ultar kernel's sound nodes, if the command line names the default one.
fn nodes(args: &CommonArgs) -> Result<Option<Nodes>, Msg> {
    let path = |name| args.path(name).map_err(|_| Msg::BadArguments);
    let (node, report) = (path("device")?, path("cards")?);
    Ok(node.map(|n| match report {
        Some(report) => Nodes::new(&n).described_in(report),
        None => Nodes::new(&n),
    }))
}

/// The card as the command line names it (`None`: no sound server, only the controls).
fn opener(args: &CommonArgs, mic: &Choice) -> Result<Option<Opener>, Msg> {
    let bad = |_| Msg::BadArguments;
    if let Some(nodes) = nodes(args)? {
        let mic = mic.clone();
        // another output has its own node beside the default one, where the kernel offers one;
        // the microphone may be yet another card (inputs.rs)
        return Ok(Some(Box::new(move |id| {
            let other = id.and_then(|i| nodes.output(i));
            let play = NodeDevice::open(other.as_deref().unwrap_or(nodes.default_node()))?;
            let output = id.filter(|_| other.is_some());
            // a microphone that does not open leaves the card that plays as it is
            let split = ultar_audiod::inputs::mic_node(&nodes, &mic, output)
                .and_then(|p| NodeDevice::open(&p).ok());
            Ok(match split {
                Some(m) => Box::new(SplitDevice {
                    play: Box::new(play),
                    mic: Box::new(m),
                }) as Box<dyn Device>,
                None => Box::new(play),
            })
        })));
    }
    if let Some(play) = args.path("alsa-play").map_err(bad)? {
        let capture = args.path("alsa-capture").map_err(bad)?;
        return Ok(Some(Box::new(move |id| {
            let (play, capture) = (
                alsa_of(&play, id),
                capture.as_deref().map(|c| alsa_of(c, id)),
            );
            AlsaDevice::open(&play, capture.as_deref()).map(|d| Box::new(d) as Box<dyn Device>)
        })));
    }
    match (
        args.path("play-file").map_err(bad)?,
        args.path("capture-file").map_err(bad)?,
    ) {
        (Some(play), Some(capture)) => Ok(Some(Box::new(move |_| {
            FileDevice::open(&play, &capture).map(|d| Box::new(d) as Box<dyn Device>)
        }))),
        (None, None) => Ok(None),
        _ => Err(Msg::BadArguments),
    }
}

fn engine(args: &CommonArgs, mic: &Choice) -> Result<Option<Engine>, Msg> {
    let Some(opener) = opener(args, mic)? else {
        return Ok(None);
    };
    let specs = match args.option("streams") {
        Some(list) => {
            let dir = args
                .required_path("stream-dir")
                .map_err(|_| Msg::BadArguments)?;
            let policy = args
                .required_path("policy")
                .map_err(|_| Msg::BadArguments)?;
            let policy = Policy::load(&policy).map_err(|_| Msg::State)?;
            listeners(&dir, list, &policy).map_err(|_| Msg::BadArguments)?
        }
        None => Vec::new(),
    };
    let mut engine = Engine::new(specs, opener).map_err(|_| Msg::State)?;
    if let Some(nodes) = nodes(args)? {
        // calls may record from another card than everybody else (a headset)
        engine.set_call_mic(Box::new(move |id| {
            let mic = nodes.input(id);
            NodeDevice::open(&mic.ok_or(std::io::ErrorKind::NotFound)?)
                .map(|d| Box::new(d) as Box<dyn Device>)
        }));
    }
    Ok(Some(engine))
}

fn main() -> ExitCode {
    // The kernel right to the sound card is kept only by a service that holds the card.
    let holds_card = std::env::args().any(|a| a == "--device");
    let rights = holds_card.then(|| RightSet::of(&[Right::Sound]));
    ultar_svckit::main(
        "ultar-audiod",
        &[
            "state",
            "root",
            "policy",
            "device",
            "cards",
            "alsa-play",
            "alsa-capture",
            "play-file",
            "capture-file",
            "streams",
            "stream-dir",
        ],
        rights,
        |args, _| {
            let state = args.required_path("state").map_err(|_| Msg::BadArguments)?;
            let root = args
                .path("root")
                .map_err(|_| Msg::BadArguments)?
                .unwrap_or_else(|| "/".into());
            // the Ultar kernel's sound nodes have no control elements: the cards are the nodes
            // themselves, and volume and mute are applied to the sound
            let mic = Choice::default();
            let service = match nodes(args)? {
                Some(nodes) => AudioService::new(Box::new(NodeCards::new(nodes.clone())), state)
                    .with_software_volume()
                    .with_nodes(nodes, mic.clone()),
                None => AudioService::new(Box::new(SoundCards::new(root)), state),
            };
            Ok(match engine(args, &mic)? {
                Some(engine) => service.with_sound(engine),
                None => service,
            })
        },
    )
}
