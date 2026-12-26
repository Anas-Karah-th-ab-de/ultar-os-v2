//! The helper and the folder watch under the service manager (OFFEN-PLAN 5.10): Settings lists,
//! keeps, switches and deletes a routine of the helper (`agent.flows*`), has a folder of the
//! person's areas watched (`folders.watch`), and a new file there is told by the folder's id alone
//! (`folders.added`). A folder outside the areas is refused.

use crate::setup::Run;
use crate::wait;
use std::time::Duration;
use ultar_bus::messages::agent_flows::{
    FlowDelete, FlowPut, FlowPutOutcome, FlowSwitch, FlowTrigger, Flows,
};
use ultar_bus::messages::folder_watch::{FolderAdded, Watch, Watching};
use ultar_bus::messages::sysdialog::ActionSubject;
use ultar_bus::{Call, Client};

const CALL: Duration = Duration::from_secs(30);

fn call<C: Call>(client: &Client, c: &C, what: &str) -> Result<C::Reply, String> {
    wait(what, || client.call(c, CALL).ok())
}

/// The routines page of Settings against the real helper.
fn routines(settings: &Client) -> Result<(), String> {
    let list = call(settings, &Flows {}, "agent.flows")?;
    if list.kept_nowhere {
        return Err("the helper keeps nothing".into());
    }
    let put = FlowPut {
        name: "Leise".into(),
        trigger: FlowTrigger::Manual,
        words: "mute on=true".into(),
    };
    let kept = call(settings, &put, "agent.flow_put")?;
    if kept.outcome != FlowPutOutcome::Kept {
        return Err(format!("flow_put {:?}", kept.outcome));
    }
    let list = call(settings, &Flows {}, "agent.flows")?;
    let id = match list.flows.as_slice() {
        [one] if one.steps == [ActionSubject::new("mute", &[("on", "true")])] => one.id.clone(),
        other => return Err(format!("flows {other:?}")),
    };
    let off = FlowSwitch {
        id: id.clone(),
        on: false,
    };
    let deleted = call(settings, &off, "agent.flow_switch")?.ok
        && call(settings, &FlowDelete { id }, "agent.flow_delete")?.ok
        && call(settings, &Flows {}, "agent.flows")?.flows.is_empty();
    if !deleted {
        return Err("switch or delete".into());
    }
    println!("DIENSTE: helper routines listed, kept, switched and deleted");
    Ok(())
}

/// A folder of the areas watched; a new file is told by its id alone; outside refused.
fn folder(run: &Run, settings: &Client, follower: &Client) -> Result<(), String> {
    let inv = run.at("data/areas/documents/Rechnungen");
    std::fs::create_dir_all(&inv).map_err(|e| e.to_string())?;
    let added = follower
        .subscribe::<FolderAdded>()
        .map_err(|e| format!("subscribe: {e}"))?;
    let watch = |path: &std::path::Path| Watch {
        path: path.display().to_string(),
    };
    let Watching::Id(id) = call(settings, &watch(&inv), "folders.watch")? else {
        return Err("folder not watched".into());
    };
    let outside = call(settings, &watch(&run.at("etc")), "folders.watch")?;
    if outside != Watching::NotAllowed {
        return Err(format!("outside the areas: {outside:?}"));
    }
    // its first look notes what is there
    std::thread::sleep(Duration::from_secs(7));
    std::fs::write(inv.join("rechnung.pdf"), b"x").map_err(|e| e.to_string())?;
    let told = wait("folders.added", || added.try_recv().ok().flatten())?;
    if told.id != id {
        return Err(format!("told {told:?}"));
    }
    println!("DIENSTE: a new file in a watched folder told by its id alone");
    Ok(())
}

/// Both checks.
pub fn all(run: &Run) -> Result<(), String> {
    let settings = run.client("app.settings")?;
    let follower = run.client("app.chat")?;
    routines(&settings)?;
    folder(run, &settings, &follower)
}
