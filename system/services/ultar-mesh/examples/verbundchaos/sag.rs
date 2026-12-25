//! One command to a device: over its bus as the shell and Files would say it, or – to the device of
//! `rechner.rs` – as a line on its socket.
//!
//! ```text
//! an | aus                 switches the mesh
//! geraete                  the devices it knows: name, id, gekoppelt|fremd, direkt|relais|weg
//! abgewiesen               the paired devices it refuses, with the reason
//! code                     shows a pairing code
//! verweis                  shows one and prints what its QR code says
//! koppeln NAME CODE        joins the device that shows the code
//! entkoppeln NAME          forgets it
//! rechte NAME [steuern] [rechnen] [ablage]
//! tu NAME TEXT             asks the helper there to do something
//! ablage TEXT…             this text was copied here: devices that share the clipboard get it
//! sende NAME FILE          sends a file of the shared folder; prints how it ended (looks for
//!                          `SAG_WARTEN` seconds: where a person answers, not a stand-in)
//! verteilt TAG N ROUNDS    (rechner) N jobs on the devices that lend; one JSON line per result
//! ```

use super::{geraet, or, rechner, within, Outcome};
use std::path::Path;
use std::time::Duration;
use ultar_bus::messages::mesh::{
    ClipboardSet, Done, HandoffProgress, MeshState, OfferState, PairBegin, PairJoin, Peer,
    RelayStatus, Right, SendFile, SendOutcome, SetEnabled, SetRights, Unpair,
};
use ultar_bus::messages::mesh_remote::Act;
use ultar_bus::{Call, Client};
use ultar_mesh::trust::DEFAULT_RIGHTS;

const CALL: Duration = Duration::from_secs(10);
/// How long a device may take to come up, answer or finish.
const WAIT: Duration = Duration::from_secs(20);

/// Asks as soon as the service is there.
fn ask<C: Call>(client: &Client, call: &C) -> Outcome<C::Reply> {
    let mut last = String::new();
    let reply = within(WAIT, || match client.call(call, CALL) {
        Ok(reply) => Some(reply),
        Err(e) => {
            last = format!("{e:?}");
            None
        }
    });
    reply.ok_or_else(|| format!("{}: {last}", C::METHOD))
}

fn done(answer: Done) -> Outcome<()> {
    answer.ok.then_some(()).ok_or("abgelehnt".to_owned())
}

/// One line of `geraete`.
pub fn line(peer: &Peer, relayed: &[String]) -> String {
    let known = if peer.paired { "gekoppelt" } else { "fremd" };
    let way = match (peer.reachable, relayed.contains(&peer.id)) {
        (false, _) => "weg",
        (true, true) => "relais",
        (true, false) => "direkt",
    };
    format!("{} {} {known} {way}", peer.name, peer.id)
}

fn state(shell: &Client) -> Outcome<MeshState> {
    let states = or(shell.subscribe::<MeshState>(), "mesh.state")?;
    or(states.recv_timeout(WAIT), "mesh.state")
}

/// The id of the device called `name`.
fn id(shell: &Client, name: &str) -> Outcome<String> {
    let found = within(WAIT, || {
        let peers = state(shell).ok()?.peers;
        peers.into_iter().find(|p| p.name == name).map(|p| p.id)
    });
    found.ok_or_else(|| format!("{name}: nicht da"))
}

fn list(shell: &Client) -> Outcome<()> {
    let relay = or(shell.subscribe::<RelayStatus>(), "mesh.relay")?;
    let relayed = relay.recv_timeout(Duration::from_secs(1));
    let relayed = relayed.map(|r| r.relayed).unwrap_or_default();
    for peer in state(shell)?.peers {
        println!("{}", line(&peer, &relayed));
    }
    Ok(())
}

fn refused(shell: &Client) -> Outcome<()> {
    let relay = or(shell.subscribe::<RelayStatus>(), "mesh.relay")?;
    let refused = relay.recv_timeout(Duration::from_secs(1));
    let peers = state(shell)?.peers;
    for r in refused.map(|r| r.refused).unwrap_or_default() {
        let peer = peers.iter().find(|p| p.id == r.device);
        let name = peer.map_or(r.device.as_str(), |p| p.name.as_str());
        println!("{name} {:?}", r.reason);
    }
    Ok(())
}

