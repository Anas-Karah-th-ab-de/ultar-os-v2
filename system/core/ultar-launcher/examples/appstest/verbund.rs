//! `@<n> verbund …`: the device mesh of the test with two machines (`tools/kern-test/apps_fern.py`,
//! OFFEN-PLAN 11.18). Asked as the shell, whose calls the page of the paired devices in Settings
//! uses too.
//!
//! ```text
//! an              switches it on
//! zeigt           shows a pairing code: `code=<six digits>`
//! nimmt <code>    pairs with the device the mesh found: `mit=<its name>`
//! darf            the paired device may control this one
//! stand           `<name> gekoppelt=<…> erreichbar=<…> rechte=<n>` per device, `;` between them
//! ```

use super::CALL;
use std::time::Duration;
use ultar_bus::messages::mesh::{
    MeshState, PairBegin, PairJoin, Peer, Right, SetEnabled, SetRights,
};
use ultar_bus::{Client, TypedSubscription};

/// The mesh as it is now (the topic is retained).
fn state(shell: &Client) -> Result<MeshState, String> {
    let states: TypedSubscription<MeshState> = shell.subscribe().map_err(|e| e.to_string())?;
    states
        .recv_timeout(Duration::from_secs(10))
        .map_err(|e| format!("mesh.state: {e}"))
}

fn one(shell: &Client, which: impl Fn(&Peer) -> bool) -> Result<Peer, String> {
    let peers = state(shell)?.peers;
    let found = peers.into_iter().find(|p| which(p));
    found.ok_or_else(|| "no such device".into())
}

pub(super) fn run(shell: &Client, word: &str, more: &str) -> Result<String, String> {
    let done = |ok: bool| match ok {
        true => Ok(String::new()),
        false => Err("refused".to_owned()),
    };
    match word {
        "an" => {
            let on = SetEnabled { enabled: true };
            done(shell.call(&on, CALL).map_err(|e| e.to_string())?.ok)
        }
        "zeigt" => {
            let shown = shell.call(&PairBegin, CALL).map_err(|e| e.to_string())?;
            Ok(format!("code={}", shown.code))
        }
        "nimmt" => {
            let peer = one(shell, |p| !p.paired)?;
            let join = PairJoin {
                device: peer.id,
                code: more.trim().to_owned(),
            };
            done(shell.call(&join, CALL).map_err(|e| e.to_string())?.ok)?;
            Ok(format!("mit={}", peer.name))
        }
        "darf" => {
            let peer = one(shell, |p| p.paired)?;
            let mut rights = peer.rights;
            rights.extend([Right::View, Right::Control]);
            rights.sort_unstable();
            rights.dedup();
            let device = peer.id;
            let set = SetRights { device, rights };
            done(shell.call(&set, CALL).map_err(|e| e.to_string())?.ok)
        }
        "stand" => {
            let line = |p: &Peer| {
                let (name, rights) = (&p.name, p.rights.len());
                let (paired, near) = (p.paired, p.reachable);
                format!("{name} gekoppelt={paired} erreichbar={near} rechte={rights}")
            };
            let all: Vec<String> = state(shell)?.peers.iter().map(line).collect();
            Ok(all.join("; "))
        }
        _ => Err("verbund an|zeigt|nimmt <code>|darf|stand".into()),
    }
}
