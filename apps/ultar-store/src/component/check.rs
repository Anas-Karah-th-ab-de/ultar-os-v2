//! The device check of the components (OFFEN-PLAN 2.21a, `tools/foreign/geraet-bausteine.sh`):
//! `ultar-store --component-check [entry]` says in lines what the store server offers for this
//! device and what the device has, and installs the entry it is given exactly as the window
//! does – same catalogue, same files, same service. The administrator's question comes as always
//! and is answered by a person in the system dialog, never here.

use super::OpPhase;
use crate::action::{Command, StoreAction, StoreEvent};
use crate::backend::Backend;
use crate::state::Store;

/// Runs `commands` and all that follow from their events; `heard` sees every event.
fn work(
    backend: &dyn Backend,
    store: &mut Store,
    mut commands: Vec<Command>,
    heard: &mut dyn FnMut(&StoreEvent),
) {
    while !commands.is_empty() {
        let mut events = Vec::new();
        for command in commands.drain(..) {
            backend.run(command, &mut |event| {
                heard(&event);
                events.push(event);
            });
        }
        commands.extend(events.into_iter().flat_map(|event| store.event(event)));
    }
}

fn mebibytes(bytes: Option<u64>) -> u64 {
    bytes.unwrap_or(0) >> 20
}

/// What is offered, a line each; the number of entries.
fn offered(store: &Store, say: &mut dyn FnMut(String)) -> usize {
    let runtime = &store.catalog.runtime;
    let area = runtime.area.as_ref();
    say(
        area.map_or("BEREICH: der Dienst antwortet nicht".to_owned(), |a| {
            let version = if a.installed { &a.version } else { "keiner" };
            let (windows, android) = (u8::from(a.windows), u8::from(a.android));
            format!("BEREICH: {version} windows={windows} android={android}")
        }),
    );
    let components = store.catalog.data.as_ref().map(|d| &d.components[..]);
    let components = components.unwrap_or_default();
    for component in components {
        let entry = &component.entry;
        let installed = runtime.installed.iter().any(|i| i.id == entry.id);
        let version = entry.version.as_deref().unwrap_or("?");
        let size = mebibytes(Some(component.archive.size_archive));
        let state = if installed { "eingebaut" } else { "angeboten" };
        say(format!(
            "BAUSTEIN {}: {state}, {version}, {size} MiB",
            entry.id
        ));
    }
    components.len()
}

/// The check over `backend`: `true` when the store offers components and, with an `entry`
/// named, it is installed at the end. Every finding goes to `say` as a line.
pub fn run(backend: &dyn Backend, entry: Option<&str>, say: &mut dyn FnMut(String)) -> bool {
    let mut store = Store::new();
    let mut refused = None;
    let first = vec![Command::ReloadCatalog, Command::ReloadInstalled];
    work(backend, &mut store, first, &mut |event| {
        if let StoreEvent::CatalogLoaded(Err(e)) = event {
            refused = Some(e.message_key());
        }
    });
    if let Some(reason) = refused {
        say(format!("KATALOG: {reason}"));
    }
    if offered(&store, say) == 0 {
        say("BAUSTEINE: der Store bietet keinen an".to_owned());
        return false;
    }
    let Some(entry) = entry else { return true };
    let mut phase = None;
    let mut ended = None;
    let commands = store.act(StoreAction::Install(entry.to_owned()));
    work(backend, &mut store, commands, &mut |event| match event {
        StoreEvent::Phase { phase: now, .. } if phase != Some(*now) => {
            phase = Some(*now);
            say(match now {
                OpPhase::Download => "EINBAU: laden".to_owned(),
                OpPhase::Check => "EINBAU: pruefen".to_owned(),
                OpPhase::Confirm => "EINBAU: wartet auf das Kennwort im Systemdialog".to_owned(),
                OpPhase::Unpack => "EINBAU: auspacken".to_owned(),
            });
        }
        StoreEvent::OperationDone { result, .. } => {
            ended = Some(result.as_ref().err().map(|e| e.message_key()));
        }
        _ => {}
    });
    let installed = store
        .catalog
        .runtime
        .installed
        .iter()
        .any(|i| i.id == entry);
    match ended {
        Some(Some(reason)) => say(format!("EINBAU {entry}: {reason}")),
        None => say(format!(
            "EINBAU {entry}: nicht begonnen (unbekannt oder gesperrt)"
        )),
        Some(None) => {}
    }
    if installed {
        offered(&store, say);
        say(format!("EINBAU {entry}: OK"));
    }
    installed && ended == Some(None)
}