fn join(shell: &Client, name: &str, code: &str) -> Outcome<()> {
    let device = id(shell, name)?;
    let call = PairJoin {
        device: device.clone(),
        code: code.to_owned(),
    };
    done(ask(shell, &call)?)?;
    let paired = within(Duration::from_secs(5), || {
        let peers = state(shell).ok()?.peers;
        let there = peers.iter().any(|p| p.id == device && p.paired);
        there.then_some(())
    });
    paired.ok_or("abgelehnt".to_owned())?;
    println!("gekoppelt");
    Ok(())
}

fn rights(words: &[&str]) -> Outcome<Vec<Right>> {
    let mut rights = DEFAULT_RIGHTS.to_vec();
    for word in words {
        rights.push(match *word {
            "steuern" => Right::Control,
            "rechnen" => Right::Compute,
            "ablage" => Right::Clipboard,
            other => return Err(format!("{other}: kein Recht")),
        });
    }
    Ok(rights)
}

/// Sends the file and waits for its end there.
fn send(dir: &Path, shell: &Client, name: &str, file: &str) -> Outcome<()> {
    let progress = or(shell.subscribe::<HandoffProgress>(), "progress")?;
    let call = SendFile {
        device: id(shell, name)?,
        ticket: dir.join("share").join(file).display().to_string(),
    };
    let files = geraet::client(dir, "app.files")?;
    match ask(&files, &call)? {
        SendOutcome::Offered { .. } => {}
        other => return Err(format!("{other:?}")),
    }
    let given = std::env::var("SAG_WARTEN").ok();
    let given = given.and_then(|s| s.parse().ok().map(Duration::from_secs));
    let end = within(given.unwrap_or(WAIT), || {
        let step = progress.try_recv().ok().flatten()?;
        (!matches!(step.state, OfferState::Asked | OfferState::Accepted)).then_some(step.state)
    });
    match end {
        Some(OfferState::Opened) => {
            println!("angekommen");
            Ok(())
        }
        other => Err(format!("{other:?}")),
    }
}

/// Says `command` to the device in `dir` and prints its answer.
pub fn say(dir: &Path, command: &[&str]) -> Outcome<()> {
    if dir.join(rechner::SOCKET).exists() {
        return rechner::ask(dir, command);
    }
    let shell = geraet::client(dir, "system.shell")?;
    match command {
        ["an"] => done(ask(&shell, &SetEnabled { enabled: true })?),
        ["aus"] => done(ask(&shell, &SetEnabled { enabled: false })?),
        ["geraete"] => list(&shell),
        ["abgewiesen"] => refused(&shell),
        ["code"] => {
            println!("{}", ask(&shell, &PairBegin)?.code);
            Ok(())
        }
        ["verweis"] => {
            let device = state(&shell)?.id;
            let code = ask(&shell, &PairBegin)?.code;
            println!("{}", PairJoin { device, code }.link());
            Ok(())
        }
        ["koppeln", name, code] => join(&shell, name, code),
        ["entkoppeln", name] => {
            let device = id(&shell, name)?;
            done(ask(&shell, &Unpair { device })?)
        }
        ["rechte", name, words @ ..] => {
            let (device, rights) = (id(&shell, name)?, rights(words)?);
            done(ask(&shell, &SetRights { device, rights })?)
        }
        ["tu", name, text] => {
            let (device, text) = (id(&shell, name)?, (*text).to_owned());
            let acted = or(shell.call(&Act { device, text }, WAIT), "act")?;
            let said = acted.steps.iter().map(|s| s.detail.as_str());
            println!("{} {}", acted.ok, said.collect::<Vec<_>>().join(";"));
            Ok(())
        }
        ["sende", name, file] => send(dir, &shell, name, file),
        ["ablage", words @ ..] => {
            let copied = ClipboardSet {
                text: words.join(" "),
                confidential: false,
            };
            done(ask(&geraet::client(dir, "system.probe")?, &copied)?)
        }
        _ => Err(format!("{command:?}: kein Befehl")),
    }
}
