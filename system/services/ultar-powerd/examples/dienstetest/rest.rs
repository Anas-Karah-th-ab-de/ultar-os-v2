//! Services that nobody needs rest and come back with the next call (OFFEN-PLAN 3.6): the shipped
//! files under the real service manager on this kernel. Only their patience is shorter here
//! ([`crate::setup::RESTING`]).

use crate::setup::{Run, RESTING};
use crate::{load, steps, wait};
use std::time::Duration;
use ultar_bus::messages::init::{ServiceState, Status};
use ultar_bus::messages::volumes::VolumesState;
use ultar_bus::Client;

/// The state of the services this is about.
fn states(admin: &Client) -> Vec<(String, ServiceState)> {
    let all = admin.call(&Status {}, Duration::from_secs(5));
    let all = all.map(|r| r.services).unwrap_or_default();
    let ours = |name: &str| RESTING.contains(&name);
    let ours = all.into_iter().filter(|s| ours(&s.name));
    ours.map(|s| (s.name, s.state)).collect()
}

/// Everybody goes to rest, and every one answers the next question (who answers is awake).
pub fn check(run: &Run, admin: &Client, shell: &Client, lock: &Client) -> Result<(), String> {
    let mut seen = Vec::new();
    let rest = wait("services at rest", || {
        seen = states(admin);
        let asleep = |s: &(String, ServiceState)| s.1 == ServiceState::Resting;
        (seen.len() == RESTING.len() && seen.iter().all(asleep)).then_some(())
    });
    if let Err(e) = rest {
        // a drive is the one reason to stay awake that is not seen here
        let drives = steps::latest::<VolumesState>(shell, "volumes state", |_| true);
        return Err(format!("{e}: {seen:?}, {drives:?}"));
    }
    println!("DIENSTE: at rest by themselves: {RESTING:?}");
    steps::radios(shell)?;
    steps::media(run, lock)?;
    load::ask(&run.client("app.tasks")?)?;
    println!("DIENSTE: each of them came back with the next call");
    Ok(())
}
